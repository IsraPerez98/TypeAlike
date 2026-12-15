//! Reads the text of the focused window from its pixels, for apps whose accessibility tree has no
//! text: `ScreenCaptureKit` captures a band of the window around the focused field, and Vision
//! recognizes the text in it. This needs the Screen & System Audio Recording permission.

mod recovery;

use std::cmp::Reverse;
use std::hash::{DefaultHasher, Hasher};
use std::ptr::{self, NonNull};
use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use block2::RcBlock;
use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2::AllocAnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::NSWorkspace;
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, CGPreflightScreenCaptureAccess, CGRequestScreenCaptureAccess,
};
use objc2_foundation::{NSArray, NSDictionary, NSError, NSString, NSURL};
use objc2_screen_capture_kit::{
    SCContentFilter, SCScreenshotManager, SCShareableContent, SCStreamConfiguration, SCWindow,
};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};
use typealike_core::controller::{Delivery, DeliverySink};
use typealike_core::desktop::{
    Confidence, CursorLook, EnergySaver, OcrAvailability, OcrRead, PixelColor, ReadArea, ScreenLine,
    ScreenPixels, ScreenRect, ScreenText,
};

use crate::accessibility::{self, ROLE_ATTRIBUTE, WEB_AREA_ROLE, WINDOW_ROLE};
use crate::energy_saver;
use crate::focus::{self, FocusedField, FrontWindow};
use crate::geometry::{contains, intersection, moved_by, screen_rect};
use recovery::{Recovery, RecoveryAction, ReplaceReason};

/// The height of the window above and below the field that the OCR reads, in points. Core keeps
/// only the lines nearest to the caret, so an OCR of the lines farther away is wasted work.
const BAND_POINTS: f64 = 600.0;
/// The most elements that the OCR reads on the way up from the focused field to its window.
const MAX_CONTENT_DEPTH: usize = 64;
const SPLIT_GROUP_ROLE: &str = "AXSplitGroup";
/// The least width, in points, that a pane leaves for the other panes of a window that is one web
/// page, such as a sidebar.
const MIN_PANE_MARGIN: f64 = 40.0;
/// The least share of the height of a web area that a pane in it covers. A pane beside a sidebar
/// is tall, and a box around the field, such as the row of a composer, is not.
const MIN_PANE_HEIGHT_SHARE: f64 = 0.5;
/// The most points between the edges of a web area and of its window when it fills the window.
const FILL_SLACK: f64 = 2.0;
/// The most points above a web area that fills its window, for the title bar.
const TITLE_BAR_HEIGHT: f64 = 32.0;
/// `ScreenCaptureKit` answers in about 100 ms. A longer wait means that the capture failed.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(3);
/// The longest wait for one recognition by Vision, which itself has no time limit. A recognition
/// takes about 200 ms. It is shorter than the deadline of a screen read in core (5 s), so that the
/// read answers without lines, and core keeps the lines of the tree, before core ends the read.
const RECOGNITION_DEADLINE: Duration = Duration::from_secs(4);
const SCREEN_RECORDING_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
const WARM_UP_WIDTH: usize = 120;
const WARM_UP_HEIGHT: usize = 40;
/// The bars of the letters "HI" in the warm-up image, which Vision reads as "HI".
const WARM_UP_BARS: [PixelRect; 4] = [
    PixelRect {
        left: 10,
        top: 10,
        right: 13,
        bottom: 30,
    },
    PixelRect {
        left: 22,
        top: 10,
        right: 25,
        bottom: 30,
    },
    PixelRect {
        left: 10,
        top: 19,
        right: 25,
        bottom: 22,
    },
    PixelRect {
        left: 32,
        top: 10,
        right: 35,
        bottom: 30,
    },
];
const GRAY_PIXEL_BITS: usize = 8;
const BLACK: u8 = 0;
const WHITE: u8 = u8::MAX;

/// Tells whether the user gave TypeAlike the Screen & System Audio Recording permission.
pub(crate) fn is_permitted() -> bool {
    CGPreflightScreenCaptureAccess()
}

/// Tells whether TypeAlike can do an OCR now.
pub(crate) fn availability() -> OcrAvailability {
    if !is_permitted() {
        return OcrAvailability::NotPermitted;
    }
    if energy_saver::read() == EnergySaver::On {
        return OcrAvailability::SavingPower;
    }
    OcrAvailability::Ready
}

/// Asks for the Screen & System Audio Recording permission. The first time, macOS shows its prompt
/// and adds TypeAlike to the list in System Settings. Then System Settings opens at that list.
pub(crate) fn ask_for_permission() {
    if CGRequestScreenCaptureAccess() {
        return;
    }
    let Some(url) = NSURL::URLWithString(&NSString::from_str(SCREEN_RECORDING_SETTINGS)) else {
        return;
    };
    if !NSWorkspace::sharedWorkspace().openURL(&url) {
        tracing::warn!("failed to open the screen recording settings");
    }
}

/// The OCR of the focused window. It keeps the lines of its last OCR, so that a capture with the
/// same pixels needs no other OCR.
pub(crate) struct Ocr {
    last: Option<Recognition>,
    recognizer: Recognizer,
}

/// The lines of one OCR of a window.
struct Recognition {
    input: RecognitionInput,
    lines: Vec<RecognizedLine>,
}

/// What gives the lines of an OCR: the window and the hash of its pixels.
#[derive(PartialEq, Eq)]
struct RecognitionInput {
    window: u32,
    pixels_hash: u64,
}

/// A line that the OCR recognized, with its frame in points from the top left corner of the band.
struct RecognizedLine {
    text: String,
    frame: CGRect,
    confidence: Confidence,
}

/// A capture of a band of a window.
struct Capture {
    image: CFRetained<CGImage>,
    window: u32,
    band: CGRect,
    scale: f64,
}

impl Ocr {
    /// Creates the OCR, with the thread that runs Vision.
    pub(crate) fn new() -> Self {
        Self {
            last: None,
            recognizer: Recognizer::new(recognize, RECOGNITION_DEADLINE),
        }
    }

    /// Reads the text near the focused field of the app of `process` from a capture of the area
    /// of `ocr` in its window. `None` for a password field, or when the
    /// capture or the OCR fails.
    /// A field that shows its text only on the screen and gives no caret also gets the look at its
    /// block cursor in the same capture.
    pub(crate) fn read(&mut self, process: i32, ocr: OcrRead) -> (Option<ScreenText>, Option<CursorLook>) {
        let Some(field) = focus::focused_field(process) else {
            return (None, None);
        };
        let field_window = FieldWindow::of(&field, ocr.area);
        let mut run = OcrRun::default();
        let started = Instant::now();
        let capture = capture_band(process, field_window);
        run.capture = Some(started.elapsed());
        let cursor = capture.as_ref().and_then(|capture| cursor_look(capture, &field));
        let typing_area = (!field.shows_text_only_on_screen).then_some(field.frame);
        let text = capture.and_then(|capture| {
            let lines = self.recognize_capture(&capture, typing_area, &mut run)?;
            Some(screen_text_of(
                lines,
                capture.band.origin,
                field.caret,
                field.frame,
            ))
        });
        run.log(ocr.area);
        (text, cursor)
    }

    /// Reads the text of `window`, the front window of the app of `process`, which can be without
    /// the focus, from a capture of the band around its field. The capture also holds the parts of
    /// the window that other windows cover. It reads the pixels of the field, because the text of
    /// the field also counts. `None` when the capture or the OCR fails, as for a window on another
    /// space.
    pub(crate) fn read_window(
        &mut self,
        process: i32,
        window: &FrontWindow,
        ocr: OcrRead,
    ) -> Option<ScreenText> {
        let field_window = FieldWindow {
            visible_part: window.field,
            title: window.title.clone(),
            content: None,
        };
        let mut run = OcrRun::default();
        let started = Instant::now();
        let capture = capture_band(process, field_window);
        run.capture = Some(started.elapsed());
        let text = capture.and_then(|capture| {
            let lines = self.recognize_capture(&capture, None, &mut run)?;
            Some(screen_text_of(lines, capture.band.origin, None, window.field))
        });
        run.log(ocr.area);
        text
    }

    /// Recognizes the lines of `capture` unless the last OCR had the same pixels outside of
    /// `typing_area` ([`pixels_hash`]). Notes the time of each step in `run`.
    fn recognize_capture(
        &mut self,
        capture: &Capture,
        typing_area: Option<CGRect>,
        run: &mut OcrRun,
    ) -> Option<&[RecognizedLine]> {
        run.pixels = Some((
            CGImage::width(Some(&capture.image)),
            CGImage::height(Some(&capture.image)),
        ));
        let hash_started = Instant::now();
        let input = RecognitionInput {
            window: capture.window,
            pixels_hash: pixels_hash(capture, typing_area)?,
        };
        run.hash = Some(hash_started.elapsed());
        run.is_unchanged = self.last.as_ref().is_some_and(|last| last.input == input);
        if !run.is_unchanged {
            let vision_started = Instant::now();
            let lines = self
                .recognizer
                .recognize(&capture.image, capture.band.size, vision_started);
            run.vision = Some(vision_started.elapsed());
            run.vision_stop = lines.as_ref().err().cloned();
            self.last = Some(Recognition {
                lines: lines.ok()?,
                input,
            });
        }
        let lines = &self.last.as_ref()?.lines;
        run.lines = Some(lines.len());
        Some(lines)
    }
}

/// Looks for the block cursor of the focused field of the app of `process` in a capture of the
/// field, without OCR. `None` when the field does not show its text only on the screen, gives a
/// caret, or the capture fails.
pub(crate) fn look_at_cursor(process: i32) -> Option<CursorLook> {
    let field = focus::focused_field(process)?;
    let started = Instant::now();
    let capture = capture_band(process, FieldWindow::of(&field, ReadArea::Window));
    tracing::debug!(capture = ?started.elapsed(), "captured the field for its cursor");
    cursor_look(&capture?, &field)
}

/// The block cursors in the pixels of `field` in `capture`, when the field shows its text only on
/// the screen and gives no caret.
fn cursor_look(capture: &Capture, field: &FocusedField) -> Option<CursorLook> {
    if !field.shows_text_only_on_screen || field.caret.is_some() {
        return None;
    }
    let pixels = field_pixels(&capture.image, capture.band, capture.scale, field.frame)?;
    Some(CursorLook {
        field: screen_rect(field.frame),
        blocks: pixels.cursor_blocks(),
    })
}

/// The steps of one OCR and their times, for the logs. A step that did not run has no value.
#[derive(Debug, Default)]
struct OcrRun {
    /// The time of the capture by `ScreenCaptureKit`, also when it failed.
    capture: Option<Duration>,
    /// The width and the height of the captured image, in pixels.
    pixels: Option<(usize, usize)>,
    hash: Option<Duration>,
    /// Whether the last OCR had the same pixels, so that Vision did not run.
    is_unchanged: bool,
    /// The time of the recognition by Vision, also when it failed.
    vision: Option<Duration>,
    /// Why the recognition gave no lines, if it ran and gave none.
    vision_stop: Option<RecognitionStop>,
    lines: Option<usize>,
}

impl OcrRun {
    /// Writes the run of an OCR of `area` to the log and, with the `suggestion-log` feature, to the
    /// suggestion log.
    fn log(&self, area: ReadArea) {
        tracing::debug!(?area, run = ?self, "OCR read");
        #[cfg(feature = "suggestion-log")]
        {
            let error = self.vision_stop.as_ref().and_then(RecognitionStop::error);
            let underlying = error.and_then(|error| error.underlying.as_ref());
            tracing::info!(
                target: typealike_core::SUGGESTION_LOG_TARGET,
                ?area,
                capture_ms = self.capture.map(milliseconds),
                width = self.pixels.map(|(width, _)| width),
                height = self.pixels.map(|(_, height)| height),
                hash_ms = self.hash.map(milliseconds),
                is_unchanged = self.is_unchanged,
                vision_ms = self.vision.map(milliseconds),
                vision_stop = self.vision_stop.as_ref().map(RecognitionStop::name),
                vision_error_domain = error.map(|error| error.top.domain.as_str()),
                vision_error_code = error.map(|error| error.top.code),
                vision_underlying_domain = underlying.map(|code| code.domain.as_str()),
                vision_underlying_code = underlying.map(|code| code.code),
                lines = self.lines,
                "ran OCR"
            );
        }
    }
}

#[cfg(feature = "suggestion-log")]
fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Why a recognition by Vision gave no lines.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RecognitionStop {
    /// Vision failed with this error.
    Failed(VisionError),
    /// The thread of the recognizer did not run, for example because it failed to start.
    WorkerStopped,
    /// Vision gave no answer within the deadline, and the recognition still runs.
    PastDeadline,
    /// A recognition past its deadline still runs, so no other recognition started.
    Busy,
}

impl RecognitionStop {
    /// The name of the stop in the logs.
    #[cfg(feature = "suggestion-log")]
    fn name(&self) -> &'static str {
        match self {
            Self::Failed(_) => "Failed",
            Self::WorkerStopped => "WorkerStopped",
            Self::PastDeadline => "PastDeadline",
            Self::Busy => "Busy",
        }
    }

    #[cfg(feature = "suggestion-log")]
    fn error(&self) -> Option<&VisionError> {
        match self {
            Self::Failed(error) => Some(error),
            _ => None,
        }
    }
}

/// The error of a failed recognition by Vision: the domain and the code of its `NSError`, and of
/// the first error under it, which often tells the cause. It holds no text of the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
struct VisionError {
    top: ErrorCode,
    underlying: Option<ErrorCode>,
}

/// The domain and the code of an `NSError`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ErrorCode {
    domain: String,
    code: isize,
}

impl VisionError {
    fn of(error: &NSError) -> Self {
        Self {
            top: ErrorCode::of(error),
            underlying: error
                .underlyingErrors()
                .firstObject()
                .map(|underlying| ErrorCode::of(&underlying)),
        }
    }
}

impl ErrorCode {
    fn of(error: &NSError) -> Self {
        Self {
            domain: error.domain().to_string(),
            code: error.code(),
        }
    }
}

/// What a recognition by Vision gives: its lines, or its error.
type VisionAnswer = Result<Vec<RecognizedLine>, VisionError>;

/// A function that recognizes the lines of an image, which shows a size in points of the screen.
type RecognizeFn = dyn Fn(&CGImage, CGSize) -> VisionAnswer + Send + Sync;

/// Runs the recognitions of Vision one at a time on a worker thread, and waits for each at most for
/// its deadline. A recognition that never returns thus stops no screen read. While a recognition
/// past its deadline runs, the recognizer starts no other one: Vision runs the recognitions of a
/// process one after the other, so a new one would wait behind it. After a recognition that hangs
/// or a streak of failures, the recognizer starts a new worker ([`Recovery`]).
struct Recognizer {
    recognize: Arc<RecognizeFn>,
    jobs: mpsc::Sender<RecognitionJob>,
    deadline: Duration,
    /// The answer of the recognition past its deadline, which comes when that recognition ends.
    late: Option<mpsc::Receiver<VisionAnswer>>,
    /// The answers of the recognitions of the workers that the recognizer gave up on. Vision cannot
    /// cancel a recognition, so each of these workers keeps its thread until its recognition ends.
    hung: Vec<mpsc::Receiver<VisionAnswer>>,
    recovery: Recovery,
}

/// One image for the thread of the recognizer, and where its lines go.
struct RecognitionJob {
    image: CFRetained<CGImage>,
    size: CGSize,
    answer: mpsc::Sender<VisionAnswer>,
}

impl Recognizer {
    /// Starts the worker that runs `recognize` for each image, and waits for each answer at most
    /// for `deadline`.
    fn new(
        recognize: impl Fn(&CGImage, CGSize) -> VisionAnswer + Send + Sync + 'static,
        deadline: Duration,
    ) -> Self {
        let recognize: Arc<RecognizeFn> = Arc::new(recognize);
        Self {
            jobs: start_worker(&recognize),
            recognize,
            deadline,
            late: None,
            hung: Vec::new(),
            recovery: Recovery::new(),
        }
    }

    /// Recognizes the lines of `image`, which shows `size` points of the screen, in a recognition
    /// that starts at `now`.
    fn recognize(
        &mut self,
        image: &CFRetained<CGImage>,
        size: CGSize,
        now: Instant,
    ) -> Result<Vec<RecognizedLine>, RecognitionStop> {
        self.forget_ended_recognitions();
        match self.recovery.next_action(now, self.hung.len()) {
            RecoveryAction::Run => {}
            RecoveryAction::StayBusy => return Err(RecognitionStop::Busy),
            RecoveryAction::StayOff => {
                self.log_stay_off();
                return Err(RecognitionStop::Busy);
            }
            RecoveryAction::ReplaceWorker(reason) => self.replace_worker(reason),
        }
        let (answer, answered) = mpsc::channel();
        let job = RecognitionJob {
            image: image.clone(),
            size,
            answer,
        };
        if self.jobs.send(job).is_err() {
            tracing::warn!("the thread of the OCR stopped");
            self.recovery.failed();
            return Err(RecognitionStop::WorkerStopped);
        }
        match answered.recv_timeout(self.deadline) {
            Ok(Ok(lines)) => {
                self.recovery.answered();
                Ok(lines)
            }
            Ok(Err(error)) => {
                self.recovery.failed();
                Err(RecognitionStop::Failed(error))
            }
            Err(RecvTimeoutError::Timeout) => {
                tracing::warn!(deadline = ?self.deadline, "a recognition of Vision ran past its deadline");
                self.recovery.ran_past_deadline(now);
                self.late = Some(answered);
                Err(RecognitionStop::PastDeadline)
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.recovery.failed();
                Err(RecognitionStop::WorkerStopped)
            }
        }
    }

    /// Forgets the recognition past its deadline and each hung recognition that ended.
    fn forget_ended_recognitions(&mut self) {
        if self.late.as_ref().is_some_and(has_ended) {
            self.late = None;
            self.recovery.late_recognition_ended();
            tracing::info!("the recognition past its deadline ended");
        }
        let hung_before = self.hung.len();
        self.hung.retain(|hung| !has_ended(hung));
        if self.hung.len() < hung_before {
            tracing::info!(
                hung_workers = self.hung.len(),
                "a recognition that the OCR gave up on ended"
            );
            #[cfg(feature = "suggestion-log")]
            tracing::info!(
                target: typealike_core::SUGGESTION_LOG_TARGET,
                hung_workers = self.hung.len(),
                "a hung OCR worker ended"
            );
        }
    }

    /// Starts a new worker for the next recognitions. The old worker ends after its recognition,
    /// also one that runs past its deadline, because it gets no other job.
    fn replace_worker(&mut self, reason: ReplaceReason) {
        self.hung.extend(self.late.take());
        self.jobs = start_worker(&self.recognize);
        tracing::warn!(
            ?reason,
            hung_workers = self.hung.len(),
            "replaced the thread of the OCR"
        );
        #[cfg(feature = "suggestion-log")]
        tracing::info!(
            target: typealike_core::SUGGESTION_LOG_TARGET,
            ?reason,
            hung_workers = self.hung.len(),
            "replaced the OCR worker"
        );
    }

    fn log_stay_off(&self) {
        tracing::error!(
            hung_workers = self.hung.len(),
            "the OCR stays off, because too many recognitions of Vision hang"
        );
        #[cfg(feature = "suggestion-log")]
        tracing::info!(
            target: typealike_core::SUGGESTION_LOG_TARGET,
            hung_workers = self.hung.len(),
            "kept the OCR off"
        );
    }
}

/// Starts a thread that runs `recognize` for each job, and returns where its jobs go. When the
/// thread fails to start, each job fails to send.
fn start_worker(recognize: &Arc<RecognizeFn>) -> mpsc::Sender<RecognitionJob> {
    let (jobs, received) = mpsc::channel::<RecognitionJob>();
    let recognize = Arc::clone(recognize);
    let worker = thread::Builder::new().name("OCR".to_owned()).spawn(move || {
        for job in received {
            let lines = autoreleasepool(|_| recognize(&job.image, job.size));
            if job.answer.send(lines).is_err() {
                tracing::debug!("a recognition ended after its read stopped to wait for it");
            }
        }
    });
    if let Err(error) = worker {
        tracing::warn!(%error, "failed to start the thread of the OCR");
    }
    jobs
}

/// Whether the recognition that gives its answer to `answer` ended, with or without an answer.
fn has_ended(answer: &mpsc::Receiver<VisionAnswer>) -> bool {
    !matches!(answer.try_recv(), Err(TryRecvError::Empty))
}

/// The warm-up of the Accurate level, once in each process. Vision loads the model of that level
/// at the first recognition of a process, which took about 24 s in a new build.
pub(crate) struct AccurateWarmUp {
    is_started: bool,
    deliver: DeliverySink,
}

impl AccurateWarmUp {
    /// Creates the warm-up, which tells `deliver` when it ends.
    pub(crate) fn new(deliver: DeliverySink) -> Self {
        Self {
            is_started: false,
            deliver,
        }
    }

    /// Starts the warm-up the first time, on a queue with a low priority and off the thread of
    /// the screen reads. It tells `deliver` when it ends, also when it failed.
    pub(crate) fn start(&mut self) {
        if self.is_due() {
            let deliver = Arc::clone(&self.deliver);
            DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::Utility))
                .exec_async(move || {
                    warm_up_accurate();
                    deliver(Delivery::OcrWarmUpEnded);
                });
        }
    }

    /// Tells whether the warm-up starts now, and then counts it as started.
    fn is_due(&mut self) -> bool {
        !std::mem::replace(&mut self.is_started, true)
    }
}

/// Recognizes the letters of a small image at the Accurate level, so that Vision loads its model,
/// and tells whether the model loaded. A recognition without lines can leave the model unloaded, so
/// it counts as failed.
fn warm_up_accurate() -> bool {
    let started = Instant::now();
    let lines = warm_up_image().and_then(|image| recognize(&image, CGSize::ZERO).ok());
    let is_loaded = lines.as_ref().is_some_and(|lines| !lines.is_empty());
    tracing::debug!(
        duration = ?started.elapsed(),
        lines = lines.as_ref().map(Vec::len),
        "OCR warm-up of the accurate level"
    );
    #[cfg(feature = "suggestion-log")]
    tracing::info!(
        target: typealike_core::SUGGESTION_LOG_TARGET,
        duration_ms = milliseconds(started.elapsed()),
        lines = lines.as_ref().map(Vec::len),
        "warmed up OCR"
    );
    is_loaded
}

/// Makes the image of the warm-up from [`warm_up_pixels`].
fn warm_up_image() -> Option<CFRetained<CGImage>> {
    let pixels = CFData::from_bytes(&warm_up_pixels());
    let provider = CGDataProvider::with_cf_data(Some(&pixels))?;
    let gray = CGColorSpace::new_device_gray()?;
    // SAFETY: the provider holds one gray byte for each pixel, and the decode array can be null.
    unsafe {
        CGImage::new(
            WARM_UP_WIDTH,
            WARM_UP_HEIGHT,
            GRAY_PIXEL_BITS,
            GRAY_PIXEL_BITS,
            WARM_UP_WIDTH,
            Some(&gray),
            CGBitmapInfo::empty(),
            Some(&provider),
            ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

/// The gray pixels of the warm-up image, row by row: the [`WARM_UP_BARS`] in black on white.
/// A blank image does not load the model that reads the letters.
fn warm_up_pixels() -> Vec<u8> {
    (0..WARM_UP_HEIGHT)
        .flat_map(|row| {
            (0..WARM_UP_WIDTH).map(move |column| {
                let is_bar = WARM_UP_BARS.iter().any(|bar| {
                    (bar.left..bar.right).contains(&column) && (bar.top..bar.bottom).contains(&row)
                });
                if is_bar { BLACK } else { WHITE }
            })
        })
        .collect()
}

/// What the AX window of the focused field tells about the window to capture.
struct FieldWindow {
    /// The part of the field in the frame of its window, or all of the field when that frame is
    /// unknown or holds no part of it. A long text view that scrolled has a frame taller than its
    /// window.
    visible_part: CGRect,
    /// The title of the window. Two windows of one app can have the same frame.
    title: Option<String>,
    /// The frame of the content that holds the field for an OCR of [`ReadArea::Content`], or of the
    /// field for an OCR of [`ReadArea::Field`].
    content: Option<CGRect>,
}

impl FieldWindow {
    fn of(field: &FocusedField, area: ReadArea) -> Self {
        let window = field.window.as_deref().and_then(accessibility::frame);
        Self {
            visible_part: window
                .and_then(|window| intersection(field.frame, window))
                .unwrap_or(field.frame),
            title: field.window_title.clone(),
            content: area_frame(field, area, window),
        }
    }
}

/// Reads the frame of `area` around `field` in its `window`: `None` for the whole window.
pub(crate) fn area_frame(field: &FocusedField, area: ReadArea, window: Option<CGRect>) -> Option<CGRect> {
    match area {
        ReadArea::Window => None,
        ReadArea::Content => content_frame(field, window),
        ReadArea::Field => Some(field.frame),
    }
}

/// Reads the frame of the content that holds `field`: the element at [`content_position`] on the
/// way up from the field to its window. A web area that fills `window` gives the pane in it that
/// holds the field ([`pane_in_web_area`]).
fn content_frame(field: &FocusedField, window: Option<CGRect>) -> Option<CGRect> {
    let mut elements = Vec::new();
    let mut roles = Vec::new();
    let mut next = Some(field.element.clone());
    while let Some(element) = next
        && roles.len() < MAX_CONTENT_DEPTH
    {
        let role = accessibility::copy_string(&element, ROLE_ATTRIBUTE);
        if role.as_deref() == Some(WINDOW_ROLE) {
            break;
        }
        next = accessibility::parent(&element);
        elements.push(element);
        roles.push(role);
    }
    let position = content_position(&roles)?;
    let content = accessibility::frame(&elements[position])?;
    let is_web_area = roles[position].as_deref() == Some(WEB_AREA_ROLE);
    let Some(window) = window.filter(|&window| is_web_area && fills(content, window)) else {
        return Some(content);
    };
    let inner_frames: Vec<_> = elements[1..position]
        .iter()
        .map(|element| accessibility::frame(element))
        .collect();
    Some(pane_in_web_area(&inner_frames, content, window))
}

/// Returns the pane that holds the field in `web_area`, the frame of the outermost web area above
/// the field. When that web area fills `window`, as in an editor that is one web page (VS Code,
/// Notion), the pane is the outermost of `inner_frames` that is at least [`MIN_PANE_MARGIN`]
/// narrower than the web area and at least half as tall ([`MIN_PANE_HEIGHT_SHARE`]), such as the
/// page beside a sidebar. `inner_frames` are the frames of
/// the elements between the field and the web area, from the field up. Else the pane is the web
/// area, so that a field in a full page does not crop the page to the field.
fn pane_in_web_area(inner_frames: &[Option<CGRect>], web_area: CGRect, window: CGRect) -> CGRect {
    if !fills(web_area, window) {
        return web_area;
    }
    inner_frames
        .iter()
        .rev()
        .flatten()
        .find(|frame| {
            frame.size.width <= web_area.size.width - MIN_PANE_MARGIN
                && frame.size.height >= web_area.size.height * MIN_PANE_HEIGHT_SHARE
        })
        .copied()
        .unwrap_or(web_area)
}

/// Whether `area` fills `window`, except for the title bar of the window.
fn fills(area: CGRect, window: CGRect) -> bool {
    (area.origin.x - window.origin.x).abs() <= FILL_SLACK
        && (area.size.width - window.size.width).abs() <= FILL_SLACK
        && area.size.height >= window.size.height - TITLE_BAR_HEIGHT
}

/// Returns the position in `path`, the roles from the focused field up to its window, of the
/// element that holds the content of the field: the outermost web area above the field, which is
/// the page in a browser, else the nearest pane of a split group, such as the editor of Notes
/// beside its sidebar and its list of notes. A web area that the field is, such as the body of an
/// email in Mail, holds no other content.
fn content_position(path: &[Option<String>]) -> Option<usize> {
    let has_role = |role: &Option<String>, wanted: &str| role.as_deref() == Some(wanted);
    let outermost_web_area = path
        .iter()
        .rposition(|role| has_role(role, WEB_AREA_ROLE))
        .filter(|&position| position > 0);
    outermost_web_area.or_else(|| {
        path.windows(2)
            .position(|pair| has_role(&pair[1], SPLIT_GROUP_ROLE))
    })
}

/// Returns the part of `window` that a read keeps: the part of `content` in it, else the whole
/// window.
pub(crate) fn capture_area(window: CGRect, content: Option<CGRect>) -> CGRect {
    content
        .and_then(|content| intersection(content, window))
        .unwrap_or(window)
}

/// The screen text of `lines`, recognized in a band at `band_origin`, with the frames of the
/// `caret` and the `field`.
fn screen_text_of(
    lines: &[RecognizedLine],
    band_origin: CGPoint,
    caret: Option<CGRect>,
    field: CGRect,
) -> ScreenText {
    ScreenText {
        lines: lines
            .iter()
            .map(|line| ScreenLine {
                text: line.text.clone(),
                frame: screen_rect(moved_by(line.frame, band_origin)),
                confidence: line.confidence,
            })
            .collect(),
        caret: caret.map(screen_rect),
        field: screen_rect(field),
    }
}

/// Captures the band of the window of `process` around the field of `field_window`.
/// `ScreenCaptureKit` answers on a queue of its own, so this waits for the answer.
fn capture_band(process: i32, field_window: FieldWindow) -> Option<Capture> {
    let (sender, receiver) = mpsc::channel();
    let on_content = RcBlock::new(move |content: *mut SCShareableContent, error: *mut NSError| {
        // SAFETY: `ScreenCaptureKit` gives a valid error or null, which lives during the call.
        log_capture_error(unsafe { error.as_ref() }, "list the windows");
        // SAFETY: `ScreenCaptureKit` gives a valid object or null.
        let content = unsafe { Retained::retain(content) };
        let is_started =
            content.is_some_and(|content| start_capture(&content, process, &field_window, &sender));
        if !is_started {
            send_capture(&sender, None);
        }
    });
    // SAFETY: the block takes the argument types of the completion handler.
    unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(
            true,
            true,
            &on_content,
        );
    }
    receiver
        .recv_timeout(CAPTURE_TIMEOUT)
        .inspect_err(|error| tracing::debug!(%error, "the capture gave no answer"))
        .ok()
        .flatten()
}

/// Starts the capture of the band of the window of `process` around the field of `field_window`,
/// which goes to `sender`. Returns whether it started: the window can be off the screen.
fn start_capture(
    content: &SCShareableContent,
    process: i32,
    field_window: &FieldWindow,
    sender: &mpsc::Sender<Option<Capture>>,
) -> bool {
    let field = field_window.visible_part;
    // SAFETY: plain call on a valid object.
    let windows = unsafe { content.windows() };
    let holding = windows
        .iter()
        .filter(|window| is_window_of(window, process, field.mid()))
        .collect::<Vec<_>>();
    // SAFETY: plain calls on valid windows.
    let titles = holding
        .iter()
        .map(|window| unsafe { window.title() }.map(|title| title.to_string()))
        .collect::<Vec<_>>();
    let Some(window) = picked_window(&titles, field_window.title.as_deref()).map(|index| &holding[index])
    else {
        return false;
    };
    // SAFETY: plain calls on a valid window.
    let (frame, window_id) = unsafe { (window.frame(), window.windowID()) };
    let band = band_around(field, capture_area(frame, field_window.content));
    // SAFETY: plain calls on valid objects.
    let filter =
        unsafe { SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), window) };
    // SAFETY: plain call on a valid filter.
    let scale = f64::from(unsafe { SCShareableContent::infoForFilter(&filter).pointPixelScale() });
    let configuration = band_configuration(band, frame.origin, scale);
    let sender = sender.clone();
    let on_image = RcBlock::new(move |image: *mut CGImage, error: *mut NSError| {
        // SAFETY: `ScreenCaptureKit` gives a valid error or null, which lives during the call.
        log_capture_error(unsafe { error.as_ref() }, "capture the band");
        // SAFETY: `ScreenCaptureKit` gives a valid image or null, which the block does not own.
        let image = NonNull::new(image).map(|image| unsafe { CFRetained::retain(image) });
        let capture = image.map(|image| Capture {
            image,
            window: window_id,
            band,
            scale,
        });
        send_capture(&sender, capture);
    });
    // SAFETY: the block takes the argument types of the completion handler.
    unsafe {
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(
            &filter,
            &configuration,
            Some(&on_image),
        );
    }
    true
}

/// Logs the code of `error`, which `ScreenCaptureKit` gives when `step` fails.
fn log_capture_error(error: Option<&NSError>, step: &str) {
    if let Some(error) = error {
        tracing::debug!(code = error.code(), step, "ScreenCaptureKit gave an error");
    }
}

fn send_capture(sender: &mpsc::Sender<Option<Capture>>, capture: Option<Capture>) {
    if sender.send(capture).is_err() {
        tracing::debug!("a capture came after the read stopped to wait for it");
    }
}

/// Returns the index of the window to capture among windows with `titles`: the window with the
/// longest title that starts the title of the AX window, `title`, else the first window. Chrome
/// gives its name after the title of the page only in the AX title.
fn picked_window(titles: &[Option<String>], title: Option<&str>) -> Option<usize> {
    let longest_start = titles
        .iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            let candidate = candidate.as_deref().filter(|candidate| !candidate.is_empty())?;
            title?
                .starts_with(candidate)
                .then_some((candidate.len(), Reverse(index)))
        })
        .max()
        .map(|(_, Reverse(index))| index);
    longest_start.or_else(|| (!titles.is_empty()).then_some(0))
}

/// Whether `window` is a normal window of `process` that holds `point`.
fn is_window_of(window: &SCWindow, process: i32, point: CGPoint) -> bool {
    // SAFETY: plain calls on a valid window.
    let (owner, layer, frame) = unsafe {
        (
            window.owningApplication().map(|app| app.processID()),
            window.windowLayer(),
            window.frame(),
        )
    };
    owner == Some(process) && layer == 0 && contains(frame, point)
}

/// Returns the band of `area` from [`BAND_POINTS`] above `field` to [`BAND_POINTS`] below it,
/// as wide as the area.
fn band_around(field: CGRect, area: CGRect) -> CGRect {
    let top = (field.min().y - BAND_POINTS).max(area.min().y);
    let bottom = (field.max().y + BAND_POINTS).min(area.max().y);
    CGRect::new(
        CGPoint::new(area.origin.x, top),
        CGSize::new(area.size.width, (bottom - top).max(0.0)),
    )
}

/// The capture of `band` of the window at `window_origin`, at full resolution.
fn band_configuration(band: CGRect, window_origin: CGPoint, scale: f64) -> Retained<SCStreamConfiguration> {
    // SAFETY: plain calls on a new configuration.
    unsafe {
        let configuration = SCStreamConfiguration::new();
        configuration.setSourceRect(CGRect::new(
            CGPoint::new(band.origin.x - window_origin.x, band.origin.y - window_origin.y),
            band.size,
        ));
        configuration.setWidth(to_pixels(band.size.width, scale));
        configuration.setHeight(to_pixels(band.size.height, scale));
        configuration.setShowsCursor(false);
        configuration.setIgnoreShadowsSingleWindow(true);
        configuration
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "no conversion from f64 to usize exists without `as`, and `as` saturates"
)]
fn to_pixels(points: f64, scale: f64) -> usize {
    (points * scale).round() as usize
}

/// Hashes the pixels of `capture` outside of `typing_area`, so that the typed text and the caret in
/// a field do not change the hash. A field that shows its text only on the screen has no typing
/// area, because the OCR reads its text.
fn pixels_hash(capture: &Capture, typing_area: Option<CGRect>) -> Option<u64> {
    let image = &*capture.image;
    let data = CGDataProvider::data(CGImage::data_provider(Some(image)).as_deref())?;
    let layout = PixelLayout {
        width: CGImage::width(Some(image)),
        height: CGImage::height(Some(image)),
        bytes_per_row: CGImage::bytes_per_row(Some(image)),
        bytes_per_pixel: CGImage::bits_per_pixel(Some(image)) / 8,
    };
    let mask = PixelRect::of_typing_area(typing_area, capture.band.origin, capture.scale);
    // SAFETY: `data` is a copy of the pixels that nothing changes.
    let pixels = unsafe { data.as_bytes_unchecked() };
    Some(masked_hash(pixels, &layout, &mask))
}

/// How the pixels of an image lie in memory.
struct PixelLayout {
    width: usize,
    height: usize,
    bytes_per_row: usize,
    bytes_per_pixel: usize,
}

/// The columns `left..right` of the rows `top..bottom` of an image.
#[derive(Default)]
struct PixelRect {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
}

impl PixelRect {
    /// The pixels of `typing_area` in a band at `band_origin` with `scale` pixels for each point,
    /// or no pixel without a typing area.
    fn of_typing_area(typing_area: Option<CGRect>, band_origin: CGPoint, scale: f64) -> Self {
        typing_area.map_or_else(Self::default, |area| Self {
            left: to_pixels(area.min().x - band_origin.x, scale),
            top: to_pixels(area.min().y - band_origin.y, scale),
            right: to_pixels(area.max().x - band_origin.x, scale),
            bottom: to_pixels(area.max().y - band_origin.y, scale),
        })
    }
}

/// Hashes `pixels` outside of `mask`. The padding at the end of each row does not count.
fn masked_hash(pixels: &[u8], layout: &PixelLayout, mask: &PixelRect) -> u64 {
    let row_bytes = layout.width * layout.bytes_per_pixel;
    let mask_start = mask.left.min(layout.width) * layout.bytes_per_pixel;
    let mask_end = mask.right.min(layout.width) * layout.bytes_per_pixel;
    let mut hasher = DefaultHasher::new();
    for (row, bytes) in pixels
        .chunks(layout.bytes_per_row)
        .take(layout.height)
        .enumerate()
    {
        let shown = &bytes[..row_bytes.min(bytes.len())];
        if (mask.top..mask.bottom).contains(&row) {
            hasher.write(shown.get(..mask_start).unwrap_or(shown));
            hasher.write(shown.get(mask_end..).unwrap_or_default());
        } else {
            hasher.write(shown);
        }
    }
    hasher.finish()
}

/// Where the red, the green and the blue byte of a pixel lie, from the first byte of the pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ChannelOffsets {
    red: usize,
    green: usize,
    blue: usize,
}

impl ChannelOffsets {
    /// The offsets in an image of 4 bytes for each pixel, with its alpha byte as `alpha` tells and
    /// its bytes in `byte_order`. `None` for another layout.
    fn of(alpha: CGImageAlphaInfo, byte_order: CGImageByteOrderInfo, bytes_per_pixel: usize) -> Option<Self> {
        const FOUR_BYTES: usize = 4;
        if bytes_per_pixel != FOUR_BYTES {
            return None;
        }
        let is_alpha_first = [
            CGImageAlphaInfo::PremultipliedFirst,
            CGImageAlphaInfo::First,
            CGImageAlphaInfo::NoneSkipFirst,
        ]
        .contains(&alpha);
        let is_alpha_last = [
            CGImageAlphaInfo::PremultipliedLast,
            CGImageAlphaInfo::Last,
            CGImageAlphaInfo::NoneSkipLast,
        ]
        .contains(&alpha);
        let is_little_endian = byte_order == CGImageByteOrderInfo::Order32Little;
        let is_big_endian = [
            CGImageByteOrderInfo::Order32Big,
            CGImageByteOrderInfo::OrderDefault,
        ]
        .contains(&byte_order);
        let [red, green, blue] = match (is_alpha_first, is_alpha_last) {
            (true, _) if is_little_endian => [2, 1, 0],
            (true, _) if is_big_endian => [1, 2, 3],
            (_, true) if is_little_endian => [3, 2, 1],
            (_, true) if is_big_endian => [0, 1, 2],
            _ => return None,
        };
        Some(Self { red, green, blue })
    }
}

/// The pixels of `field` in `image`, a capture of `band` with `scale` pixels for each point, with
/// one pixel for each point. `None` when the image has another layout of its bytes, or does not
/// show the field.
fn field_pixels(image: &CGImage, band: CGRect, scale: f64, field: CGRect) -> Option<ScreenPixels> {
    let area = screen_rect(intersection(field, band)?);
    let data = CGDataProvider::data(CGImage::data_provider(Some(image)).as_deref())?;
    let layout = PixelLayout {
        width: CGImage::width(Some(image)),
        height: CGImage::height(Some(image)),
        bytes_per_row: CGImage::bytes_per_row(Some(image)),
        bytes_per_pixel: CGImage::bits_per_pixel(Some(image)) / 8,
    };
    let offsets = ChannelOffsets::of(
        CGImage::alpha_info(Some(image)),
        CGImage::byte_order_info(Some(image)),
        layout.bytes_per_pixel,
    )?;
    // SAFETY: `data` is a copy of the pixels that nothing changes.
    let pixels = unsafe { data.as_bytes_unchecked() };
    let colors = colors_at_points(pixels, &layout, offsets, area, band.origin, scale)?;
    ScreenPixels::new(area, colors)
}

/// The color of each point of `area`, in global points, in the `pixels` of a band at `band_origin`
/// with `scale` pixels for each point: the color of the top left pixel of the point. `None` when
/// the pixels do not hold all of `area`.
fn colors_at_points(
    pixels: &[u8],
    layout: &PixelLayout,
    offsets: ChannelOffsets,
    area: ScreenRect,
    band_origin: CGPoint,
    scale: f64,
) -> Option<Vec<PixelColor>> {
    let columns = (area.left..area.right)
        .map(|column| to_pixels(f64::from(column) - band_origin.x, scale))
        .collect::<Vec<_>>();
    let mut colors = Vec::new();
    for row in area.top..area.bottom {
        let pixel_row = to_pixels(f64::from(row) - band_origin.y, scale);
        if pixel_row >= layout.height {
            return None;
        }
        let row_start = pixel_row * layout.bytes_per_row;
        for &column in &columns {
            if column >= layout.width {
                return None;
            }
            let start = row_start + column * layout.bytes_per_pixel;
            let pixel = pixels.get(start..start + layout.bytes_per_pixel)?;
            colors.push(PixelColor {
                red: pixel[offsets.red],
                green: pixel[offsets.green],
                blue: pixel[offsets.blue],
            });
        }
    }
    Some(colors)
}

/// Recognizes the lines of text in `image`, which shows `size` points of the screen, at the
/// Accurate level. The Fast level reads only a few languages that use the Latin script.
fn recognize(image: &CGImage, size: CGSize) -> VisionAnswer {
    // SAFETY: plain calls on new objects.
    let request = unsafe { VNRecognizeTextRequest::init(VNRecognizeTextRequest::alloc()) };
    request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
    request.setUsesLanguageCorrection(true);
    request.setAutomaticallyDetectsLanguage(true);
    // SAFETY: an empty dictionary is a valid set of options.
    let handler = unsafe {
        VNImageRequestHandler::initWithCGImage_options(
            VNImageRequestHandler::alloc(),
            image,
            &NSDictionary::new(),
        )
    };
    let requests: Retained<NSArray<VNRequest>> =
        NSArray::from_retained_slice(&[Retained::into_super(Retained::into_super(request.clone()))]);
    if let Err(error) = handler.performRequests_error(&requests) {
        let error = VisionError::of(&error);
        tracing::warn!(?error, "failed to recognize the text of the window");
        return Err(error);
    }
    let observations = request.results().unwrap_or_default();
    Ok(observations
        .iter()
        .filter_map(|observation| {
            let candidate = observation.topCandidates(1).firstObject()?;
            Some(RecognizedLine {
                text: candidate.string().to_string(),
                // SAFETY: plain call on a valid observation.
                frame: frame_in_band(unsafe { observation.boundingBox() }, size),
                confidence: Confidence::from_fraction(candidate.confidence()),
            })
        })
        .collect())
}

/// Turns `bounds`, which Vision gives as fractions of the image from its bottom left corner, into
/// points from the top left corner of a band of `size` points.
fn frame_in_band(bounds: CGRect, size: CGSize) -> CGRect {
    CGRect::new(
        CGPoint::new(
            bounds.origin.x * size.width,
            (1.0 - bounds.origin.y - bounds.size.height) * size.height,
        ),
        CGSize::new(bounds.size.width * size.width, bounds.size.height * size.height),
    )
}

#[cfg(test)]
mod tests {
    use std::ffi::c_void;
    use std::fmt::Write as _;

    use std::sync::Mutex;

    use objc2::runtime::AnyObject;
    use objc2_core_foundation::{CFType, CFURL};
    use objc2_foundation::NSUnderlyingErrorKey;

    use super::*;
    use crate::geometry::frame;

    #[test]
    fn window_with_the_title_of_the_field_window_is_picked() {
        let titles = [
            Some("Inbox".to_owned()),
            Some("Spring Meetup".to_owned()),
            Some("Spring".to_owned()),
        ];
        let cases = [
            (&titles[..], Some("Spring Meetup - Google Chrome"), Some(1)),
            (&titles[..], Some("Inbox"), Some(0)),
            (&titles[..], Some("Other - Google Chrome"), Some(0)),
            (&titles[..], None, Some(0)),
            (&[][..], Some("Spring Meetup - Google Chrome"), None),
        ];

        let picks = cases.map(|(titles, title, _)| picked_window(titles, title));

        assert_eq!(picks, cases.map(|(_, _, pick)| pick));
    }

    /// The longest time that a test recognition runs before it answers.
    const TEST_DEADLINE: Duration = Duration::from_millis(200);
    const AN_HOUR: Duration = Duration::from_hours(1);

    fn made_up_vision_error() -> VisionError {
        VisionError {
            top: ErrorCode {
                domain: "com.example.vision".to_owned(),
                code: 9,
            },
            underlying: None,
        }
    }

    #[test]
    fn recognizer_gives_the_lines_of_a_recognition_within_its_deadline() {
        let mut recognizer = Recognizer::new(|_, _| Ok(Vec::new()), Duration::from_secs(60));
        let image = warm_up_image().expect("the warm-up image");

        let lines = recognizer.recognize(&image, CGSize::ZERO, Instant::now());

        assert_eq!(lines.map(|lines| lines.len()), Ok(0));
    }

    #[test]
    fn recognizer_starts_no_recognition_while_one_runs_past_its_deadline() {
        let (_release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        let mut recognizer = Recognizer::new(
            move |_, _| {
                let _ = released.lock().expect("no recognition panics").recv(); // The end of the test also ends the wait.
                Ok(Vec::new())
            },
            Duration::from_millis(10),
        );
        let image = warm_up_image().expect("the warm-up image");
        let start = Instant::now();

        let stops = [
            recognizer.recognize(&image, CGSize::ZERO, start).err(),
            recognizer.recognize(&image, CGSize::ZERO, start).err(),
        ];

        assert_eq!(
            stops,
            [Some(RecognitionStop::PastDeadline), Some(RecognitionStop::Busy)]
        );
    }

    #[test]
    fn recognizer_runs_the_next_recognition_after_the_late_one_ended() {
        let (release, released) = mpsc::channel::<()>();
        let released = Mutex::new(released);
        let mut recognizer = Recognizer::new(
            move |_, _| {
                let _ = released.lock().expect("no recognition panics").recv(); // The drop of the sender ends each wait.
                Ok(Vec::new())
            },
            TEST_DEADLINE,
        );
        let image = warm_up_image().expect("the warm-up image");
        let start = Instant::now();
        let late = recognizer.recognize(&image, CGSize::ZERO, start).err();
        drop(release);
        let (answer, answered) = mpsc::channel();
        let barrier = RecognitionJob {
            image: image.clone(),
            size: CGSize::ZERO,
            answer,
        };
        recognizer.jobs.send(barrier).expect("the thread of the OCR runs");
        answered
            .recv()
            .expect("the thread runs the jobs in order")
            .expect("the barrier recognition answers");

        let next = recognizer.recognize(&image, CGSize::ZERO, start);

        assert_eq!(
            (late, next.map(|lines| lines.len())),
            (Some(RecognitionStop::PastDeadline), Ok(0))
        );
    }

    #[test]
    fn recognizer_replaces_a_worker_whose_recognition_hangs_past_the_limit() {
        let (_release, released) = mpsc::channel::<()>();
        let first_wait = Mutex::new(Some(released));
        let mut recognizer = Recognizer::new(
            move |_, _| {
                let wait = first_wait.lock().expect("no recognition panics").take();
                let _ = wait.map(|released| released.recv()); // Only the first recognition waits, until the end of the test.
                Ok(Vec::new())
            },
            TEST_DEADLINE,
        );
        let image = warm_up_image().expect("the warm-up image");
        let start = Instant::now();
        let late = recognizer.recognize(&image, CGSize::ZERO, start).err();

        let next = recognizer.recognize(&image, CGSize::ZERO, start + AN_HOUR);

        assert_eq!(
            (late, next.map(|lines| lines.len())),
            (Some(RecognitionStop::PastDeadline), Ok(0))
        );
    }

    #[test]
    fn recognizer_replaces_its_worker_after_failures_in_a_row() {
        let (threads, ran_on) = mpsc::channel();
        let mut recognizer = Recognizer::new(
            move |_, _| {
                threads
                    .send(thread::current().id())
                    .expect("the test keeps the receiver");
                Err(made_up_vision_error())
            },
            Duration::from_secs(60),
        );
        let image = warm_up_image().expect("the warm-up image");
        let start = Instant::now();
        let stops = [
            recognizer.recognize(&image, CGSize::ZERO, start).err(),
            recognizer.recognize(&image, CGSize::ZERO, start).err(),
            recognizer.recognize(&image, CGSize::ZERO, start).err(),
        ];

        recognizer.recognize(&image, CGSize::ZERO, start).err();

        let first_thread = ran_on.recv().expect("the first recognition ran");
        let on_first_thread = ran_on
            .try_iter()
            .map(|thread| thread == first_thread)
            .collect::<Vec<_>>();
        let failed = Some(RecognitionStop::Failed(made_up_vision_error()));
        assert_eq!(
            (stops, on_first_thread),
            ([failed.clone(), failed.clone(), failed], vec![true, true, false])
        );
    }

    #[test]
    fn vision_error_keeps_the_domain_and_the_code_of_the_error_and_of_the_error_under_it() {
        let underlying = NSError::new(-1, &NSString::from_str("com.example.engine"));
        let underlying_object: &AnyObject = &underlying;
        // SAFETY: the key is a constant of Foundation.
        let user_info = NSDictionary::from_slices(&[unsafe { NSUnderlyingErrorKey }], &[underlying_object]);
        // SAFETY: the user info holds an error under the key of an underlying error.
        let error = unsafe {
            NSError::initWithDomain_code_userInfo(
                NSError::alloc(),
                &NSString::from_str("com.example.vision"),
                9,
                Some(&user_info),
            )
        };
        let plain = NSError::new(9, &NSString::from_str("com.example.vision"));

        let vision_errors = [VisionError::of(&error), VisionError::of(&plain)];

        assert_eq!(
            vision_errors,
            [
                VisionError {
                    underlying: Some(ErrorCode {
                        domain: "com.example.engine".to_owned(),
                        code: -1,
                    }),
                    ..made_up_vision_error()
                },
                made_up_vision_error(),
            ]
        );
    }

    /// An image of 4 × 3 pixels with 1 byte for each pixel and 2 bytes of padding in each row.
    const LAYOUT: PixelLayout = PixelLayout {
        width: 4,
        height: 3,
        bytes_per_row: 6,
        bytes_per_pixel: 1,
    };
    const MASK: PixelRect = PixelRect {
        left: 1,
        top: 1,
        right: 3,
        bottom: 2,
    };
    const PIXELS: [u8; 18] = [1, 2, 3, 4, 0, 0, 5, 6, 7, 8, 0, 0, 9, 10, 11, 12, 0, 0];

    fn hash_with(index: usize, value: u8) -> u64 {
        let mut pixels = PIXELS;
        pixels[index] = value;
        masked_hash(&pixels, &LAYOUT, &MASK)
    }

    #[test]
    fn change_in_the_field_or_the_padding_keeps_the_hash() {
        let hash = masked_hash(&PIXELS, &LAYOUT, &MASK);

        let changed = [hash_with(7, 99), hash_with(8, 99), hash_with(4, 99)];

        assert_eq!(changed, [hash; 3]);
    }

    #[test]
    fn change_in_a_field_that_shows_its_text_only_on_the_screen_changes_the_hash() {
        let mask = PixelRect::of_typing_area(None, CGPoint::new(0.0, 0.0), 1.0);
        let hash = masked_hash(&PIXELS, &LAYOUT, &mask);
        let mut pixels = PIXELS;
        pixels[7] = 99;

        let changed = masked_hash(&pixels, &LAYOUT, &mask);

        assert_ne!(changed, hash);
    }

    #[test]
    fn typing_area_masks_the_pixels_of_the_field_in_the_band() {
        let field = CGRect::new(CGPoint::new(110.0, 61.0), CGSize::new(20.0, 10.0));

        let mask = PixelRect::of_typing_area(Some(field), CGPoint::new(100.0, 60.0), 2.0);

        assert_eq!([mask.left, mask.top, mask.right, mask.bottom], [20, 2, 60, 22]);
    }

    #[test]
    fn change_outside_the_field_changes_the_hash() {
        let hash = masked_hash(&PIXELS, &LAYOUT, &MASK);

        let changed = [
            hash_with(0, 99),
            hash_with(6, 99),
            hash_with(9, 99),
            hash_with(15, 99),
        ];

        assert!(changed.iter().all(|changed| *changed != hash), "{changed:?}");
    }

    #[test]
    fn band_reaches_above_and_below_the_field_within_the_window() {
        let window = frame(100.0, 50.0, 1000.0, 2000.0);

        let bands = [
            band_around(frame(200.0, 1000.0, 400.0, 30.0), window),
            band_around(frame(200.0, 100.0, 400.0, 30.0), window),
        ];

        assert_eq!(
            bands,
            [
                frame(100.0, 400.0, 1000.0, 1230.0),
                frame(100.0, 50.0, 1000.0, 680.0)
            ]
        );
    }

    fn path(roles: &[&str]) -> Vec<Option<String>> {
        roles.iter().map(|role| Some((*role).to_owned())).collect()
    }

    #[test]
    fn content_of_a_field_in_a_web_page_is_the_outermost_web_area_above_it() {
        let paths = [
            path(&["AXTextArea", "AXGroup", "AXWebArea", "AXScrollArea", "AXGroup"]),
            path(&["AXTextArea", "AXWebArea", "AXGroup", "AXWebArea", "AXSplitGroup"]),
        ];

        let positions = paths.each_ref().map(|path| content_position(path));

        assert_eq!(positions, [Some(2), Some(3)]);
    }

    #[test]
    fn content_of_a_field_outside_of_a_web_page_is_the_pane_of_the_nearest_split_group() {
        let paths = [
            path(&["AXTextArea", "AXScrollArea", "AXSplitGroup"]),
            path(&[
                "AXTextArea",
                "AXScrollArea",
                "AXSplitGroup",
                "AXGroup",
                "AXSplitGroup",
            ]),
            path(&["AXTextArea", "AXSplitGroup"]),
        ];

        let positions = paths.each_ref().map(|path| content_position(path));

        assert_eq!(positions, [Some(1), Some(1), Some(0)]);
    }

    #[test]
    fn field_that_is_a_web_area_or_outside_of_a_pane_has_no_content() {
        let paths = [
            path(&["AXWebArea", "AXGroup"]),
            path(&["AXTextArea", "AXScrollArea", "AXGroup"]),
            vec![None, None],
            Vec::new(),
        ];

        let positions = paths.each_ref().map(|path| content_position(path));

        assert_eq!(positions, [None; 4]);
    }

    /// A window of 1500 x 900 pt below its title bar, as the web area of an editor fills it.
    const EDITOR_WINDOW: CGRect = CGRect::new(CGPoint::new(0.0, 33.0), CGSize::new(1500.0, 900.0));

    #[test]
    fn pane_in_a_web_area_that_fills_the_window_is_the_outermost_narrower_element() {
        let web_area = frame(0.0, 61.0, 1500.0, 872.0);
        let field = Some(frame(380.0, 300.0, 700.0, 40.0));
        let beside_sidebar = Some(frame(240.0, 61.0, 1260.0, 872.0));
        let centered_column = Some(frame(300.0, 100.0, 900.0, 800.0));
        let full_scroller = Some(frame(0.0, 61.0, 1500.0, 872.0));
        let split_editor = Some(frame(240.0, 61.0, 630.0, 872.0));
        let cases = [
            (
                vec![
                    field,
                    Some(frame(300.0, 100.0, 900.0, 800.0)),
                    beside_sidebar,
                    full_scroller,
                ],
                beside_sidebar,
            ),
            (vec![field, centered_column, full_scroller], centered_column),
            (vec![field, split_editor, beside_sidebar], beside_sidebar),
            (vec![Some(frame(0.0, 61.0, 1500.0, 40.0)), full_scroller], None),
            (vec![field, None, beside_sidebar, None], beside_sidebar),
        ];

        let panes = cases
            .each_ref()
            .map(|(inner_frames, _)| pane_in_web_area(&inner_frames[1..], web_area, EDITOR_WINDOW));

        assert_eq!(panes, cases.map(|(_, pane)| pane.unwrap_or(web_area)));
    }

    #[test]
    fn short_box_around_the_field_is_not_a_pane() {
        let web_area = frame(0.0, 61.0, 1500.0, 872.0);
        let full_scroller = Some(frame(0.0, 61.0, 1500.0, 872.0));
        let main_part = Some(frame(240.0, 61.0, 1260.0, 840.0));
        let cases = [
            (
                vec![
                    Some(frame(400.0, 800.0, 700.0, 40.0)),
                    Some(frame(370.0, 760.0, 760.0, 120.0)),
                    full_scroller,
                ],
                None,
            ),
            (
                vec![Some(frame(240.0, 600.0, 1260.0, 300.0)), main_part],
                main_part,
            ),
        ];

        let panes = cases
            .each_ref()
            .map(|(inner_frames, _)| pane_in_web_area(inner_frames, web_area, EDITOR_WINDOW));

        assert_eq!(panes, cases.map(|(_, pane)| pane.unwrap_or(web_area)));
    }

    #[test]
    fn field_alone_in_a_web_area_that_fills_the_window_keeps_the_web_area() {
        let web_area = frame(0.0, 33.0, 1500.0, 900.0);
        let inner_frames = [Some(frame(0.0, 33.0, 1500.0, 900.0))];

        let pane = pane_in_web_area(&inner_frames, web_area, EDITOR_WINDOW);

        assert_eq!(pane, web_area);
    }

    #[test]
    fn web_page_below_the_bars_of_a_browser_is_its_own_pane() {
        let web_page = frame(0.0, 150.0, 1500.0, 783.0);
        let inner_frames = [Some(frame(240.0, 150.0, 1260.0, 783.0))];

        let pane = pane_in_web_area(&inner_frames, web_page, EDITOR_WINDOW);

        assert_eq!(pane, web_page);
    }

    #[test]
    fn capture_area_is_the_part_of_the_content_in_the_window() {
        let window = frame(0.0, 33.0, 1512.0, 882.0);

        let areas = [
            capture_area(window, Some(frame(0.0, 154.0, 1512.0, 761.0))),
            capture_area(window, Some(frame(685.0, 210.0, 571.0, 2000.0))),
            capture_area(window, Some(frame(2000.0, 0.0, 100.0, 100.0))),
            capture_area(window, None),
        ];

        assert_eq!(
            areas,
            [
                frame(0.0, 154.0, 1512.0, 761.0),
                frame(685.0, 210.0, 571.0, 705.0),
                window,
                window,
            ]
        );
    }

    #[test]
    fn accurate_warm_up_is_due_only_the_first_time() {
        let mut warm_up = AccurateWarmUp::new(Arc::new(|_| {}));

        let due = [warm_up.is_due(), warm_up.is_due()];

        assert_eq!(due, [true, false]);
    }

    #[test]
    #[ignore = "runs Vision at the Accurate level, which loads its model for seconds"]
    fn warm_up_image_loads_the_accurate_level() {
        assert!(warm_up_accurate());
    }

    #[test]
    #[ignore = "runs Vision at the Accurate level, which loads its model for seconds"]
    fn started_warm_up_tells_its_end() {
        let (sender, receiver) = mpsc::channel();
        let mut warm_up = AccurateWarmUp::new(Arc::new(move |delivery| {
            sender.send(delivery).expect("the test keeps the receiver");
        }));

        warm_up.start();

        assert_eq!(
            receiver.recv_timeout(Duration::from_secs(120)).ok(),
            Some(Delivery::OcrWarmUpEnded)
        );
    }

    #[test]
    fn vision_bounds_become_points_from_the_top_left_corner() {
        let in_band = frame_in_band(frame(0.25, 0.5, 0.5, 0.25), CGSize::new(800.0, 400.0));

        assert_eq!(in_band, frame(200.0, 100.0, 400.0, 100.0));
    }

    #[test]
    fn channel_offsets_follow_the_alpha_and_the_byte_order() {
        let layouts = [
            (
                CGImageAlphaInfo::PremultipliedFirst,
                CGImageByteOrderInfo::Order32Little,
                4,
            ),
            (
                CGImageAlphaInfo::NoneSkipFirst,
                CGImageByteOrderInfo::OrderDefault,
                4,
            ),
            (
                CGImageAlphaInfo::PremultipliedLast,
                CGImageByteOrderInfo::Order32Big,
                4,
            ),
            (CGImageAlphaInfo::Last, CGImageByteOrderInfo::Order32Little, 4),
            (CGImageAlphaInfo::None, CGImageByteOrderInfo::OrderDefault, 3),
        ];

        let offsets = layouts.map(|(alpha, order, bytes)| {
            ChannelOffsets::of(alpha, order, bytes).map(|offsets| [offsets.red, offsets.green, offsets.blue])
        });

        assert_eq!(
            offsets,
            [
                Some([2, 1, 0]),
                Some([1, 2, 3]),
                Some([0, 1, 2]),
                Some([3, 2, 1]),
                None
            ]
        );
    }

    #[test]
    fn each_point_takes_the_color_of_its_top_left_pixel() {
        let layout = PixelLayout {
            width: 4,
            height: 2,
            bytes_per_row: 16,
            bytes_per_pixel: 4,
        };
        let pixels = (0..32).collect::<Vec<u8>>();
        let rgba = ChannelOffsets {
            red: 0,
            green: 1,
            blue: 2,
        };
        let area = ScreenRect {
            left: 10,
            top: 20,
            right: 12,
            bottom: 21,
        };

        let colors = colors_at_points(&pixels, &layout, rgba, area, CGPoint::new(10.0, 20.0), 2.0);

        let color_starting_at = |first: u8| PixelColor {
            red: first,
            green: first + 1,
            blue: first + 2,
        };
        assert_eq!(colors, Some(vec![color_starting_at(0), color_starting_at(8)]));
    }

    #[test]
    fn points_outside_the_pixels_give_no_colors() {
        let layout = PixelLayout {
            width: 2,
            height: 2,
            bytes_per_row: 8,
            bytes_per_pixel: 4,
        };
        let rgba = ChannelOffsets {
            red: 0,
            green: 1,
            blue: 2,
        };
        let area = ScreenRect {
            left: 0,
            top: 0,
            right: 2,
            bottom: 1,
        };

        let colors = colors_at_points(&[0; 16], &layout, rgba, area, CGPoint::ZERO, 2.0);

        assert_eq!(colors, None);
    }

    #[link(name = "ImageIO", kind = "framework")]
    unsafe extern "C-unwind" {
        fn CGImageSourceCreateWithURL(url: &CFURL, options: *const c_void) -> *mut CFType;
        fn CGImageSourceCreateImageAtIndex(
            source: &CFType,
            index: usize,
            options: *const c_void,
        ) -> *mut CGImage;
    }

    /// The image of the PNG file at `path`.
    fn png_image(path: &str) -> CFRetained<CGImage> {
        let url = CFURL::from_file_path(path).expect("the path is a file path");
        // SAFETY: valid arguments, and each call gives a new object that the `CFRetained` owns.
        unsafe {
            let source =
                NonNull::new(CGImageSourceCreateWithURL(&url, ptr::null())).expect("the file is an image");
            let source = CFRetained::from_raw(source);
            let image = NonNull::new(CGImageSourceCreateImageAtIndex(&source, 0, ptr::null()))
                .expect("the file holds an image");
            CFRetained::from_raw(image)
        }
    }

    /// Finds the cursor blocks in the captures that the manifest at `CURSOR_REPLAY` lists, one
    /// capture on each line: its path, its pixels for each point, and the frame of the field in
    /// points of the capture (left, top, right, bottom). Writes one line for each capture to the
    /// file at `CURSOR_REPLAY_OUT`: its path, the time of the search in microseconds, and the frame
    /// of each block.
    #[test]
    #[ignore = "reads local captures of the screen, which never go into the repo"]
    fn captures_give_their_cursor_blocks() {
        let manifest = std::env::var("CURSOR_REPLAY").expect("CURSOR_REPLAY names the manifest");
        let out = std::env::var("CURSOR_REPLAY_OUT").expect("CURSOR_REPLAY_OUT names the result file");
        let mut results = String::new();
        for line in std::fs::read_to_string(manifest)
            .expect("the manifest is readable")
            .lines()
        {
            let parts = line.split_whitespace().collect::<Vec<_>>();
            let numbers = parts[1..]
                .iter()
                .map(|part| part.parse::<f64>().expect("a number"))
                .collect::<Vec<_>>();
            let [scale, left, top, right, bottom] = numbers[..] else {
                panic!("each line has a path and 5 numbers");
            };
            let image = png_image(parts[0]);
            let size = CGSize::new(
                f64::from(u32::try_from(CGImage::width(Some(&image))).expect("a small image")) / scale,
                f64::from(u32::try_from(CGImage::height(Some(&image))).expect("a small image")) / scale,
            );
            let band = CGRect::new(CGPoint::ZERO, size);
            let field = CGRect::new(CGPoint::new(left, top), CGSize::new(right - left, bottom - top));
            let started = Instant::now();
            let blocks = field_pixels(&image, band, scale, field).map(|pixels| pixels.cursor_blocks());
            let search = started.elapsed();
            let shown = blocks.map_or_else(
                || "none".to_owned(),
                |blocks| {
                    blocks
                        .iter()
                        .map(|block| format!("{},{},{},{}", block.left, block.top, block.right, block.bottom))
                        .collect::<Vec<_>>()
                        .join(" ")
                },
            );
            writeln!(results, "{} {} {shown}", parts[0], search.as_micros())
                .expect("a string takes the text");
        }
        std::fs::write(out, results).expect("the result file is writable");
    }
}
