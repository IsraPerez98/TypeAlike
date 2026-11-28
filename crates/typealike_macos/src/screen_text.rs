//! Reads the text near the focused field: the static text of the Accessibility (AX) tree of the
//! focused window, or the text that OCR recognizes in a capture of the window (`ocr`). A large
//! window takes long to read, so the reads run one at a time on a queue with a low priority, and
//! each answer comes back to the main thread as a delivery.

use std::sync::{Arc, mpsc};
use std::time::Instant;

use dispatch2::{DispatchQoS, DispatchQueue, GlobalQueueIdentifier};
use objc2::rc::autoreleasepool;
use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFRetained, CGFloat, CGRect, Type};
use typealike_core::controller::{Delivery, DeliverySink};
use typealike_core::desktop::{
    Confidence, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenSource, ScreenText,
};
use typealike_core::diagnostics::Operation;

use crate::accessibility::{
    self, ROLE_ATTRIBUTE, VALUE_ATTRIBUTE, WINDOW_ATTRIBUTE, WINDOW_ROLE, children, is_same, parent,
};
use crate::focus::focused_field;
use crate::geometry::screen_rect;
use crate::ocr::{self, Ocr};
use crate::operation_clock::OperationClock;

const STATIC_TEXT_ROLE: &str = "AXStaticText";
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
    requests: mpsc::Sender<ScreenRequest>,
}

/// A read that core asked for.
struct ScreenRequest {
    read: ScreenReadId,
    source: ScreenSource,
    process: Option<i32>,
    requested: Instant,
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
        let request = ScreenRequest {
            read,
            source,
            process,
            requested: Instant::now(),
        };
        if self.requests.send(request).is_err() {
            tracing::warn!("the screen text reader stopped");
        }
    }
}

/// Answers the reads until the reader drops. Of the reads that wait together, only the newest
/// gets an answer, because core uses only the newest. The queue block never returns, so each read
/// drains its own autorelease pool.
fn answer_reads(requests: &mpsc::Receiver<ScreenRequest>, deliver: &DeliverySink, clock: &OperationClock) {
    let mut ocr = Ocr::new(Arc::clone(deliver));
    while let Ok(oldest) = requests.recv() {
        let newest = requests.try_iter().last().unwrap_or(oldest);
        let started = Instant::now();
        let (text, cursor) = clock.time(Operation::ScreenRead, || {
            autoreleasepool(|_| {
                #[cfg(feature = "suggestion-log")]
                let _read = tracing::info_span!(
                    target: typealike_core::SUGGESTION_LOG_TARGET,
                    "screen read",
                    read = ?newest.read
                )
                .entered();
                newest
                    .process
                    .map_or((None, None), |process| match newest.source {
                        ScreenSource::Accessibility => (read_screen_text(process), None),
                        ScreenSource::Ocr(ocr_read) => ocr.read(process, ocr_read),
                        ScreenSource::Cursor => (None, ocr::look_at_cursor(process)),
                    })
            })
        });
        tracing::debug!(
            read = ?newest.read,
            source = ?newest.source,
            waited = ?started - newest.requested,
            duration = ?started.elapsed(),
            lines = text.as_ref().map(|text| text.lines.len()),
            cursor_blocks = cursor.as_ref().map(|look| look.blocks.len()),
            "screen read answered"
        );
        let answer = ScreenRead {
            id: newest.read,
            text,
            cursor,
        };
        #[cfg(feature = "suggestion-log")]
        crate::suggestion_log::screen_read(
            &answer,
            newest.source,
            started - newest.requested,
            started.elapsed(),
        );
        deliver(Delivery::Screen(answer));
    }
}

/// Reads the static text of the focused window of the app of `process`, without a password
/// field.
fn read_screen_text(process: i32) -> Option<ScreenText> {
    let field = focused_field(process)?;
    let window = accessibility::copy_element(&field.element, WINDOW_ATTRIBUTE)?;
    let visible = accessibility::frame(&window)?;
    Some(ScreenText {
        lines: nearby_static_texts(&field.element, visible),
        caret: field.caret.map(screen_rect),
        field: screen_rect(field.frame),
    })
}

/// Collects the visible static texts of the window of `focused`, from the elements nearest to it
/// in the tree outward, up to [`MAX_ELEMENTS`] elements.
fn nearby_static_texts(focused: &AXUIElement, visible: CGRect) -> Vec<ScreenLine> {
    let mut walk = Walk::new(visible);
    let mut child = focused.retain();
    while let Some(parent) = parent(&child) {
        for sibling in children(&parent)
            .into_iter()
            .filter(|sibling| !is_same(sibling, &child))
        {
            walk.visit(sibling);
        }
        let is_window = accessibility::copy_string(&parent, ROLE_ATTRIBUTE).as_deref() == Some(WINDOW_ROLE);
        if is_window || walk.elements_left == 0 {
            break;
        }
        child = parent;
    }
    walk.lines
}

/// A walk through the elements of a window.
struct Walk {
    visible: CGRect,
    elements_left: usize,
    lines: Vec<ScreenLine>,
    parents: usize,
    last_run: Option<LastRun>,
}

/// The number of an element whose children a walk looks at. Only the static texts of one parent
/// join into one line.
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
            parents: 0,
            last_run: None,
        }
    }

    /// Collects the visible static texts of `root` and the elements below it.
    fn visit(&mut self, root: CFRetained<AXUIElement>) {
        let mut pending = vec![(root, self.next_parent())];
        while let Some((element, parent)) = pending.pop() {
            let Some(left) = self.elements_left.checked_sub(1) else {
                return;
            };
            self.elements_left = left;
            let frame = accessibility::frame(&element);
            if frame.is_some_and(|frame| !is_visible(frame, self.visible)) {
                continue;
            }
            if accessibility::copy_string(&element, ROLE_ATTRIBUTE).as_deref() == Some(STATIC_TEXT_ROLE) {
                if let Some(frame) = frame.filter(is_high_enough_to_show)
                    && let Some(text) = accessibility::copy_string(&element, VALUE_ATTRIBUTE)
                {
                    self.add_run(parent, text, frame);
                }
                continue;
            }
            let parent = self.next_parent();
            pending.extend(children(&element).into_iter().rev().map(|child| (child, parent)));
        }
    }

    /// Gives the number of the next element whose children the walk looks at.
    fn next_parent(&mut self) -> Parent {
        self.parents += 1;
        Parent(self.parents)
    }

    /// Adds the static text `text` at `frame`, a child of `parent`. It joins the last line when it
    /// [`continues`] the static text at the end of that line, of the same parent.
    fn add_run(&mut self, parent: Parent, text: String, frame: CGRect) {
        let is_continued = self
            .last_run
            .is_some_and(|last| last.parent == parent && continues(&last.frame, &frame));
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
        let paragraph = walk.next_parent();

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

    #[test]
    fn run_of_another_element_starts_its_own_line() {
        let mut walk = Walk::new(frame(0.0, 0.0, 1000.0, 800.0));
        let paragraph = walk.next_parent();
        let link = walk.next_parent();

        walk.add_run(paragraph, "Read ".into(), frame(376.0, 200.0, 40.0, 18.0));
        walk.add_run(link, "the notes".into(), frame(416.0, 200.0, 70.0, 18.0));

        assert_eq!(walk.lines.len(), 2);
    }
}
