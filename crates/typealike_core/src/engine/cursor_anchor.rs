//! The anchor of the mirror in a field that shows its text only on the screen and gives no caret,
//! as a terminal: the block cursor that a look at the pixels of the field finds, else the bottom
//! edge of the field. The cursor is not a line of the screen text, but it tells which screen lines
//! are in the pane of the field, and it is the caret of the screen text.

use crate::desktop::{CursorLook, ScreenRead, ScreenReadId, ScreenRect, ScreenText};
use crate::screen;

use super::Engine;
use super::session::{FieldTextAccess, InputLineText, Session};

/// The characters that the user can type after a look at the cursor before the next look, because
/// the typed line can wrap onto the next row.
// ponytail: a fixed character budget, a wrap check from the width of the row if the looks cost too much
const MAX_CHARS_AFTER_LOOK: usize = 20;

/// The frame that the mirror shows below, else above, when the platform finds no caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MirrorAnchor {
    /// The frame on the screen.
    pub frame: ScreenRect,
    /// Where the frame comes from.
    pub kind: MirrorAnchorKind,
}

/// Where the anchor of the mirror comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorAnchorKind {
    /// The block cursor that the newest look at the pixels of the field found.
    Cursor,
    /// The block cursor that an earlier look of the session found, because the newest look found
    /// no block or more than one.
    Kept,
    /// The bottom edge of the field, because no look of the session found the cursor. The input
    /// line of a terminal is most often near that edge.
    FieldBottom,
}

/// What the looks at the block cursor in a session found.
#[derive(Debug, Default)]
pub(super) struct CursorLooks {
    /// The block of the newest look that found exactly one block.
    found: Option<FoundCursor>,
    /// Whether the newest look found exactly one block.
    is_newest_found: bool,
    /// How far the user typed at the newest look, or `None` before the first look.
    typed_at_look: Option<TypedSpot>,
    /// The look that runs, if any.
    running: Option<ScreenReadId>,
    /// The blocks of the newest look of the session with pixels.
    newest_blocks: Option<LookedBlocks>,
}

/// The blocks that a look found, and how far the user typed at the look.
#[derive(Debug)]
struct LookedBlocks {
    look: CursorLook,
    typed: TypedSpot,
}

/// The block cursor that a look found, and the frame of the field of that look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FoundCursor {
    block: ScreenRect,
    field: ScreenRect,
}

impl FoundCursor {
    /// Whether `other` is on the same row of the same field.
    fn is_on_the_row_of(self, other: Self) -> bool {
        self.field == other.field
            && self.block.top == other.block.top
            && self.block.bottom == other.block.bottom
    }
}

/// How far the user typed: the characters that the user typed in the session
/// ([`Session::typed_text`]), without the text that the session took from the input line. Enter
/// ends the session in a field that shows its text only on the screen, so the next session looks
/// again from its own read of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TypedSpot {
    chars: usize,
}

impl TypedSpot {
    fn of(typed: &str) -> Self {
        Self {
            chars: typed.chars().count(),
        }
    }

    /// Whether the row of the caret can be another row at `other` than at this spot.
    fn is_far_from(self, other: Self) -> bool {
        self.chars.abs_diff(other.chars) >= MAX_CHARS_AFTER_LOOK
    }
}

impl CursorLooks {
    /// Keeps `look`, a look after the user typed `typed`. A look that finds the cursor
    /// ([`CursorLooks::cursor_of`]) on another row moves the anchor to that cursor. On the row of
    /// the anchor, the anchor stays, so that the mirror does not move sideways while the user
    /// types. A look without pixels counts as a look that found no block. Returns the cursor that
    /// the look found.
    fn keep(&mut self, look: Option<&CursorLook>, spot: TypedSpot) -> Option<ScreenRect> {
        self.typed_at_look = Some(spot);
        let cursor = look.and_then(|look| {
            self.cursor_of(look, spot).map(|block| FoundCursor {
                block,
                field: look.field,
            })
        });
        if let Some(look) = look {
            self.newest_blocks = Some(LookedBlocks {
                look: look.clone(),
                typed: spot,
            });
        }
        self.is_newest_found = cursor.is_some();
        if cursor.is_some_and(|found| self.found.is_none_or(|kept| !kept.is_on_the_row_of(found))) {
            self.found = cursor;
        }
        cursor.map(|found| found.block)
    }

    /// The block cursor of `look`, a look after the user typed up to `spot`: its only block, else
    /// its only block that moved since the newest look of the session in a field with the same
    /// frame, when the user typed since that look. A block that keeps its frame, such as a mark of
    /// a sidebar or the cursor of another pane, is not the cursor. A block that moves while the
    /// user types nothing, such as a spinner, is not the cursor either.
    fn cursor_of(&self, look: &CursorLook, spot: TypedSpot) -> Option<ScreenRect> {
        if let [block] = look.blocks[..] {
            return Some(block);
        }
        let earlier = self
            .newest_blocks
            .as_ref()
            .filter(|earlier| earlier.look.field == look.field && earlier.typed != spot)?;
        let mut moved = look
            .blocks
            .iter()
            .filter(|block| !earlier.look.blocks.contains(block));
        match (moved.next(), moved.next()) {
            (Some(&block), None) => Some(block),
            _ => None,
        }
    }

    /// The anchor of the mirror in `field`, the frame of the field now, when a look of the session
    /// found the cursor in a field with that frame.
    fn anchor(&self, field: ScreenRect) -> Option<MirrorAnchor> {
        let found = self.found.filter(|found| found.field == field)?;
        let kind = if self.is_newest_found {
            MirrorAnchorKind::Cursor
        } else {
            MirrorAnchorKind::Kept
        };
        Some(MirrorAnchor {
            frame: found.block,
            kind,
        })
    }

    pub(super) fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Ends the look that runs without its answer, so that a later look can start.
    pub(super) fn end_unanswered(&mut self) {
        self.running = None;
    }

    /// Whether the session needs a new look after the user typed `typed`: no look runs, and the
    /// typed line can be on another row since the newest look.
    fn is_due(&self, typed: &str) -> bool {
        self.running.is_none()
            && self
                .typed_at_look
                .is_some_and(|spot| spot.is_far_from(TypedSpot::of(typed)))
    }
}

/// Starts the text of `session` with the text before `cursor` on the input line of `read`
/// ([`screen::text_before_cursor`]), when `read` is the read of the screen of the session and
/// `cursor` is the block cursor of its capture. The user can start a session on an input line that
/// holds text from before, and the field gives only its keys. The session takes that text once,
/// and never from a read that ran when it started ([`InputLineText::Closed`]).
fn take_input_line_text(session: &mut Session, read: &ScreenRead, cursor: ScreenRect) {
    let is_open = !session.has_screen_read && session.input_line == InputLineText::Open;
    if !is_open || session.field.text != FieldTextAccess::OnlyOnScreen {
        return;
    }
    if let Some(text) = read
        .text
        .as_ref()
        .and_then(|text| screen::text_before_cursor(text, cursor))
    {
        session.start_with_screen_text(&text);
    }
}

impl Engine {
    /// The anchor of the mirror in `field`, the frame of the field now, when the field of the
    /// session shows its text only on the screen: the block cursor that a look of the session
    /// found, else the bottom edge of the field. `None` in other fields.
    pub(crate) fn mirror_anchor(&self, field: ScreenRect) -> Option<MirrorAnchor> {
        let session = self
            .session
            .as_ref()
            .filter(|session| session.field.text == FieldTextAccess::OnlyOnScreen)?;
        let bottom_edge = MirrorAnchor {
            frame: ScreenRect {
                top: field.bottom,
                ..field
            },
            kind: MirrorAnchorKind::FieldBottom,
        };
        Some(session.cursor_looks.anchor(field).unwrap_or(bottom_edge))
    }

    /// Whether `read` is the look at the cursor that runs.
    pub(crate) fn is_cursor_look(&self, read: ScreenReadId) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.cursor_looks.running == Some(read))
    }

    /// Keeps the look at the cursor of `read` for the session, when `read` answers the look that
    /// runs or the newest read of the screen. Returns whether the found block moved. The newest
    /// read of the screen also ends a look that runs, because the platform answers only the
    /// newest of the reads that wait together. The read of the screen of the session also gives
    /// the session the text before the cursor on the input line ([`take_input_line_text`]).
    pub(crate) fn on_cursor_look(&mut self, read: &ScreenRead) -> bool {
        let is_newest_read = self.screen_reads.is_newest_reading(read.id);
        let Some(session) = &mut self.session else {
            return false;
        };
        let spot = TypedSpot::of(session.typed_text());
        let looks = &mut session.cursor_looks;
        let is_look = looks.running == Some(read.id);
        if is_look || is_newest_read {
            looks.running = None;
        }
        let has_look = is_look || is_newest_read && read.cursor.is_some();
        if !has_look {
            return false;
        }
        let found_before = looks.found;
        let cursor = looks.keep(read.cursor.as_ref(), spot);
        let is_moved = looks.found != found_before;
        if let Some(cursor) = cursor {
            take_input_line_text(session, read, cursor);
        }
        is_moved
    }

    /// Returns `read` without the screen lines beside the pane of its field, when the read looked
    /// at the cursor: its field shows its text only on the screen and gives no caret
    /// ([`screen::in_field_pane`]). The pane is the column of the cursor that the session found in
    /// a field with the frame of the look, else of the single block of the look. That cursor is
    /// also the caret of the read, so the lines under its row are below the field, also before
    /// the terminal shows the typed key.
    pub(crate) fn in_field_pane(&self, mut read: ScreenRead) -> ScreenRead {
        let Some(look) = &read.cursor else {
            return read;
        };
        let single_block = match look.blocks[..] {
            [block] => Some(block),
            _ => None,
        };
        let cursor = self
            .session
            .as_ref()
            .and_then(|session| session.cursor_looks.anchor(look.field))
            .map(|anchor| anchor.frame)
            .or(single_block);
        read.text = read.text.map(|text| ScreenText {
            caret: text.caret.or(cursor),
            ..screen::in_field_pane(text, cursor)
        });
        read
    }

    /// Whether the session needs a look at the cursor: its field shows its text only on the
    /// screen, no read of the screen runs, and the user typed far enough since the newest look for
    /// the typed line to be on another row.
    pub(crate) fn is_cursor_look_due(&self) -> bool {
        !self.screen_reads.is_reading()
            && self.session.as_ref().is_some_and(|session| {
                session.field.text == FieldTextAccess::OnlyOnScreen
                    && session.cursor_looks.is_due(session.typed_text())
            })
    }

    /// Starts a look at the cursor when [`Engine::is_cursor_look_due`], and returns its id.
    pub(crate) fn start_cursor_look(&mut self) -> Option<ScreenReadId> {
        if !self.is_cursor_look_due() {
            return None;
        }
        let read = self.screen_reads.next_id();
        self.session.as_mut()?.cursor_looks.running = Some(read);
        Some(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: ScreenRect = rect(0, 33, 1512, 908);
    /// Marks of a sidebar that keep their frames: two pairs of small blocks on one row.
    const MARKS: [ScreenRect; 4] = [
        rect(20, 600, 24, 610),
        rect(28, 600, 32, 610),
        rect(40, 600, 44, 610),
        rect(48, 600, 52, 610),
    ];
    const CURSOR: ScreenRect = rect(276, 713, 285, 733);
    const CURSOR_AFTER_TYPING: ScreenRect = rect(456, 713, 465, 733);
    const SPINNER: ScreenRect = rect(30, 120, 39, 140);
    const SPINNER_MOVED: ScreenRect = rect(39, 120, 48, 140);
    const FIRST_KEY: &str = "D";
    const TYPED: &str = "Deploy the staging server";

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// A look in `field` that found `blocks` and the [`MARKS`].
    fn look_in(field: ScreenRect, blocks: &[ScreenRect]) -> CursorLook {
        CursorLook {
            field,
            blocks: [MARKS.as_slice(), blocks].concat(),
        }
    }

    /// Returns the frame of the anchor in `field` after each look of `looks`, with how far the
    /// user typed at that look.
    fn anchor_after(looks: &[(CursorLook, &str)], field: ScreenRect) -> Option<ScreenRect> {
        let mut cursor_looks = CursorLooks::default();
        for (look, typed) in looks {
            cursor_looks.keep(Some(look), TypedSpot::of(typed));
        }
        cursor_looks.anchor(field).map(|anchor| anchor.frame)
    }

    #[test]
    fn cursor_that_moved_among_blocks_that_stayed_is_the_anchor() {
        let looks = [
            (look_in(FIELD, &[CURSOR]), FIRST_KEY),
            (look_in(FIELD, &[CURSOR_AFTER_TYPING]), TYPED),
        ];

        assert_eq!(anchor_after(&looks, FIELD), Some(CURSOR_AFTER_TYPING));
    }

    #[test]
    fn first_look_of_a_session_with_several_blocks_finds_no_cursor() {
        let looks = [(look_in(FIELD, &[CURSOR]), FIRST_KEY)];

        assert_eq!(anchor_after(&looks, FIELD), None);
    }

    #[test]
    fn block_that_moved_without_a_typed_key_is_not_the_cursor() {
        let looks = [
            (look_in(FIELD, &[SPINNER]), FIRST_KEY),
            (look_in(FIELD, &[SPINNER_MOVED]), FIRST_KEY),
        ];

        assert_eq!(anchor_after(&looks, FIELD), None);
    }

    #[test]
    fn spinner_that_moved_with_the_cursor_leaves_no_cursor() {
        let looks = [
            (look_in(FIELD, &[SPINNER, CURSOR]), FIRST_KEY),
            (look_in(FIELD, &[SPINNER_MOVED, CURSOR_AFTER_TYPING]), TYPED),
        ];

        assert_eq!(anchor_after(&looks, FIELD), None);
    }

    #[test]
    fn cursor_of_another_pane_that_stayed_is_not_the_cursor() {
        let other_pane_cursor = rect(1100, 400, 1109, 420);
        let looks = [
            (look_in(FIELD, &[other_pane_cursor, CURSOR]), FIRST_KEY),
            (look_in(FIELD, &[other_pane_cursor, CURSOR_AFTER_TYPING]), TYPED),
        ];

        assert_eq!(anchor_after(&looks, FIELD), Some(CURSOR_AFTER_TYPING));
    }

    #[test]
    fn look_in_a_field_with_another_frame_does_not_count_as_the_earlier_look() {
        let other_pane = rect(756, 33, 1512, 908);
        let looks = [
            (look_in(FIELD, &[CURSOR]), FIRST_KEY),
            (look_in(other_pane, &[CURSOR_AFTER_TYPING]), TYPED),
        ];

        assert_eq!(anchor_after(&looks, other_pane), None);
    }
}
