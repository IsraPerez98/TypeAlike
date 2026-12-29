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
use super::recovery::{HUNG_LIMIT, Recovery, RecoveryAction, StartReason};
use super::{RecognitionStop, RecognizedLine, VisionAnswer};

/// How long after the start of a helper a read waits for the end of its warm-up. A warm-up takes
/// 0.1 to 0.9 s with the compiled models of Vision on the disk, and more than 20 s without them.
const READY_WAIT: Duration = Duration::from_secs(1);

/// Makes the command that starts a helper process.
pub(super) type HelperCommand = Box<dyn FnMut() -> Command>;

/// Runs the recognitions of Vision in a helper process.
pub(super) struct Recognizer {
    command: HelperCommand,
    deliver: DeliverySink,
    deadline: Duration,
    helper: Option<Helper>,
    /// The answer of the recognition past its deadline, which comes when that recognition ends.
    late: Option<mpsc::Receiver<VisionAnswer>>,
    recovery: Recovery,
}

/// A helper process, and the thread that talks to it. Drop kills the process.
struct Helper {
    process: Child,
    started: Instant,
    /// Gets a message when the helper is ready to read. It disconnects when the helper stops before.
    ready: mpsc::Receiver<()>,
    jobs: mpsc::Sender<RecognitionJob>,
}

/// One image for the helper, and where its lines go.
struct RecognitionJob {
    image: CFRetained<CGImage>,
    size: CGSize,
    /// When the read stops to wait for the answer.
    deadline: Instant,
    answer: mpsc::Sender<VisionAnswer>,
}

impl Recognizer {
    /// Creates the recognizer, which starts its helpers with `command`, tells `deliver` the end of
    /// each warm-up and of each recognition past its deadline, and waits for each answer at most for
    /// `deadline`. It starts no helper yet.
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
    /// warm-up ([`Delivery::OcrWaitEnded`]) when the helper is ready or stops, and at the latest
    /// after [`HUNG_LIMIT`], also when the helper hangs.
    pub(super) fn warm_up(&mut self, now: Instant) {
        if self.prepare(now).is_some() || self.helper.is_none() {
            (self.deliver)(Delivery::OcrWaitEnded);
            return;
        }
        let deliver = Arc::clone(&self.deliver);
        let Ok(limit) = DispatchTime::try_from(HUNG_LIMIT) else {
            return;
        };
        let queue =
            DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::Utility));
        if let Err(error) = queue.after(limit, move || deliver(Delivery::OcrWaitEnded)) {
            tracing::warn!(?error, "failed to set the limit of the OCR warm-up");
        }
    }

    /// Ends the helper to free its memory, if one runs. The next recognition starts a new one.
    pub(super) fn unload(&mut self) {
        let Some(helper) = self.helper.take() else {
            return;
        };
        self.late = None;
        self.recovery.unloaded();
        tracing::info!(process = helper.process.id(), "unloaded the OCR helper");
    }

    /// Recognizes the lines of `image`, which shows `size` points of the screen, in a recognition
    /// that starts at `now`. A helper that is not ready [`READY_WAIT`] after its start gives
    /// [`RecognitionStop::Busy`], so that a load of the models stops no other read. After a failure,
    /// it starts a new helper at once unless [`Recovery`] waits, so that the helper warms up before
    /// the next read.
    pub(super) fn recognize(
        &mut self,
        image: &CFRetained<CGImage>,
        size: CGSize,
        now: Instant,
    ) -> Result<Vec<RecognizedLine>, RecognitionStop> {
        let deadline = Instant::now() + self.deadline;
        if let Some(stop) = self.prepare(now).or_else(|| self.await_warm_up()) {
            return Err(stop);
        }
        let (answer, answered) = mpsc::channel();
        let job = RecognitionJob {
            image: image.clone(),
            size,
            deadline,
            answer,
        };
        let is_sent = self
            .helper
            .as_ref()
            .is_some_and(|helper| helper.jobs.send(job).is_ok());
        if !is_sent {
            return Err(self.note_stopped_helper());
        }
        match answered.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Ok(lines)) => {
                self.recovery.answered();
                Ok(lines)
            }
            Ok(Err(error)) => {
                tracing::warn!(?error, "Vision failed to recognize the text of the window");
                self.recovery.failed();
                self.prepare(now);
                Err(RecognitionStop::Failed(error))
            }
            Err(RecvTimeoutError::Timeout) => Err(self.note_past_deadline(now, answered)),
            Err(RecvTimeoutError::Disconnected) => Err(self.note_stopped_helper()),
        }
    }

    /// The CPU time since its start and the memory of the helper that runs, while the suggestion
    /// log is on.
    #[cfg(feature = "suggestion-log")]
    pub(super) fn helper_usage(&self) -> Option<crate::resource_usage::ChildUsage> {
        if !typealike_core::SuggestionLog::of_run().is_on() {
            return None;
        }
        self.helper
            .as_ref()
            .and_then(|helper| crate::resource_usage::ChildUsage::read(helper.process.id()))
    }

    /// Runs the action of [`Recovery`] at `now`, before a recognition or after a failed one.
    /// Returns why no recognition can run, if none can.
    fn prepare(&mut self, now: Instant) -> Option<RecognitionStop> {
        self.note_late_answer();
        self.note_warm_up_end(Duration::ZERO);
        match self.recovery.next_action(now) {
            RecoveryAction::Run => None,
            RecoveryAction::StayBusy => Some(RecognitionStop::Busy),
            RecoveryAction::StayDown => {
                self.kill_helper();
                Some(RecognitionStop::WorkerStopped)
            }
            RecoveryAction::StartHelper(reason) => self.start_helper(reason),
        }
    }

    /// Waits for the end of the warm-up of the helper, at most up to [`READY_WAIT`] after its start.
    /// Returns why the helper cannot read, if it cannot.
    fn await_warm_up(&mut self) -> Option<RecognitionStop> {
        let started = self.helper.as_ref()?.started;
        self.note_warm_up_end(READY_WAIT.saturating_sub(started.elapsed()))
    }

    /// Notes the end of the warm-up of the helper when it comes within `wait`. Returns why the helper
    /// cannot read, if it cannot.
    fn note_warm_up_end(&mut self, wait: Duration) -> Option<RecognitionStop> {
        let helper = self.helper.as_ref().filter(|_| self.recovery.is_warming_up())?;
        match helper.ready.recv_timeout(wait) {
            Ok(()) => {
                self.recovery.warmed_up();
                None
            }
            Err(RecvTimeoutError::Timeout) => Some(RecognitionStop::Busy),
            Err(RecvTimeoutError::Disconnected) => Some(self.note_stopped_helper()),
        }
    }

    /// Notes the end of the recognition past its deadline, if it ended.
    fn note_late_answer(&mut self) {
        let Some(late) = &self.late else {
            return;
        };
        let answer = late.try_recv();
        if matches!(answer, Err(TryRecvError::Empty)) {
            return;
        }
        self.late = None;
        tracing::info!(
            is_answered = matches!(answer, Ok(Ok(_))),
            "the recognition past its deadline ended"
        );
        match answer {
            Ok(Ok(_)) => self.recovery.answered(),
            Ok(Err(error)) => {
                tracing::warn!(?error, "Vision failed to recognize the text of the window");
                self.recovery.failed();
            }
            Err(_) => {
                self.note_stopped_helper();
            }
        }
    }

    /// Kills the current helper, if one runs.
    fn kill_helper(&mut self) {
        self.late = None;
        if let Some(helper) = self.helper.take() {
            tracing::warn!(process = helper.process.id(), "killed the OCR helper");
        }
    }

    /// Kills the current helper, if one runs, and starts a new one.
    fn start_helper(&mut self, reason: StartReason) -> Option<RecognitionStop> {
        self.kill_helper();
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

    /// Keeps the helper for the recognition that started at `since` and ran past its deadline, and
    /// waits for its answer on `answered`.
    fn note_past_deadline(
        &mut self,
        since: Instant,
        answered: mpsc::Receiver<VisionAnswer>,
    ) -> RecognitionStop {
        tracing::warn!(deadline = ?self.deadline, "a recognition ran past its deadline");
        self.recovery.ran_past_deadline(since);
        self.late = Some(answered);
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
    /// the end of the warm-up of the helper and of each recognition past its deadline.
    fn start(command: &mut HelperCommand, deliver: &DeliverySink) -> io::Result<Self> {
        let started = Instant::now();
        let mut process = command().stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
        let (Some(requests), Some(answers)) = (process.stdin.take(), process.stdout.take()) else {
            end_process(&mut process);
            return Err(io::Error::other("the OCR helper has no pipes"));
        };
        let (jobs, received) = mpsc::channel();
        let (warmed_up, ready) = mpsc::channel();
        let deliver = Arc::clone(deliver);
        let thread = thread::Builder::new()
            .name("OCR helper".to_owned())
            .spawn(move || {
                let mut answers = BufReader::new(answers);
                let is_ready = is_ready_after_warm_up(&mut answers, started) && warmed_up.send(()).is_ok();
                deliver(Delivery::OcrWaitEnded);
                if is_ready {
                    answer_jobs(requests, answers, &received, &deliver);
                }
            });
        if let Err(error) = thread {
            end_process(&mut process);
            return Err(error);
        }
        Ok(Self {
            process,
            started,
            ready,
            jobs,
        })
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

/// Waits for the first answer of the helper that started at `started`, and returns whether it tells
/// that the helper is ready.
fn is_ready_after_warm_up(answers: &mut BufReader<ChildStdout>, started: Instant) -> bool {
    let warm_up = read_answer(answers);
    log_warm_up(started.elapsed(), &warm_up);
    matches!(warm_up, Ok(HelperAnswer::Ready { .. }))
}

/// Sends each job to the helper and gives each answer to the job. After the end of a job past its
/// deadline, `deliver` gets the end of the wait, because the read of that job got no lines. Stops
/// when the helper stops or sends a wrong answer, and then each later job fails to send.
fn answer_jobs(
    mut requests: ChildStdin,
    mut answers: BufReader<ChildStdout>,
    jobs: &mpsc::Receiver<RecognitionJob>,
    deliver: &DeliverySink,
) {
    for job in jobs {
        let deadline = job.deadline;
        let is_helper_running = answer_job(&job, &mut requests, &mut answers);
        drop(job);
        if Instant::now() >= deadline {
            deliver(Delivery::OcrWaitEnded);
        }
        if !is_helper_running {
            return;
        }
    }
}

/// Sends `job` to the helper and gives its answer to the job. Returns whether the helper still runs
/// and sent a right answer.
fn answer_job(job: &RecognitionJob, requests: &mut ChildStdin, answers: &mut BufReader<ChildStdout>) -> bool {
    let answer = request_payload(&job.image, job.size)
        .ok_or_else(|| io::Error::other("the image has no readable pixels"))
        .and_then(|payload| frame::write_frame(requests, &payload))
        .and_then(|()| read_answer(answers));
    let lines = match answer {
        Ok(HelperAnswer::Lines(lines)) => Ok(lines),
        Ok(HelperAnswer::Failed(error)) => Err(error),
        Ok(HelperAnswer::Ready { .. }) => {
            tracing::warn!("the OCR helper said again that it is ready");
            return false;
        }
        Err(error) => {
            tracing::debug!(%error, "the OCR helper gave no answer");
            return false;
        }
    };
    if job.answer.send(lines).is_err() {
        tracing::debug!("a recognition ended after its read stopped to wait for it");
    }
    true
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
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use objc2_app_kit::NSAttributedStringNSStringDrawing;
    use objc2_core_foundation::{CGPoint, CGRect};

    use super::super::helper::{drawn_image, drawn_line};
    use super::*;
    use crate::ocr::{ErrorCode, OCR_HELPER_FLAG, VisionError, warm_up_image};

    /// The longest wait for an answer of a fake helper, which answers in a few milliseconds.
    const TEST_DEADLINE: Duration = Duration::from_secs(2);
    /// The time from a request to the answer of a fake helper that answers past the deadline.
    const LATE_ANSWER_DELAY: Duration = Duration::from_secs(3);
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

    /// The part of a shell script that reads one request for the test image.
    fn read_request() -> String {
        let payload = request_payload(&test_image(), CGSize::ZERO).expect("the test image has pixels");
        format!("dd bs=1 count={} of=/dev/null 2>/dev/null", payload.len() + 4)
    }

    /// The part of a shell script that answers each later request for the test image with
    /// `answer`.
    fn answer_each_request(answer: &HelperAnswer) -> String {
        format!("while {}; do {}; done", read_request(), printf_answer(answer))
    }

    /// A fake helper that is ready, then answers each request for the test image with `answer`.
    fn answering(answer: &HelperAnswer) -> String {
        format!("{}; {}", ready(), answer_each_request(answer))
    }

    fn answering_without_lines() -> String {
        answering(&HelperAnswer::Lines(Vec::new()))
    }

    /// A fake helper that is ready, answers its first request after [`LATE_ANSWER_DELAY`], then
    /// answers each later request at once, each time without lines.
    fn answering_late_without_lines() -> String {
        let no_lines = HelperAnswer::Lines(Vec::new());
        format!(
            "{}; {}; sleep {}; {}; {}",
            ready(),
            read_request(),
            LATE_ANSWER_DELAY.as_secs(),
            printf_answer(&no_lines),
            answer_each_request(&no_lines)
        )
    }

    /// A fake helper that is ready, answers its first request without lines, then fails each later
    /// request.
    fn failing_after_an_answer() -> String {
        let failure = HelperAnswer::Failed(VisionError {
            top: ErrorCode {
                domain: "com.example.vision".to_owned(),
                code: 1,
            },
            underlying: None,
        });
        format!(
            "{}; {}; {}; {}",
            ready(),
            read_request(),
            printf_answer(&HelperAnswer::Lines(Vec::new())),
            answer_each_request(&failure)
        )
    }

    /// A recognizer whose helpers run `scripts`, after the first of them ends its warm-up, and the
    /// deliveries that it sends after that end.
    fn warm_recognizer_of(scripts: Vec<String>) -> (Recognizer, mpsc::Receiver<Delivery>) {
        let (sender, deliveries) = mpsc::channel();
        let (mut recognizer, _) = recognizer_of(
            scripts,
            Arc::new(move |delivery| {
                let _ = sender.send(delivery); // The delivery can come after the test.
            }),
        );
        recognizer.warm_up(Instant::now());
        deliveries.recv_timeout(TEST_DEADLINE).expect("the warm-up ends");
        (recognizer, deliveries)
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
            Some(Delivery::OcrWaitEnded)
        );
    }

    #[test]
    fn reads_during_a_slow_warm_up_end_busy_before_the_deadline_and_the_read_after_it_gets_an_answer() {
        let (sender, warm_up_ends) = mpsc::channel();
        let slow_start = format!(
            "sleep {}; {}",
            LATE_ANSWER_DELAY.as_secs(),
            answering_without_lines()
        );
        let (mut recognizer, starts) = recognizer_of(
            vec![slow_start],
            Arc::new(move |delivery| {
                let _ = sender.send(delivery); // The delivery can come after the test.
            }),
        );
        let image = test_image();
        let mut timed_read = || {
            let started = Instant::now();
            let stop = recognizer.recognize(&image, CGSize::ZERO, started).err();
            (stop, started.elapsed())
        };

        let (first, first_time) = timed_read();
        let (second, second_time) = timed_read();
        warm_up_ends
            .recv_timeout(LATE_ANSWER_DELAY)
            .expect("the warm-up ends");
        let (after_the_warm_up, _) = timed_read();

        assert_eq!(
            (first, second, after_the_warm_up),
            (Some(RecognitionStop::Busy), Some(RecognitionStop::Busy), None)
        );
        assert!(first_time < TEST_DEADLINE, "{first_time:?}");
        assert!(second_time < READY_WAIT, "{second_time:?}");
        assert_eq!(starts.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn helper_that_answers_past_the_deadline_is_kept_and_its_answer_ends_busy() {
        let (mut recognizer, starts) = quiet_recognizer_of(vec![answering_late_without_lines()]);
        let image = test_image();
        let start = Instant::now();
        let late = recognizer.recognize(&image, CGSize::ZERO, start).err();
        let helper = helper_process(&recognizer);
        let busy = recognizer
            .recognize(&image, CGSize::ZERO, start + seconds(1))
            .err();
        thread::sleep(LATE_ANSWER_DELAY);

        let next = recognizer.recognize(&image, CGSize::ZERO, start + seconds(90));

        assert_eq!(
            (
                late,
                busy,
                next.map(|lines| lines.len()),
                is_running(helper),
                starts.load(Ordering::SeqCst)
            ),
            (
                Some(RecognitionStop::PastDeadline),
                Some(RecognitionStop::Busy),
                Ok(0),
                true,
                1
            )
        );
    }

    #[test]
    fn end_of_a_recognition_past_its_deadline_is_told_once_also_when_the_helper_stops() {
        let stopping_late = format!(
            "{}; {}; sleep {}",
            ready(),
            read_request(),
            LATE_ANSWER_DELAY.as_secs()
        );
        let scripts = [answering_late_without_lines(), stopping_late];
        let image = test_image();

        let outcomes = scripts.map(|script| {
            let (mut recognizer, deliveries) = warm_recognizer_of(vec![script]);
            let stop = recognizer.recognize(&image, CGSize::ZERO, Instant::now()).err();
            let deliveries = [(); 2].map(|()| deliveries.recv_timeout(TEST_DEADLINE).ok());
            (stop, deliveries)
        });

        let late_then_told = (
            Some(RecognitionStop::PastDeadline),
            [Some(Delivery::OcrWaitEnded), None],
        );
        assert_eq!(outcomes, [late_then_told.clone(), late_then_told]);
    }

    #[test]
    fn recognition_within_its_deadline_tells_no_end_of_a_wait() {
        let (mut recognizer, deliveries) = warm_recognizer_of(vec![answering_without_lines()]);

        let lines = recognizer.recognize(&test_image(), CGSize::ZERO, Instant::now());

        assert_eq!(lines, Ok(Vec::new()));
        assert!(deliveries.recv_timeout(TEST_DEADLINE).is_err());
    }

    #[test]
    fn helper_that_hangs_is_killed_at_the_hung_limit_and_replaced_after_the_backoff() {
        let (mut recognizer, starts) = quiet_recognizer_of(vec![
            EXITS.to_owned(),
            EXITS.to_owned(),
            ready_then_hangs(),
            answering_without_lines(),
        ]);
        let image = test_image();
        let start = Instant::now();
        let exits = [
            recognizer.recognize(&image, CGSize::ZERO, start).err(),
            recognizer
                .recognize(&image, CGSize::ZERO, start + seconds(60))
                .err(),
        ];
        let late = recognizer
            .recognize(&image, CGSize::ZERO, start + seconds(180))
            .err();
        let hung_helper = helper_process(&recognizer);
        let busy = recognizer
            .recognize(&image, CGSize::ZERO, start + seconds(179) + HUNG_LIMIT)
            .err();
        let is_hung_helper_kept = is_running(hung_helper);
        let killed = recognizer
            .recognize(&image, CGSize::ZERO, start + seconds(180) + HUNG_LIMIT)
            .err();
        let is_hung_helper_killed = !is_running(hung_helper);
        let starts_before_the_backoff = starts.load(Ordering::SeqCst);

        let next = recognizer.recognize(&image, CGSize::ZERO, start + seconds(420));

        let stopped = Some(RecognitionStop::WorkerStopped);
        assert_eq!(
            (
                exits,
                late,
                busy,
                is_hung_helper_kept,
                killed,
                is_hung_helper_killed,
                starts_before_the_backoff,
                next.map(|lines| lines.len()),
                starts.load(Ordering::SeqCst)
            ),
            (
                [stopped.clone(), stopped.clone()],
                Some(RecognitionStop::PastDeadline),
                Some(RecognitionStop::Busy),
                true,
                stopped,
                true,
                3,
                Ok(0),
                4
            )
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

    #[test]
    fn first_failure_starts_a_new_helper_before_the_next_read() {
        let (sender, warm_up_ends) = mpsc::channel();
        let (mut recognizer, starts) = recognizer_of(
            vec![failing_after_an_answer(), answering_without_lines()],
            Arc::new(move |delivery| {
                let _ = sender.send(delivery); // The delivery can come after the test.
            }),
        );
        let image = test_image();
        let start = Instant::now();

        let first = recognizer.recognize(&image, CGSize::ZERO, start);
        let failure = recognizer.recognize(&image, CGSize::ZERO, start).err();
        let ends_before_the_next_read = [(); 2].map(|()| warm_up_ends.recv_timeout(TEST_DEADLINE).is_ok());
        let next = recognizer.recognize(&image, CGSize::ZERO, start + seconds(1));

        assert!(matches!(failure, Some(RecognitionStop::Failed(_))), "{failure:?}");
        assert_eq!(
            (
                first,
                ends_before_the_next_read,
                next,
                starts.load(Ordering::SeqCst)
            ),
            (Ok(Vec::new()), [true, true], Ok(Vec::new()), 2)
        );
    }

    #[test]
    fn unload_ends_the_helper_and_the_next_recognition_starts_a_new_one() {
        let (mut recognizer, starts) = quiet_recognizer_of(vec![answering_without_lines()]);
        let image = test_image();
        let start = Instant::now();
        let before = recognizer.recognize(&image, CGSize::ZERO, start);
        let helper = helper_process(&recognizer);

        recognizer.unload();
        recognizer.unload();
        let is_ended = !is_running(helper);
        let after = recognizer.recognize(&image, CGSize::ZERO, start + seconds(1));

        assert_eq!(
            (before, is_ended, after, starts.load(Ordering::SeqCst)),
            (Ok(Vec::new()), true, Ok(Vec::new()), 2)
        );
    }

    #[test]
    fn unload_ends_a_helper_whose_recognition_ran_past_its_deadline() {
        let (mut recognizer, _) = quiet_recognizer_of(vec![ready_then_hangs(), answering_without_lines()]);
        let image = test_image();
        let start = Instant::now();
        let late = recognizer.recognize(&image, CGSize::ZERO, start).err();

        recognizer.unload();
        let next = recognizer.recognize(&image, CGSize::ZERO, start + seconds(3));

        assert_eq!(
            (late, next),
            (Some(RecognitionStop::PastDeadline), Ok(Vec::new()))
        );
    }

    /// A command that starts the program in `OCR_HELPER_PROGRAM`, a build of TypeAlike, as the
    /// helper.
    fn real_helper() -> Command {
        let program = std::env::var_os("OCR_HELPER_PROGRAM").expect("OCR_HELPER_PROGRAM names the program");
        let mut command = Command::new(program);
        command.arg(OCR_HELPER_FLAG);
        command
    }

    /// A recognizer whose helpers start with `command`, after the warm-up of its first helper.
    fn warm_real_recognizer(command: HelperCommand) -> Recognizer {
        let (sender, warm_up_ends) = mpsc::channel();
        let deliver: DeliverySink = Arc::new(move |delivery| {
            let _ = sender.send(delivery); // Later deliveries can come after the test.
        });
        let mut recognizer = Recognizer::new(command, deliver, Duration::from_secs(120));
        recognizer.warm_up(Instant::now());
        warm_up_ends.recv_timeout(HUNG_LIMIT).expect("the warm-up ends");
        recognizer
    }

    fn real_recognizer() -> Recognizer {
        warm_real_recognizer(Box::new(real_helper))
    }

    #[test]
    #[ignore = "starts a build of TypeAlike as the helper, which runs Vision"]
    fn real_helper_reads_the_warm_up_image() {
        let mut recognizer = real_recognizer();

        let lines = recognizer.recognize(&test_image(), CGSize::new(120.0, 40.0), Instant::now());

        let texts = lines.map(|lines| lines.into_iter().map(|line| line.text).collect::<Vec<_>>());
        assert_eq!(texts, Ok(vec!["HI".to_owned()]));
    }

    #[test]
    #[ignore = "starts a build of TypeAlike as the helper, which runs Vision"]
    fn real_helper_reads_again_after_an_unload() {
        let mut recognizer = real_recognizer();
        let mut read = || {
            let lines = recognizer.recognize(&test_image(), CGSize::new(120.0, 40.0), Instant::now());
            let texts = lines.map(|lines| lines.into_iter().map(|line| line.text).collect::<Vec<_>>());
            recognizer.unload();
            texts
        };

        let texts = [read(), read()];

        assert_eq!(texts, [Ok(vec!["HI".to_owned()]), Ok(vec!["HI".to_owned()])]);
    }

    /// Moves the caches of a helper with its own home folder away while it runs, and back at the
    /// start of the next helper, so that the test compiles the models at most once.
    #[test]
    #[ignore = "starts a build of TypeAlike as the helper with the home folder OCR_HELPER_HOME"]
    fn real_helper_that_lost_the_compiled_models_is_replaced_at_its_first_failure() {
        let home =
            PathBuf::from(std::env::var_os("OCR_HELPER_HOME").expect("OCR_HELPER_HOME names a folder"));
        assert_ne!(Some(&home), std::env::home_dir().as_ref());
        let caches = home.join("Library/Caches");
        let moved_caches = home.join("moved-caches");
        let (caches_of_start, moved_of_start) = (caches.clone(), moved_caches.clone());
        let mut recognizer = warm_real_recognizer(Box::new(move || {
            let _ = fs::rename(&moved_of_start, &caches_of_start); // The first start has none to move back.
            let mut command = real_helper();
            command.env("HOME", &home).env("CFFIXED_USER_HOME", &home);
            command
        }));
        recognizer.unload(); // A compile of the models of the other scripts writes to the moved caches.
        let image = test_image();
        let mut read = || {
            recognizer
                .recognize(&image, CGSize::new(120.0, 40.0), Instant::now())
                .map(|lines| lines.len())
        };

        let before = read();
        fs::rename(&caches, &moved_caches).expect("the caches of the helper");
        let failure = read();
        let after = read();

        assert_eq!((before, after), (Ok(1), Ok(1)));
        assert!(matches!(failure, Err(RecognitionStop::Failed(_))), "{failure:?}");
    }

    /// The most points between the center of a drawn line and the center of its recognized frame.
    /// The drawn frame holds the height of the font, and Vision gives the box of the glyphs.
    const CENTER_TOLERANCE: f64 = 3.0;

    /// A capture of `points` at `scale` pixels for each point with `lines` ([`drawn_image`]), and the
    /// drawn frame of each line in points from the top left corner.
    fn drawn_capture(
        points: CGSize,
        scale: f64,
        lines: &[(&str, CGPoint)],
    ) -> (CFRetained<CGImage>, Vec<(String, CGRect)>) {
        let image = drawn_image(points, scale, lines).expect("an image of the lines");
        let frames = lines
            .iter()
            .map(|&(text, top_left)| (text.to_owned(), CGRect::new(top_left, drawn_line(text).size())))
            .collect();
        (image, frames)
    }

    fn is_near(recognized: &[RecognizedLine], drawn: &[(String, CGRect)]) -> bool {
        let center = |frame: CGRect| {
            CGPoint::new(
                frame.origin.x + frame.size.width / 2.0,
                frame.origin.y + frame.size.height / 2.0,
            )
        };
        recognized.len() == drawn.len()
            && recognized.iter().zip(drawn).all(|(line, (text, frame))| {
                let (recognized_center, drawn_center) = (center(line.frame), center(*frame));
                line.text == *text
                    && (recognized_center.x - drawn_center.x).abs() <= CENTER_TOLERANCE
                    && (recognized_center.y - drawn_center.y).abs() <= CENTER_TOLERANCE
            })
    }

    #[test]
    #[ignore = "starts a build of TypeAlike as the helper, which runs Vision"]
    fn real_helper_keeps_the_text_the_order_and_the_frames_of_drawn_lines() {
        let lines_of = |points: CGSize| {
            [
                ("Brown fox 42", CGPoint::new(12.0, 14.0)),
                (
                    "Quiet jump 7",
                    CGPoint::new(points.width * 0.45, points.height * 0.6),
                ),
            ]
        };
        let captures = [
            (CGSize::new(300.0, 120.0), 1.0),
            (CGSize::new(600.0, 240.0), 2.0),
            (CGSize::new(451.0, 200.0), 2.0),
        ]
        .map(|(points, scale)| (points, drawn_capture(points, scale, &lines_of(points))));
        let mut recognizer = real_recognizer();

        let checks = captures.map(|(points, (image, drawn))| {
            let lines = recognizer
                .recognize(&image, points, Instant::now())
                .expect("the helper reads the capture");
            (is_near(&lines, &drawn), lines, drawn)
        });

        assert!(checks.iter().all(|(is_near, _, _)| *is_near), "{checks:?}");
    }
}
