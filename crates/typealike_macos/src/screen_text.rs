//! Reads the text near the focused field: the static text of the Accessibility (AX) tree of the
//! focused window, or the text that OCR recognizes in a capture of the window (`ocr`). It also
//! reads the front window of an app without the focus. A large window takes long to read, so the
//! reads run one at a time on a queue with a low priority, and each answer comes back to the main
//! thread as a delivery.

use std::iter;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2::rc::autoreleasepool;
use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFRetained, CGFloat, CGRect, Type};
use typealike_core::controller::{Delivery, DeliverySink};
use typealike_core::desktop::{
    AppWindow, Confidence, CursorLook, ReadArea, ScreenLine, ScreenRead, ScreenReadId, ScreenRect,
    ScreenSource, ScreenText, TreeRead,
};
use typealike_core::diagnostics::Operation;

use crate::accessibility::{
    self, ROLE_ATTRIBUTE, SECURE_TEXT_FIELD_SUBROLE, SUBROLE_ATTRIBUTE, VALUE_ATTRIBUTE, WINDOW_ROLE,
    children, is_same, parent,
};
use crate::focus::{self, FrontWindow, focused_field};
use crate::geometry::screen_rect;
use crate::ocr::{self, Ocr};
use crate::operation_clock::OperationClock;

const STATIC_TEXT_ROLE: &str = "AXStaticText";
const IMAGE_ROLE: &str = "AXImage";
const TEXT_FIELD_ROLE: &str = "AXTextField";
/// The source of the read of the tree of the window of an app without the focus.
const WINDOW_TREE_READ: ScreenSource = ScreenSource::Accessibility(TreeRead {
    area: ReadArea::Window,
});
/// The most elements that one read looks at, so that the read of a large window ends soon.
const MAX_ELEMENTS: usize = 2000;
/// The least height of a static text that shows, in points. Chrome gives a static text that
/// scrolled out of the view a frame 1 pt high at the top edge of the view.
const MIN_TEXT_HEIGHT: CGFloat = 2.0;
/// The most space between two static texts of one row that continue each other, in points.
/// Chromium gives each run of a paragraph as its own static text, and the runs of one row touch.
const MAX_RUN_GAP: CGFloat = 2.0;

/// Reads the screen text off the main thread, and gives each answer to the controller. Drop stops
/// the reads after the current one and does not wait for it.
#[derive(Debug)]
pub(crate) struct ScreenTextReader {
    requests: mpsc::Sender<ReaderRequest>,
}

/// What the reader does next.
enum ReaderRequest {
    Read(ScreenRequest),
    /// Starts the helper process of the OCR, which warms up Vision.
    WarmUpOcr,
}

/// A read that core asked for.
struct ScreenRequest {
    read: ScreenReadId,
    target: ReadTarget,
    requested: Instant,
}

/// What a read reads.
enum ReadTarget {
    /// The focused field of the app of `process` from `source`.
    FocusedField {
        source: ScreenSource,
        process: Option<i32>,
    },
    /// The front window of the app of `process`, which does not have the focus.
    AppWindow { window: AppWindow, process: i32 },
}

impl ScreenTextReader {
    /// Starts the reads on a queue with a low priority. Each answer goes to `deliver`, and `clock`
    /// times each read.
    pub(crate) fn new(deliver: DeliverySink, clock: OperationClock) -> Self {
        let (requests, received) = mpsc::channel();
        let queue =
            DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::Utility));
        queue.exec_async(move || answer_reads(&received, &deliver, &clock));
        Self { requests }
    }

    /// Reads the text near the focused field of the app of `process` from `source`, as it is now.
    /// The answer has the id `read`, and has no text when no app has the focus.
    pub(crate) fn read(&self, read: ScreenReadId, source: ScreenSource, process: Option<i32>) {
        tracing::debug!(?read, ?source, "screen read requested");
        self.send(read, ReadTarget::FocusedField { source, process });
    }

    /// Reads the text of `window`, the front window of the app of `process`, which does not have
    /// the focus. The answer has the id `read`.
    pub(crate) fn read_app_window(&self, read: ScreenReadId, window: AppWindow, process: i32) {
        tracing::debug!(?read, ocr = ?window.ocr, "app window read requested");
        self.send(read, ReadTarget::AppWindow { window, process });
    }

    /// Starts the helper process of the OCR, which warms up Vision, and gives the end of that
    /// warm-up to the controller ([`Delivery::OcrWarmUpEnded`]).
    pub(crate) fn warm_up_ocr(&self) {
        self.send_request(ReaderRequest::WarmUpOcr);
    }

    fn send(&self, read: ScreenReadId, target: ReadTarget) {
        self.send_request(ReaderRequest::Read(ScreenRequest {
            read,
            target,
            requested: Instant::now(),
        }));
    }

    fn send_request(&self, request: ReaderRequest) {
        if self.requests.send(request).is_err() {
            tracing::warn!("the screen text reader stopped");
        }
    }
}

/// Answers the reads until the reader drops. Of the reads that wait together, only the newest
/// read of the focused field and the newest read of a window of another app get an answer
/// ([`newest_of_each_target`]). A warm-up of the OCR runs before them. The queue block never
/// returns, so each read drains its own autorelease pool.
fn answer_reads(requests: &mpsc::Receiver<ReaderRequest>, deliver: &DeliverySink, clock: &OperationClock) {
    let mut ocr = Ocr::new(Arc::clone(deliver));
    while let Ok(oldest) = requests.recv() {
        let mut reads = Vec::new();
        for request in iter::once(oldest).chain(requests.try_iter()) {
            match request {
                ReaderRequest::Read(read) => reads.push(read),
                ReaderRequest::WarmUpOcr => autoreleasepool(|_| ocr.warm_up()),
            }
        }
        for request in newest_of_each_target(reads.into_iter()) {
            let started = Instant::now();
            let waited = started - request.requested;
            let answer = clock.time(Operation::ScreenRead, || {
                autoreleasepool(|_| match request.target {
                    ReadTarget::FocusedField { source, process } => {
                        let target = FieldTarget { source, process };
                        answer_field_read(request.read, target, waited, &mut ocr, deliver)
                    }
                    ReadTarget::AppWindow { window, process } => {
                        answer_app_window_read(request.read, &window, process, waited, &mut ocr)
                    }
                })
            });
            deliver(Delivery::Screen(answer));
        }
    }
}

/// The newest of `requests` that reads the focused field, then the newest that reads a window of
/// another app. Core uses only the newest read of each.
fn newest_of_each_target(
    requests: impl Iterator<Item = ScreenRequest>,
) -> impl Iterator<Item = ScreenRequest> {
    let (window_reads, field_reads): (Vec<_>, Vec<_>) =
        requests.partition(|request| matches!(request.target, ReadTarget::AppWindow { .. }));
    field_reads
        .into_iter()
        .last()
        .into_iter()
        .chain(window_reads.into_iter().last())
}

/// What a read of the focused field reads: the field of the app of `process`, from `source`.
#[derive(Clone, Copy)]
struct FieldTarget {
    source: ScreenSource,
    process: Option<i32>,
}

/// Answers the read `read` of `target`, which waited `waited` in the queue. An OCR read gives the
/// look at the block cursor of its capture to `deliver` before Vision recognizes the text
/// ([`Delivery::CursorLook`]).
fn answer_field_read(
    read: ScreenReadId,
    target: FieldTarget,
    waited: Duration,
    ocr: &mut Ocr,
    deliver: &DeliverySink,
) -> ScreenRead {
    let FieldTarget { source, process } = target;
    let started = Instant::now();
    #[cfg(feature = "suggestion-log")]
    let _read =
        tracing::info_span!(target: typealike_core::SUGGESTION_LOG_TARGET, "screen read", read = ?read)
            .entered();
    let deliver_cursor = |look: &CursorLook| {
        tracing::debug!(?read, duration = ?started.elapsed(), "cursor look answered before the text");
        deliver(Delivery::CursorLook {
            read,
            look: look.clone(),
        });
    };
    let (text, cursor) = process.map_or((None, None), |process| match source {
        ScreenSource::Accessibility(tree) => (read_screen_text(process, tree.area), None),
        ScreenSource::Ocr(ocr_read) => ocr.read(process, ocr_read, deliver_cursor),
        ScreenSource::Cursor => (None, ocr::look_at_cursor(process)),
    });
    tracing::debug!(
        ?read,
        ?source,
        ?waited,
        duration = ?started.elapsed(),
        lines = text.as_ref().map(|text| text.lines.len()),
        cursor_blocks = cursor.as_ref().map(|look| look.blocks.len()),
        "screen read answered"
    );
    let answer = ScreenRead {
        id: read,
        text,
        cursor,
    };
    #[cfg(feature = "suggestion-log")]
    crate::suggestion_log::screen_read(&answer, source, waited, started.elapsed());
    answer
}

/// Answers the read `read` of `window`, the front window of the app of `process`, which waited
/// `waited` in the queue. The logs get only the counts of its lines and words, never its text.
fn answer_app_window_read(
    read: ScreenReadId,
    window: &AppWindow,
    process: i32,
    waited: Duration,
    ocr: &mut Ocr,
) -> ScreenRead {
    let started = Instant::now();
    #[cfg(feature = "suggestion-log")]
    let _read =
        tracing::info_span!(target: typealike_core::SUGGESTION_LOG_TARGET, "app window read", read = ?read)
            .entered();
    let (text, source) = read_app_window(process, window, ocr);
    let lines = text.as_ref().map(|text| text.lines.len());
    let words = text.as_ref().map(word_count);
    tracing::debug!(
        ?read,
        ?source,
        ?waited,
        duration = ?started.elapsed(),
        lines,
        words,
        "app window read answered"
    );
    #[cfg(feature = "suggestion-log")]
    tracing::info!(
        target: typealike_core::SUGGESTION_LOG_TARGET,
        ?read,
        ?source,
        waited_ms = waited.as_secs_f64() * 1000.0,
        duration_ms = started.elapsed().as_secs_f64() * 1000.0,
        lines,
        words,
        "read the window of the previous app"
    );
    ScreenRead {
        id: read,
        text,
        cursor: None,
    }
}

/// The number of words in the lines of `text`.
fn word_count(text: &ScreenText) -> usize {
    text.lines
        .iter()
        .map(|line| line.text.split_whitespace().count())
        .sum()
}

/// Reads the text of `target`, the front window of the app of `process`, and tells its source: the
/// static texts of the tree of the window, then the OCR of the window when they hold too few words
/// ([`AppWindow::ocr_after`]). When the OCR gives no text, the text of the tree stays. No text and
/// no OCR for a window with a password field, and no text for a minimized window
/// ([`focus::front_window`]) or a private window ([`AppWindow::may_read`]).
fn read_app_window(process: i32, target: &AppWindow, ocr: &mut Ocr) -> (Option<ScreenText>, ScreenSource) {
    let Some(window) = focus::front_window(process).filter(|window| target.may_read(window.title.as_deref()))
    else {
        return (None, WINDOW_TREE_READ);
    };
    let Some(tree) = window_tree_text(&window) else {
        return (None, WINDOW_TREE_READ);
    };
    let Some(ocr_read) = target.ocr_after(Some(&tree)) else {
        return (Some(tree), WINDOW_TREE_READ);
    };
    let text = ocr.read_window(process, &window, ocr_read).or(Some(tree));
    (text, ScreenSource::Ocr(ocr_read))
}

/// Reads the visible static texts of `window`, from its focused element outward when it has one.
/// The walk reads the focused element and its children first, because that element can be a part
/// of the window that holds fields, as a web page. `None` when the walk finds a password field, as
/// in a sign-in window.
fn window_tree_text(window: &FrontWindow) -> Option<ScreenText> {
    let mut walk = Walk::new(window.frame);
    let walk = if let Some(focused) = window.focused.as_deref() {
        walk.visit(focused.retain());
        nearby_static_texts(walk, focused, &window.window)
    } else {
        walk.visit(window.window.retain());
        walk
    };
    (!walk.has_password_field).then(|| ScreenText {
        lines: walk.lines,
        caret: None,
        field: screen_rect(window.field),
    })
}

/// Reads the static text of `area` in the focused window of the app of `process`, without a
/// password field.
fn read_screen_text(process: i32, area: ReadArea) -> Option<ScreenText> {
    let field = focused_field(process)?;
    let window = field.window.as_deref()?;
    let window_frame = accessibility::frame(window)?;
    let visible = ocr::capture_area(window_frame, ocr::area_frame(&field, area, Some(window_frame)));
    Some(ScreenText {
        lines: nearby_static_texts(Walk::new(visible), &field.element, window).lines,
        caret: field.caret.map(screen_rect),
        field: screen_rect(field.frame),
    })
}

/// Continues `walk` to the visible static texts of `window`, the window of `focused`, from the
/// elements nearest to `focused` in the tree outward, up to [`MAX_ELEMENTS`] elements. It skips
/// `focused` and its children. When the parents of `focused` end before the walk gets to the
/// window, the walk then reads the rest of the window.
fn nearby_static_texts(mut walk: Walk, focused: &AXUIElement, window: &AXUIElement) -> Walk {
    let mut child = focused.retain();
    let mut has_read_window = false;
    while let Some(parent) = parent(&child) {
        for sibling in children(&parent)
            .into_iter()
            .filter(|sibling| !is_same(sibling, &child))
        {
            has_read_window |= is_same(&sibling, window);
            walk.visit(sibling);
        }
        has_read_window |=
            accessibility::copy_string(&parent, ROLE_ATTRIBUTE).as_deref() == Some(WINDOW_ROLE);
        if has_read_window || walk.elements_left == 0 {
            return walk;
        }
        child = parent;
    }
    walk.skipped = Some(child);
    walk.visit(window.retain());
    walk
}

/// Whether an element with the role `role` hides its text, as a password field does. Only for a
/// text field, the check reads the subrole (`subrole`).
fn is_password_field(role: Option<&str>, subrole: impl FnOnce() -> Option<String>) -> bool {
    role == Some(TEXT_FIELD_ROLE) && subrole().as_deref() == Some(SECURE_TEXT_FIELD_SUBROLE)
}

/// A walk through the elements of a window.
struct Walk {
    visible: CGRect,
    elements_left: usize,
    lines: Vec<ScreenLine>,
    /// The parent that holds each parent of the walk, by the number of the parent.
    enclosing: Vec<Option<Parent>>,
    last_run: Option<LastRun>,
    /// The element whose part of the tree the walk read before, and skips.
    skipped: Option<CFRetained<AXUIElement>>,
    /// Whether the walk found a password field, whose text it skips.
    has_password_field: bool,
}

/// The number of an element whose children a walk looks at. The static texts of one paragraph
/// join into one line: the texts of one parent and of the parents that it holds, such as a link
/// or a mention inside the paragraph.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Parent(usize);

/// The static text at the end of the last line of a walk.
#[derive(Clone, Copy)]
struct LastRun {
    parent: Parent,
    frame: CGRect,
}

impl Walk {
    fn new(visible: CGRect) -> Self {
        Self {
            visible,
            elements_left: MAX_ELEMENTS,
            lines: Vec::new(),
            enclosing: Vec::new(),
            last_run: None,
            skipped: None,
            has_password_field: false,
        }
    }

    /// Collects the visible static texts of `root` and the elements below it.
    fn visit(&mut self, root: CFRetained<AXUIElement>) {
        let mut pending = vec![(root, self.next_parent(None))];
        while let Some((element, parent)) = pending.pop() {
            let Some(left) = self.elements_left.checked_sub(1) else {
                return;
            };
            self.elements_left = left;
            if self
                .skipped
                .as_deref()
                .is_some_and(|skipped| is_same(skipped, &element))
            {
                continue;
            }
            let frame = accessibility::frame(&element);
            if frame.is_some_and(|frame| !is_visible(frame, self.visible)) {
                continue;
            }
            let role = accessibility::copy_string(&element, ROLE_ATTRIBUTE);
            if is_password_field(role.as_deref(), || {
                accessibility::copy_string(&element, SUBROLE_ATTRIBUTE)
            }) {
                self.has_password_field = true;
                continue;
            }
            if role.as_deref() == Some(STATIC_TEXT_ROLE) {
                if let Some(frame) = frame.filter(is_high_enough_to_show)
                    && let Some(text) = accessibility::copy_string(&element, VALUE_ATTRIBUTE)
                {
                    self.add_run(parent, text, frame);
                }
                continue;
            }
            if role.as_deref() == Some(IMAGE_ROLE)
                && let Some(frame) = frame.filter(is_high_enough_to_show)
            {
                self.add_image(parent, frame);
            }
            let parent = self.next_parent(Some(parent));
            pending.extend(children(&element).into_iter().rev().map(|child| (child, parent)));
        }
    }

    /// Gives the number of the next element whose children the walk looks at, inside the
    /// `enclosing` parent if any.
    fn next_parent(&mut self, enclosing: Option<Parent>) -> Parent {
        self.enclosing.push(enclosing);
        Parent(self.enclosing.len() - 1)
    }

    /// Whether `outer` is `inner` or holds it.
    fn holds(&self, outer: Parent, inner: Parent) -> bool {
        std::iter::successors(Some(inner), |parent| {
            self.enclosing.get(parent.0).copied().flatten()
        })
        .any(|parent| parent == outer)
    }

    /// Whether an element at `frame`, a child of `parent`, continues the static text at the end of
    /// the last line ([`continues`]) in the same paragraph: one of the two parents holds the other.
    /// An element with the frame of that static text is its copy, as an Electron app gives each
    /// text twice.
    fn continues_last_run(&self, parent: Parent, frame: &CGRect) -> bool {
        self.last_run.is_some_and(|last| {
            let is_same_paragraph = self.holds(last.parent, parent) || self.holds(parent, last.parent);
            is_same_paragraph && last.frame != *frame && continues(&last.frame, frame)
        })
    }

    /// Adds the image at `frame`, a child of `parent`, to the last line when it continues that
    /// line, as an emoji inside a chat message. The image adds no text, and the text after it can
    /// continue the line.
    fn add_image(&mut self, parent: Parent, frame: CGRect) {
        if !self.continues_last_run(parent, &frame) {
            return;
        }
        self.last_run = Some(LastRun { parent, frame });
        if let Some(line) = self.lines.last_mut() {
            line.frame = union(line.frame, screen_rect(frame));
        }
    }

    /// Adds the static text `text` at `frame`, a child of `parent`. It joins the last line when it
    /// continues that line ([`Walk::continues_last_run`]).
    fn add_run(&mut self, parent: Parent, text: String, frame: CGRect) {
        let is_continued = self.continues_last_run(parent, &frame);
        self.last_run = Some(LastRun { parent, frame });
        let frame = screen_rect(frame);
        if let Some(line) = self.lines.last_mut().filter(|_| is_continued) {
            line.text.push_str(&text);
            line.frame = union(line.frame, frame);
            return;
        }
        self.lines.push(ScreenLine {
            text,
            confidence: Confidence::CERTAIN,
            frame,
        });
    }
}

/// Whether the static text at `next` continues the one at `previous`: it overlaps the row of
/// `previous` and starts at most [`MAX_RUN_GAP`] right of its end. A run that wraps to the next
/// rows has the left edge of its block, so it starts left of that end.
fn continues(previous: &CGRect, next: &CGRect) -> bool {
    let overlaps_row = next.min().y < previous.max().y && previous.min().y < next.max().y;
    overlaps_row && next.min().x <= previous.max().x + MAX_RUN_GAP
}

/// The smallest rectangle that holds `first` and `second`.
fn union(first: ScreenRect, second: ScreenRect) -> ScreenRect {
    ScreenRect {
        left: first.left.min(second.left),
        top: first.top.min(second.top),
        right: first.right.max(second.right),
        bottom: first.bottom.max(second.bottom),
    }
}

/// Whether a static text at `frame` is high enough to show, at least [`MIN_TEXT_HEIGHT`].
fn is_high_enough_to_show(frame: &CGRect) -> bool {
    frame.size.height >= MIN_TEXT_HEIGHT
}

/// Whether an element at `frame` shows in `visible`. An element without area can hold visible
/// elements, so it counts as visible.
fn is_visible(frame: CGRect, visible: CGRect) -> bool {
    let has_area = frame.size.width > 0.0 && frame.size.height > 0.0;
    let overlaps = frame.origin.x < visible.origin.x + visible.size.width
        && visible.origin.x < frame.origin.x + frame.size.width
        && frame.origin.y < visible.origin.y + visible.size.height
        && visible.origin.y < frame.origin.y + frame.size.height;
    !has_area || overlaps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::frame;

    #[test]
    fn only_a_text_field_with_the_secure_subrole_is_a_password_field() {
        let elements = [
            (Some(TEXT_FIELD_ROLE), Some(SECURE_TEXT_FIELD_SUBROLE)),
            (Some(TEXT_FIELD_ROLE), Some("AXSearchField")),
            (Some(TEXT_FIELD_ROLE), None),
            (Some(STATIC_TEXT_ROLE), Some(SECURE_TEXT_FIELD_SUBROLE)),
            (None, Some(SECURE_TEXT_FIELD_SUBROLE)),
        ];

        let answers = elements.map(|(role, subrole)| is_password_field(role, || subrole.map(str::to_owned)));

        assert_eq!(answers, [true, false, false, false, false]);
    }

    /// A read of the focused field of the app of `process`.
    fn field_read(process: i32) -> ScreenRequest {
        ScreenRequest {
            read: ScreenReadId::default(),
            target: ReadTarget::FocusedField {
                source: WINDOW_TREE_READ,
                process: Some(process),
            },
            requested: Instant::now(),
        }
    }

    /// A read of the front window of the app of `process`.
    fn window_read(process: i32) -> ScreenRequest {
        ScreenRequest {
            read: ScreenReadId::default(),
            target: ReadTarget::AppWindow {
                window: AppWindow {
                    app_id: "com.apple.TextEdit".to_owned(),
                    ocr: None,
                },
                process,
            },
            requested: Instant::now(),
        }
    }

    /// The process of each read of `requests`, and whether it reads a window of another app.
    fn targets_of(requests: impl Iterator<Item = ScreenRequest>) -> Vec<(Option<i32>, bool)> {
        requests
            .map(|request| match request.target {
                ReadTarget::FocusedField { process, .. } => (process, false),
                ReadTarget::AppWindow { process, .. } => (Some(process), true),
            })
            .collect()
    }

    #[test]
    fn waiting_reads_answer_the_newest_field_read_then_the_newest_window_read() {
        let waiting = [field_read(1), window_read(2), field_read(3), window_read(4)];

        let answered = targets_of(newest_of_each_target(waiting.into_iter()));

        assert_eq!(answered, [(Some(3), false), (Some(4), true)]);
    }

    #[test]
    fn window_read_waiting_alone_gets_its_answer() {
        let answered = targets_of(newest_of_each_target([window_read(5)].into_iter()));

        assert_eq!(answered, [(Some(5), true)]);
    }

    #[test]
    fn element_that_overlaps_the_window_is_visible() {
        let window = frame(100.0, 100.0, 800.0, 600.0);
        let elements = [
            frame(120.0, 150.0, 300.0, 20.0),
            frame(80.0, 680.0, 100.0, 40.0),
            frame(100.0, -500.0, 300.0, 400.0),
            frame(100.0, 2000.0, 0.0, 0.0),
        ];

        let visible = elements.map(|element| is_visible(element, window));

        assert_eq!(visible, [true, true, false, true]);
    }

    #[test]
    fn static_text_less_than_two_points_high_does_not_show() {
        let frames = [
            frame(376.0, 154.0, 456.0, 1.0),
            frame(376.0, 154.0, 456.0, 0.0),
            frame(376.0, 154.0, 456.0, 2.0),
            frame(376.0, 180.0, 456.0, 17.0),
        ];

        let shown = frames.each_ref().map(is_high_enough_to_show);

        assert_eq!(shown, [false, false, true, true]);
    }

    #[test]
    fn run_continues_a_run_of_its_row_that_it_touches() {
        let previous = frame(376.0, 200.0, 80.0, 18.0);
        let runs = [
            frame(455.0, 200.0, 245.0, 18.0),
            frame(458.0, 200.0, 100.0, 18.0),
            frame(376.0, 200.0, 456.0, 54.0),
            frame(459.0, 200.0, 100.0, 18.0),
            frame(376.0, 218.0, 300.0, 18.0),
            frame(380.0, 182.0, 100.0, 18.0),
        ];

        let continued = runs.each_ref().map(|run| continues(&previous, run));

        assert_eq!(continued, [true, true, true, false, false, false]);
    }

    #[test]
    fn runs_of_one_element_that_continue_each_other_join_into_one_line() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let paragraph = walk.next_parent(None);

        walk.add_run(paragraph, "Important:".into(), frame(376.0, 200.0, 80.0, 18.0));
        walk.add_run(paragraph, " moved to ".into(), frame(455.0, 200.0, 245.0, 18.0));
        walk.add_run(paragraph, "Harbor Hall".into(), frame(699.0, 200.0, 91.0, 18.0));
        walk.add_run(
            paragraph,
            " (Pier 7). The date".into(),
            frame(376.0, 200.0, 456.0, 54.0),
        );

        assert_eq!(
            walk.lines,
            [ScreenLine {
                text: "Important: moved to Harbor Hall (Pier 7). The date".into(),
                frame: ScreenRect {
                    left: 376,
                    top: 200,
                    right: 832,
                    bottom: 254,
                },
                confidence: Confidence::CERTAIN,
            }]
        );
    }

    fn texts_of(walk: &Walk) -> Vec<&str> {
        walk.lines.iter().map(|line| line.text.as_str()).collect()
    }

    #[test]
    fn runs_of_inline_children_that_continue_the_line_join_it() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let paragraph = walk.next_parent(None);
        let mention = walk.next_parent(Some(paragraph));
        let bold = walk.next_parent(Some(paragraph));
        let link = walk.next_parent(Some(bold));

        walk.add_run(paragraph, "Morning ".into(), frame(376.0, 200.0, 60.0, 18.0));
        walk.add_run(mention, "@Sara Novak".into(), frame(436.0, 200.0, 85.0, 18.0));
        walk.add_run(paragraph, ", read ".into(), frame(521.0, 200.0, 40.0, 18.0));
        walk.add_run(link, "the notes".into(), frame(562.0, 200.0, 70.0, 18.0));
        walk.add_run(paragraph, " today".into(), frame(632.0, 200.0, 45.0, 18.0));

        assert_eq!(texts_of(&walk), ["Morning @Sara Novak, read the notes today"]);
    }

    #[test]
    fn run_of_an_inline_child_that_wraps_joins_the_line_with_the_run_after_it() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let paragraph = walk.next_parent(None);
        let link = walk.next_parent(Some(paragraph));

        walk.add_run(
            paragraph,
            "See the notes at ".into(),
            frame(600.0, 200.0, 120.0, 18.0),
        );
        walk.add_run(link, "the planning page".into(), frame(376.0, 200.0, 456.0, 36.0));
        walk.add_run(paragraph, " and ping me".into(), frame(450.0, 218.0, 90.0, 18.0));

        assert_eq!(
            texts_of(&walk),
            ["See the notes at the planning page and ping me"]
        );
    }

    #[test]
    fn runs_of_one_row_apart_from_each_other_stay_apart() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let message = walk.next_parent(None);
        let time = walk.next_parent(Some(message));
        let row = walk.next_parent(None);
        let right_cell = walk.next_parent(Some(row));
        let left_cell = walk.next_parent(Some(row));

        walk.add_run(message, "Owen Marsh".into(), frame(376.0, 100.0, 80.0, 18.0));
        walk.add_run(time, "9:02".into(), frame(464.0, 100.0, 30.0, 18.0));
        walk.add_run(
            right_cell,
            "Capacity: 240 seats".into(),
            frame(600.0, 200.0, 140.0, 18.0),
        );
        walk.add_run(
            left_cell,
            "Venue: Harbor Hall".into(),
            frame(376.0, 200.0, 140.0, 18.0),
        );

        assert_eq!(
            texts_of(&walk),
            ["Owen Marsh", "9:02", "Capacity: 240 seats", "Venue: Harbor Hall"]
        );
    }

    #[test]
    fn run_of_an_element_outside_the_paragraph_starts_its_own_line() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let list = walk.next_parent(None);
        let paragraph = walk.next_parent(Some(list));
        let button = walk.next_parent(Some(list));

        walk.add_run(paragraph, "Read ".into(), frame(376.0, 200.0, 40.0, 18.0));
        walk.add_run(button, "the notes".into(), frame(416.0, 200.0, 70.0, 18.0));

        assert_eq!(texts_of(&walk), ["Read ", "the notes"]);
    }

    #[test]
    fn runs_of_an_inline_child_on_another_row_or_with_the_same_frame_stay_apart() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let message = walk.next_parent(None);
        let body = walk.next_parent(Some(message));
        let copy = walk.next_parent(Some(body));

        walk.add_run(message, "Laura Mendez".into(), frame(376.0, 100.0, 90.0, 18.0));
        walk.add_run(body, "See you there".into(), frame(376.0, 120.0, 100.0, 18.0));
        walk.add_run(copy, "See you there".into(), frame(376.0, 120.0, 100.0, 18.0));

        assert_eq!(
            texts_of(&walk),
            ["Laura Mendez", "See you there", "See you there"]
        );
    }

    #[test]
    fn image_that_continues_the_line_joins_it_with_the_text_after_it() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let paragraph = walk.next_parent(None);
        let avatar = walk.next_parent(None);

        walk.add_run(paragraph, "Great work ".into(), frame(238.0, 414.0, 170.0, 17.0));
        walk.add_image(paragraph, frame(408.0, 414.0, 17.0, 17.0));
        walk.add_run(paragraph, " the colors".into(), frame(425.0, 414.0, 80.0, 17.0));
        walk.add_image(avatar, frame(506.0, 414.0, 17.0, 17.0));
        walk.add_run(avatar, "Owen Marsh".into(), frame(523.0, 414.0, 80.0, 17.0));

        assert_eq!(texts_of(&walk), ["Great work  the colors", "Owen Marsh"]);
    }
}
