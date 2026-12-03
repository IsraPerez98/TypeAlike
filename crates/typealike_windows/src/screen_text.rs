//! Reads the text near the focused field on a thread of its own, with a priority below the normal
//! one, so that the model and the apps of the user get the CPU first: the text elements of the UI
//! Automation (UIA) tree of the foreground window, or the text that OCR recognizes in a capture of
//! the window (`ocr`). UIA can take long to read a large window, so the caret reader never does it.

use std::iter;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use typealike_core::desktop::{
    AppWindow, ReadArea, ScreenRead, ScreenReadId, ScreenSource, ScreenText, Surroundings, TreeRead,
};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::core::Result;

use crate::focus::{front_window_of_app, window_title};
use crate::mailbox::Mailbox;
use crate::ocr::Ocr;
use crate::uia::{Uia, UiaConnection};
use crate::window_capture::window_bounds;

const THREAD_NAME: &str = "screen text reader";
const CONNECTION_TIMEOUT: Duration = Duration::from_millis(500);
/// A read of a large browser window can take more than one second.
const TRANSACTION_TIMEOUT: Duration = Duration::from_secs(3);
/// The source of the read of the tree of the window of an app without the focus.
const WINDOW_TREE_READ: ScreenSource = ScreenSource::Accessibility(TreeRead {
    area: ReadArea::Window,
});

/// The thread that reads the screen text. Drop stops the thread after its current read and does
/// not wait for it, because a read can wait long for a busy app.
#[derive(Debug)]
pub(crate) struct ScreenTextReader {
    requests: mpsc::Sender<ScreenRequest>,
}

/// What a read of the screen does with the pixels of the focused field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldPixels {
    /// The field gives its text through UIA. The OCR leaves out its pixels, so that the typed text
    /// and the caret in the field do not change the OCR.
    LeftOut,
    /// The field shows its text only on the screen, as the window of Herdr. The OCR reads its
    /// pixels, because they hold its text. When the field gives no caret, the read also looks for
    /// the block cursor in them.
    Read,
}

impl FieldPixels {
    /// What a read does with the pixels of the focused field of `surroundings`.
    pub(crate) fn of(surroundings: &Surroundings) -> Self {
        if surroundings.shows_text_only_on_screen {
            Self::Read
        } else {
            Self::LeftOut
        }
    }
}

/// A read that core asked for.
#[derive(Debug)]
struct ScreenRequest {
    read: ScreenReadId,
    target: ReadTarget,
    requested: Instant,
}

/// What a read reads.
#[derive(Debug)]
enum ReadTarget {
    /// The focused field from `source`, with or without its pixels as `field_pixels` tells.
    FocusedField {
        source: ScreenSource,
        field_pixels: FieldPixels,
    },
    /// The front window of an app that does not have the focus.
    AppWindow(AppWindow),
}

/// The answer to a read, and when the reader sent it.
#[derive(Debug)]
pub(crate) struct ScreenAnswer {
    pub(crate) read: ScreenRead,
    pub(crate) sent: Instant,
}

impl ScreenTextReader {
    /// Starts the thread, which sends the answer to each read to `answers`.
    pub(crate) fn start(answers: Mailbox<ScreenAnswer>) -> Result<Self> {
        let (requests, received) = mpsc::channel();
        thread::Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || answer_reads(&received, &answers))?;
        Ok(Self { requests })
    }

    /// Asks for the text near the focused field from `source`, as it is now. The read does with
    /// the pixels of the field what `field_pixels` tells. The answer has the id `read`.
    pub(crate) fn read(&self, read: ScreenReadId, source: ScreenSource, field_pixels: FieldPixels) {
        tracing::debug!(?read, ?source, ?field_pixels, "screen read requested");
        self.send(read, ReadTarget::FocusedField { source, field_pixels });
    }

    /// Asks for the text of `window`, the front window of an app that does not have the focus.
    /// The answer has the id `read`.
    pub(crate) fn read_app_window(&self, read: ScreenReadId, window: AppWindow) {
        tracing::debug!(?read, ocr = ?window.ocr, "app window read requested");
        self.send(read, ReadTarget::AppWindow(window));
    }

    fn send(&self, read: ScreenReadId, target: ReadTarget) {
        let request = ScreenRequest {
            read,
            target,
            requested: Instant::now(),
        };
        if self.requests.send(request).is_err() {
            tracing::warn!("the screen text reader stopped");
        }
    }
}

/// Answers the reads until the reader drops. Of the reads that wait together, only the newest
/// read of the focused field and the newest read of a window of another app get an answer
/// ([`newest_of_each_target`]).
fn answer_reads(requests: &mpsc::Receiver<ScreenRequest>, answers: &Mailbox<ScreenAnswer>) {
    // SAFETY: plain calls on the pseudo handle of this thread.
    if let Err(error) = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) } {
        tracing::warn!(%error, "failed to lower the priority of the screen text reader");
    }
    let mut connection = UiaConnection::connect(CONNECTION_TIMEOUT, TRANSACTION_TIMEOUT);
    let mut ocr = Ocr::default();
    while let Ok(oldest) = requests.recv() {
        for request in newest_of_each_target(iter::once(oldest).chain(requests.try_iter())) {
            let started = Instant::now();
            let waited = started - request.requested;
            let uia = connection.connected();
            let read = match request.target {
                ReadTarget::FocusedField { source, field_pixels } => {
                    answer_field_read(request.read, source, field_pixels, waited, uia, &mut ocr)
                }
                ReadTarget::AppWindow(window) => {
                    answer_app_window_read(request.read, &window, waited, uia, &mut ocr)
                }
            };
            answers.send(ScreenAnswer {
                read,
                sent: Instant::now(),
            });
        }
    }
}

/// The newest of `requests` that reads the focused field, then the newest that reads a window of
/// another app. Core uses only the newest read of each.
fn newest_of_each_target(
    requests: impl Iterator<Item = ScreenRequest>,
) -> impl Iterator<Item = ScreenRequest> {
    let (window_reads, field_reads): (Vec<_>, Vec<_>) =
        requests.partition(|request| matches!(request.target, ReadTarget::AppWindow(_)));
    field_reads
        .into_iter()
        .last()
        .into_iter()
        .chain(window_reads.into_iter().last())
}

/// Answers the read `read` of the focused field from `source`, which waited `waited` in the
/// queue. Without a connection to UIA, the read gives no text.
fn answer_field_read(
    read: ScreenReadId,
    source: ScreenSource,
    field_pixels: FieldPixels,
    waited: Duration,
    uia: Option<&Uia>,
    ocr: &mut Ocr,
) -> ScreenRead {
    let started = Instant::now();
    let (text, cursor) = uia.map_or((None, None), |uia| match source {
        ScreenSource::Accessibility(_) => (uia.screen_text(), None),
        ScreenSource::Ocr(_) => ocr.read(uia, field_pixels),
        ScreenSource::Cursor => (None, ocr.look_at_cursor(uia, field_pixels)),
    });
    tracing::debug!(
        ?read,
        ?source,
        ?waited,
        duration = ?started.elapsed(),
        lines = text.as_ref().map(|text| text.lines.len()),
        blocks = cursor.as_ref().map(|look| look.blocks.len()),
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

/// Answers the read `read` of `window`, the front window of an app without the focus, which
/// waited `waited` in the queue. The logs get only the counts of its lines and words, never its
/// text.
fn answer_app_window_read(
    read: ScreenReadId,
    window: &AppWindow,
    waited: Duration,
    uia: Option<&Uia>,
    ocr: &mut Ocr,
) -> ScreenRead {
    let started = Instant::now();
    let (text, source) = read_app_window(window, uia, ocr);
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

/// Reads the text of the front window of the app of `target` ([`front_window_of_app`]), and tells
/// its source: the text elements of its UIA tree, then the OCR of the window when they hold too
/// few words ([`AppWindow::ocr_after`]). When the OCR gives no text, the text of the tree stays.
/// No text and no OCR without UIA, for a private window ([`AppWindow::may_read`]), or for a window
/// that can hold a password field ([`Uia::can_hold_password_field`]).
fn read_app_window(
    target: &AppWindow,
    uia: Option<&Uia>,
    ocr: &mut Ocr,
) -> (Option<ScreenText>, ScreenSource) {
    let Some(window) = front_window_of_app(&target.app_id)
        .filter(|&window| target.may_read(window_title(window).as_deref()))
    else {
        return (None, WINDOW_TREE_READ);
    };
    let Ok(frame) = window_bounds(window) else {
        return (None, WINDOW_TREE_READ);
    };
    let Some(uia) = uia.filter(|uia| !uia.can_hold_password_field(window)) else {
        return (None, WINDOW_TREE_READ);
    };
    let tree = uia.window_text(window, frame);
    let Some(ocr_read) = target.ocr_after(tree.as_ref()) else {
        return (tree, WINDOW_TREE_READ);
    };
    (
        ocr.read_window(window, frame).or(tree),
        ScreenSource::Ocr(ocr_read),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read of the focused field with the pixels that `field_pixels` tells.
    fn field_read(field_pixels: FieldPixels) -> ScreenRequest {
        ScreenRequest {
            read: ScreenReadId::default(),
            target: ReadTarget::FocusedField {
                source: WINDOW_TREE_READ,
                field_pixels,
            },
            requested: Instant::now(),
        }
    }

    /// A read of the front window of the app `app_id`.
    fn window_read(app_id: &str) -> ScreenRequest {
        ScreenRequest {
            read: ScreenReadId::default(),
            target: ReadTarget::AppWindow(AppWindow {
                app_id: app_id.to_owned(),
                ocr: None,
            }),
            requested: Instant::now(),
        }
    }

    #[test]
    fn waiting_reads_answer_the_newest_field_read_then_the_newest_window_read() {
        let waiting = [
            field_read(FieldPixels::LeftOut),
            window_read("EXCEL.EXE"),
            field_read(FieldPixels::Read),
            window_read("notepad.exe"),
        ];

        let answered = newest_of_each_target(waiting.into_iter())
            .map(|request| format!("{:?}", request.target))
            .collect::<Vec<_>>();

        assert_eq!(
            answered,
            [
                format!("{:?}", field_read(FieldPixels::Read).target),
                format!("{:?}", window_read("notepad.exe").target),
            ]
        );
    }

    #[test]
    fn field_that_shows_its_text_only_on_the_screen_gives_its_pixels_to_the_read() {
        let surroundings = Surroundings {
            shows_text_only_on_screen: true,
            has_unreadable_text: true,
            ..Surroundings::default()
        };

        let pixels = FieldPixels::of(&surroundings);

        assert_eq!(pixels, FieldPixels::Read);
    }

    #[test]
    fn other_field_leaves_its_pixels_out_of_the_read() {
        let surroundings = Surroundings {
            has_unreadable_text: true,
            ..Surroundings::default()
        };

        let pixels = FieldPixels::of(&surroundings);

        assert_eq!(pixels, FieldPixels::LeftOut);
    }
}
