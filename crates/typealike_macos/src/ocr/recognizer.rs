//! Runs the recognitions of Vision one at a time in a helper process ([`super::helper`]), and
//! waits for each at most for its deadline. A recognition that never returns thus stops no screen
//! read, and a kill of the helper ends it. [`Recovery`] decides when the recognizer starts a new
//! helper and when it kills one.

use std::io::{self, BufReader};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use dispatch2::{DispatchQoS, DispatchQueue, DispatchTime, GlobalQueueIdentifier};
use objc2_core_foundation::{CFRetained, CGSize};
use objc2_core_graphics::{CGColorSpace, CGDataProvider, CGImage};
use typealike_core::controller::{Delivery, DeliverySink};

use super::frame::{self, HelperAnswer, ImageLayout};
use super::recovery::{LOAD_LIMIT, PastDeadlineStep, Recovery, RecoveryAction, StartReason};
use super::{RecognitionStop, RecognizedLine, VisionAnswer};

/// Makes the command that starts a helper process.
pub(super) type HelperCommand = Box<dyn FnMut() -> Command>;

/// Runs the recognitions of Vision in a helper process.
pub(super) struct Recognizer {
    command: HelperCommand,
    deliver: DeliverySink,
    deadline: Duration,
    helper: Option<Helper>,
    /// The answer of the recognition past its deadline in a helper that loads its model, which
    /// comes when that recognition ends.
    late: Option<mpsc::Receiver<VisionAnswer>>,
    recovery: Recovery,
}

/// A helper process, and the thread that talks to it. Drop kills the process.
struct Helper {
    process: Child,
    jobs: mpsc::Sender<RecognitionJob>,
    /// Gets a message when the helper tells that it is ready.
    ready: mpsc::Receiver<()>,
}

/// One image for the helper, and where its lines go.
struct RecognitionJob {
    image: CFRetained<CGImage>,
    size: CGSize,
    answer: mpsc::Sender<VisionAnswer>,
}

impl Recognizer {
    /// Creates the recognizer, which starts its helpers with `command`, tells `deliver` the end of
    /// each warm-up, and waits for each answer at most for `deadline`. It starts no helper yet.
    pub(super) fn new(command: HelperCommand, deliver: DeliverySink, deadline: Duration) -> Self {
        Self {
            command,
            deliver,
            deadline,
            helper: None,
            late: None,
            recovery: Recovery::new(),
        }
    }

    /// Starts a helper unless one runs, so that it warms up Vision. `deliver` gets the end of the
    /// warm-up ([`Delivery::OcrWarmUpEnded`]) when the helper is ready or stops, and at the latest
    /// after [`LOAD_LIMIT`], also when the helper hangs.
    pub(super) fn warm_up(&mut self, now: Instant) {
        if self.prepare(now).is_some() || self.helper.is_none() {
            (self.deliver)(Delivery::OcrWarmUpEnded);
            return;
        }
        let deliver = Arc::clone(&self.deliver);
        let Ok(limit) = DispatchTime::try_from(LOAD_LIMIT) else {
            return;
        };
        let queue =
            DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::Utility));
        if let Err(error) = queue.after(limit, move || deliver(Delivery::OcrWarmUpEnded)) {
            tracing::warn!(?error, "failed to set the limit of the OCR warm-up");
        }
    }

    /// Recognizes the lines of `image`, which shows `size` points of the screen, in a recognition
    /// that starts at `now`.
    pub(super) fn recognize(
        &mut self,
        image: &CFRetained<CGImage>,
        size: CGSize,
        now: Instant,
    ) -> Result<Vec<RecognizedLine>, RecognitionStop> {
        if let Some(stop) = self.prepare(now) {
            return Err(stop);
        }
        let (answer, answered) = mpsc::channel();
        let job = RecognitionJob {
            image: image.clone(),
            size,
            answer,
        };
        let is_sent = self
            .helper
            .as_ref()
            .is_some_and(|helper| helper.jobs.send(job).is_ok());
        if !is_sent {
            return Err(self.note_stopped_helper());
        }
        match answered.recv_timeout(self.deadline) {
            Ok(Ok(lines)) => {
                self.recovery.answered();
                Ok(lines)
            }
            Ok(Err(error)) => {
                tracing::warn!(?error, "Vision failed to recognize the text of the window");
                self.recovery.failed();
                Err(RecognitionStop::Failed(error))
            }
            Err(RecvTimeoutError::Timeout) => Err(self.note_past_deadline(now, answered)),
            Err(RecvTimeoutError::Disconnected) => Err(self.note_stopped_helper()),
        }
    }

    /// Runs the action of [`Recovery`] before a recognition at `now`. Returns why no recognition
    /// runs, if none does.
    fn prepare(&mut self, now: Instant) -> Option<RecognitionStop> {
        self.note_helper_events();
        match self.recovery.next_action(now) {
            RecoveryAction::Run => None,
            RecoveryAction::StayBusy => Some(RecognitionStop::Busy),
            RecoveryAction::StayDown => Some(RecognitionStop::WorkerStopped),
            RecoveryAction::StartHelper(reason) => self.start_helper(reason),
        }
    }

    /// Notes that the helper is ready, and that the recognition past its deadline ended.
    fn note_helper_events(&mut self) {
        if self
            .helper
            .as_ref()
            .is_some_and(|helper| helper.ready.try_recv().is_ok())
        {
            self.recovery.helper_ready();
        }
        let has_late_ended = self
            .late
            .as_ref()
            .is_some_and(|late| !matches!(late.try_recv(), Err(TryRecvError::Empty)));
        if has_late_ended {
            self.late = None;
            self.recovery.late_recognition_ended();
            tracing::info!("the recognition past its deadline ended");
        }
    }

    /// Kills the current helper, if one runs, and starts a new one.
    fn start_helper(&mut self, reason: StartReason) -> Option<RecognitionStop> {
        self.late = None;
        self.helper = None;
        let helper = Helper::start(&mut self.command, &self.deliver)
            .inspect_err(|error| tracing::warn!(%error, ?reason, "failed to start the OCR helper"))
            .ok();
        log_start(reason, helper.as_ref());
        self.helper = helper;
        if self.helper.is_some() {
            return None;
        }
        self.recovery.helper_stopped();
        Some(RecognitionStop::WorkerStopped)
    }

    /// Kills the helper or keeps it for its late recognition, as [`Recovery`] decides.
    fn note_past_deadline(
        &mut self,
        now: Instant,
        answered: mpsc::Receiver<VisionAnswer>,
    ) -> RecognitionStop {
        self.note_helper_events();
        match self.recovery.ran_past_deadline(now) {
            PastDeadlineStep::KillHelper => {
                tracing::warn!(deadline = ?self.deadline, "killed the OCR helper, because a recognition ran past its deadline");
                self.helper = None;
            }
            PastDeadlineStep::Wait => {
                tracing::warn!(deadline = ?self.deadline, "a recognition ran past its deadline while the OCR helper loads its model");
                self.late = Some(answered);
            }
        }
        RecognitionStop::PastDeadline
    }

    /// Forgets the helper that stopped by itself, and logs how it ended.
    fn note_stopped_helper(&mut self) -> RecognitionStop {
        let status = self
            .helper
            .take()
            .and_then(|mut helper| helper.process.try_wait().ok().flatten())
            .map(|status| status.to_string());
        tracing::warn!(?status, "the OCR helper stopped");
        #[cfg(feature = "suggestion-log")]
        tracing::info!(
            target: typealike_core::SUGGESTION_LOG_TARGET,
            status,
            "the OCR helper stopped"
        );
        self.recovery.helper_stopped();
        RecognitionStop::WorkerStopped
    }
}

impl Helper {
    /// Starts a helper with `command`, and the thread that talks to it. That thread tells `deliver`
    /// the end of the warm-up of the helper.
    fn start(command: &mut HelperCommand, deliver: &DeliverySink) -> io::Result<Self> {
        let started = Instant::now();
        let mut process = command().stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (Some(requests), Some(answers)) = (process.stdin.take(), process.stdout.take()) else {
            end_process(&mut process);
            return Err(io::Error::other("the OCR helper has no pipes"));
        };
        let (jobs, received) = mpsc::channel();
        let (ready_sender, ready) = mpsc::channel();
        let deliver = Arc::clone(deliver);
        let thread = thread::Builder::new()
            .name("OCR helper".to_owned())
            .spawn(move || {
                talk_to_helper(requests, answers, &received, &ready_sender, &deliver, started);
            });
        if let Err(error) = thread {
            end_process(&mut process);
            return Err(error);
        }
        Ok(Self { process, jobs, ready })
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        end_process(&mut self.process);
    }
}

/// Kills `process` and waits for its end, so that it leaves no zombie process.
fn end_process(process: &mut Child) {
    if let Err(error) = process.kill() {
        tracing::debug!(%error, "failed to kill the OCR helper");
    }
    if let Err(error) = process.wait() {
        tracing::debug!(%error, "failed to wait for the end of the OCR helper");
    }
}

/// Waits for the answer of the helper that tells that it is ready, then sends it each job and
/// gives each answer to the job. Stops when the helper stops or sends a wrong answer, and then
/// each later job fails to send.
fn talk_to_helper(
    mut requests: ChildStdin,
    answers: ChildStdout,
    jobs: &mpsc::Receiver<RecognitionJob>,
    ready: &mpsc::Sender<()>,
    deliver: &DeliverySink,
    started: Instant,
) {
    let mut answers = BufReader::new(answers);
    let warm_up = read_answer(&mut answers);
    deliver(Delivery::OcrWarmUpEnded);
    log_warm_up(started.elapsed(), &warm_up);
    if !matches!(warm_up, Ok(HelperAnswer::Ready { .. })) || ready.send(()).is_err() {
        return;
    }
    for job in jobs {
        let answer = request_payload(&job.image, job.size)
            .ok_or_else(|| io::Error::other("the image has no readable pixels"))
            .and_then(|payload| frame::write_frame(&mut requests, &payload))
            .and_then(|()| read_answer(&mut answers));
        let lines = match answer {
            Ok(HelperAnswer::Lines(lines)) => Ok(lines),
            Ok(HelperAnswer::Failed(error)) => Err(error),
            Ok(HelperAnswer::Ready { .. }) => {
                tracing::warn!("the OCR helper said again that it is ready");
                return;
            }
            Err(error) => {
                tracing::debug!(%error, "the OCR helper gave no answer");
                return;
            }
        };
        if job.answer.send(lines).is_err() {
            tracing::debug!("a recognition ended after its read stopped to wait for it");
        }
    }
}

fn read_answer(answers: &mut BufReader<ChildStdout>) -> io::Result<HelperAnswer> {
    frame::read_frame(answers).and_then(|payload| frame::decode_answer(&payload))
}

/// The payload of the request for the lines of `image`, which shows `size` points of the screen.
fn request_payload(image: &CGImage, size: CGSize) -> Option<Vec<u8>> {
    let data = CGDataProvider::data(CGImage::data_provider(Some(image)).as_deref())?;
    let layout = ImageLayout {
        width: u32::try_from(CGImage::width(Some(image))).ok()?,
        height: u32::try_from(CGImage::height(Some(image))).ok()?,
        bits_per_component: u32::try_from(CGImage::bits_per_component(Some(image))).ok()?,
        bits_per_pixel: u32::try_from(CGImage::bits_per_pixel(Some(image))).ok()?,
        bytes_per_row: u32::try_from(CGImage::bytes_per_row(Some(image))).ok()?,
        bitmap_info: CGImage::bitmap_info(Some(image)).0,
        components: u32::try_from(CGColorSpace::number_of_components(
            CGImage::color_space(Some(image)).as_deref(),
        ))
        .ok()?,
        points: size,
    };
    // SAFETY: `data` is a copy of the pixels that nothing changes.
    let pixels = unsafe { data.as_bytes_unchecked() };
    Some(frame::encode_request(&layout, pixels))
}

fn log_start(reason: StartReason, helper: Option<&Helper>) {
    let process = helper.map(|helper| helper.process.id());
    tracing::info!(?reason, process, "started the OCR helper");
    #[cfg(feature = "suggestion-log")]
    tracing::info!(
        target: typealike_core::SUGGESTION_LOG_TARGET,
        ?reason,
        is_started = process.is_some(),
        "started the OCR helper"
    );
}

/// Logs the time from the start of a helper to its first answer, and the lines of its warm-up.
fn log_warm_up(duration: Duration, warm_up: &io::Result<HelperAnswer>) {
    let lines = match warm_up {
        Ok(HelperAnswer::Ready { warm_up_lines }) => *warm_up_lines,
        _ => None,
    };
    tracing::debug!(
        ?duration,
        lines,
        is_ready = warm_up.is_ok(),
        "OCR helper warmed up"
    );
    #[cfg(feature = "suggestion-log")]
    tracing::info!(
        target: typealike_core::SUGGESTION_LOG_TARGET,
        duration_ms = duration.as_secs_f64() * 1000.0,
        lines,
        is_ready = matches!(warm_up, Ok(HelperAnswer::Ready { .. })),
        "warmed up OCR"
    );
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use objc2_core_foundation::{CGPoint, CGRect};

    use super::*;
    use crate::ocr::{OCR_HELPER_FLAG, warm_up_image};

    /// The longest wait for an answer of a fake helper, which answers in a few milliseconds.
    const TEST_DEADLINE: Duration = Duration::from_secs(2);
    const HANGS: &str = "exec sleep 600";
    const EXITS: &str = "exit 3";

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    fn test_image() -> CFRetained<CGImage> {
        warm_up_image().expect("the warm-up image")
    }

    /// The frame of `answer` as escapes of `printf` in a shell script.
    fn printf_answer(answer: &HelperAnswer) -> String {
        let mut stream = Vec::new();
        frame::write_frame(&mut stream, &frame::encode_answer(answer)).expect("a vector takes each frame");
        stream.iter().fold(String::from("printf '"), |mut script, byte| {
            write!(script, "\\{byte:03o}").expect("a string takes the text");
            script
        }) + "'"
    }

    fn ready() -> String {
        printf_answer(&HelperAnswer::Ready {
            warm_up_lines: Some(1),
        })
    }

    /// A fake helper that is ready, then answers each request for the test image with `answer`.
    fn answering(answer: &HelperAnswer) -> String {
        let payload = request_payload(&test_image(), CGSize::ZERO).expect("the test image has pixels");
        let request_bytes = payload.len() + 4;
        format!(
            "{}; while dd bs=1 count={request_bytes} of=/dev/null 2>/dev/null; do {}; done",
            ready(),
            printf_answer(answer)
        )
    }

    fn answering_without_lines() -> String {
        answering(&HelperAnswer::Lines(Vec::new()))
    }

    fn ready_then_hangs() -> String {
        format!("{}; {HANGS}", ready())
    }

    /// A recognizer whose helpers run `scripts` in `sh`, one script for each start, and the last
    /// script for each later start. It counts the starts.
    fn recognizer_of(scripts: Vec<String>, deliver: DeliverySink) -> (Recognizer, Arc<AtomicUsize>) {
        let starts = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&starts);
        let command: HelperCommand = Box::new(move || {
            let start = counted.fetch_add(1, Ordering::SeqCst);
            let mut command = Command::new("/bin/sh");
            command.args(["-c", &scripts[start.min(scripts.len() - 1)]]);
            command
        });
        (Recognizer::new(command, deliver, TEST_DEADLINE), starts)
    }

    fn quiet_recognizer_of(scripts: Vec<String>) -> (Recognizer, Arc<AtomicUsize>) {
        recognizer_of(scripts, Arc::new(|_| {}))
    }

    fn helper_process(recognizer: &Recognizer) -> u32 {
        recognizer
            .helper
            .as_ref()
            .map(|helper| helper.process.id())
            .expect("a helper runs")
    }

    fn is_running(process: u32) -> bool {
        Command::new("/bin/kill")
            .args(["-0", &process.to_string()])
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    #[test]
    fn helper_gives_the_lines_of_a_recognition() {
        let lines = vec![RecognizedLine {
            text: "Made-up line".to_owned(),
            frame: CGRect::new(CGPoint::new(1.0, 2.0), CGSize::new(30.0, 4.0)),
            confidence: 0.5,
        }];
        let (mut recognizer, _) = quiet_recognizer_of(vec![answering(&HelperAnswer::Lines(lines.clone()))]);

        let answer = recognizer.recognize(&test_image(), CGSize::ZERO, Instant::now());

        assert_eq!(answer.ok(), Some(lines));
    }

    #[test]
    fn warm_up_tells_its_end_when_the_helper_is_ready() {
        let (sender, receiver) = mpsc::channel();
        let (mut recognizer, _) = recognizer_of(
            vec![ready_then_hangs()],
            Arc::new(move |delivery| {
                let _ = sender.send(delivery); // The limit of the warm-up can come after the test.
            }),
        );

        recognizer.warm_up(Instant::now());

        assert_eq!(
            receiver.recv_timeout(TEST_DEADLINE).ok(),
            Some(Delivery::OcrWarmUpEnded)
        );
    }

    #[test]
    fn helper_that_hangs_when_ready_is_killed_at_the_deadline_and_started_again_after_the_backoff() {
        let (mut recognizer, starts) =
            quiet_recognizer_of(vec![ready_then_hangs(), answering_without_lines()]);
        let image = test_image();
        let start = Instant::now();
        recognizer.warm_up(start);
        let first_helper = helper_process(&recognizer);
        let stops = [
            recognizer.recognize(&image, CGSize::ZERO, start).err(),
            recognizer
                .recognize(&image, CGSize::ZERO, start + seconds(1))
                .err(),
        ];
        let is_first_helper_running = is_running(first_helper);

        let next = recognizer.recognize(&image, CGSize::ZERO, start + seconds(60));

        assert_eq!(
            (
                stops,
                is_first_helper_running,
                next.map(|lines| lines.len()),
                starts.load(Ordering::SeqCst)
            ),
            (
                [
                    Some(RecognitionStop::PastDeadline),
                    Some(RecognitionStop::WorkerStopped)
                ],
                false,
                Ok(0),
                2
            )
        );
    }

    #[test]
    fn helper_that_hangs_before_it_is_ready_is_replaced_after_the_load_limit() {
        let (mut recognizer, starts) = quiet_recognizer_of(vec![HANGS.to_owned(), answering_without_lines()]);
        let image = test_image();
        let start = Instant::now();
        recognizer.warm_up(start);
        let first_helper = helper_process(&recognizer);
        let late = recognizer.recognize(&image, CGSize::ZERO, start).err();
        let is_first_helper_kept = is_running(first_helper);

        let next = recognizer.recognize(&image, CGSize::ZERO, start + LOAD_LIMIT);

        assert_eq!(
            (
                late,
                is_first_helper_kept,
                is_running(first_helper),
                next.map(|lines| lines.len()),
                starts.load(Ordering::SeqCst)
            ),
            (Some(RecognitionStop::PastDeadline), true, false, Ok(0), 2)
        );
    }

    #[test]
    fn helper_that_exits_starts_again_only_after_the_backoff() {
        let (mut recognizer, starts) = quiet_recognizer_of(vec![EXITS.to_owned()]);
        let image = test_image();
        let start = Instant::now();
        let times = [
            start,
            start + seconds(59),
            start + seconds(60),
            start + seconds(179),
            start + seconds(180),
        ];

        let outcomes = times.map(|at| {
            let stop = recognizer.recognize(&image, CGSize::ZERO, at).err();
            (stop, starts.load(Ordering::SeqCst))
        });

        let stopped = Some(RecognitionStop::WorkerStopped);
        assert_eq!(
            outcomes,
            [
                (stopped.clone(), 1),
                (stopped.clone(), 1),
                (stopped.clone(), 2),
                (stopped.clone(), 2),
                (stopped, 3)
            ]
        );
    }

    /// Recognizes the warm-up image with the program in `OCR_HELPER_PROGRAM`, a build of
    /// TypeAlike, as its helper.
    #[test]
    #[ignore = "starts a build of TypeAlike as the helper, which runs Vision"]
    fn real_helper_reads_the_warm_up_image() {
        let program = std::env::var_os("OCR_HELPER_PROGRAM").expect("OCR_HELPER_PROGRAM names the program");
        let command: HelperCommand = Box::new(move || {
            let mut command = Command::new(&program);
            command.arg(OCR_HELPER_FLAG);
            command
        });
        let mut recognizer = Recognizer::new(command, Arc::new(|_| {}), Duration::from_secs(120));

        let lines = recognizer.recognize(&test_image(), CGSize::new(120.0, 40.0), Instant::now());

        let texts = lines.map(|lines| lines.into_iter().map(|line| line.text).collect::<Vec<_>>());
        assert_eq!(texts, Ok(vec!["HI".to_owned()]));
    }
}
