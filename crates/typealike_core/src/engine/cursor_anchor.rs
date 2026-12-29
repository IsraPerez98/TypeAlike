//! The anchor of the mirror in a field that shows its text only on the screen and gives no caret,
//! as a terminal: the block cursor that a look at the pixels of the field finds, else the bottom
//! edge of the field. The cursor is not a line of the screen text, but it tells which screen lines
//! are in the pane of the field, and it is the caret of the screen text.

use std::collections::BTreeMap;

use crate::desktop::{CursorLook, ScreenRead, ScreenReadId, ScreenRect, ScreenText, Surroundings};
use crate::screen::{self, NoInputLineText};

use super::Engine;
use super::drawn_terminal::{DrawnCursor, MAX_PROOF_LOOKS};
use super::echo::{Echo, SeenCursor};
use super::session::{FieldTextAccess, InputLineText, Session};

/// The characters that the user can type after a look at the cursor before the next look, because
/// the typed line can wrap onto the next row.
// ponytail: a fixed character budget, a wrap check from the width of the row if the looks cost too much
const MAX_CHARS_AFTER_LOOK: usize = 20;

/// The looks of a session, its read of the screen included, in which a session without a cursor
/// looks again at the next typed character. Then it waits for [`MAX_CHARS_AFTER_LOOK`] characters.
/// A cursor that blinks is off for about 0.6 s, which is 6 characters of a fast writer. At a hidden
/// prompt, no new text makes the terminal show it earlier.
pub(super) const MAX_LOOKS_WITHOUT_CURSOR: usize = 10;

/// The most looks without pixels in the search in a window without a field. A capture can fail once,
/// and an app that never gives pixels must not get a capture at each key.
const MAX_LOOKS_WITHOUT_PIXELS: usize = 4;

/// The most that the width and the height of a block can differ from the cell of the cursor, in
/// the units of [`ScreenRect`]. A frame in points rounds the same cell to one point more or less
/// on another row.
const CELL_SIZE_TOLERANCE: u32 = 1;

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
    /// The number of looks of the session, without the
    /// [`looks_without_pixels`](Self::looks_without_pixels).
    look_count: usize,
    /// The number of looks in a window without a field that gave no pixels, so they cannot tell
    /// whether the window shows a terminal.
    looks_without_pixels: usize,
    /// The characters that the user typed until the newest look started.
    typed_at_start: usize,
    /// The search for the cursor in a window without a field. `None` in a field that shows its text
    /// only on the screen, which is a terminal also without a proof.
    drawn: Option<DrawnCursor>,
    /// Whether the field shows the typed characters.
    echo: Echo,
}

/// The blocks that the look of a read found, how far the user typed at the look, and the cursor
/// that the session found in them.
#[derive(Debug)]
struct LookedBlocks {
    read: ScreenReadId,
    look: CursorLook,
    typed: TypedSpot,
    cursor: Option<ScreenRect>,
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

/// The size of a cell of a terminal, which its block cursor fills.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CellSize {
    width: i32,
    height: i32,
}

impl CellSize {
    pub(super) fn of(block: ScreenRect) -> Self {
        Self {
            width: block.right - block.left,
            height: block.bottom - block.top,
        }
    }

    /// Whether `block` has the size of this cell, give or take [`CELL_SIZE_TOLERANCE`].
    pub(super) fn fits(self, block: ScreenRect) -> bool {
        let size = Self::of(block);
        size.width.abs_diff(self.width) <= CELL_SIZE_TOLERANCE
            && size.height.abs_diff(self.height) <= CELL_SIZE_TOLERANCE
    }
}

/// The cell of the block cursor in each app: the size of the only block of the newest look in the
/// app that found exactly one block. The cells outlive the sessions, so that the first look of a
/// session can tell the cursor from the other blocks of the field.
#[derive(Debug, Default)]
pub(super) struct CursorCells {
    by_app: BTreeMap<String, CellSize>,
}

impl CursorCells {
    /// Keeps the size of the block of `look` as the cell of `app_id`, when `look` found exactly
    /// one block.
    fn learn(&mut self, app_id: &str, look: &CursorLook) {
        if let [block] = look.blocks[..] {
            self.by_app.insert(app_id.to_owned(), CellSize::of(block));
        }
    }

    fn of(&self, app_id: &str) -> Option<CellSize> {
        self.by_app.get(app_id).copied()
    }
}

/// The block cursor that `look` shows without an earlier look of the session: its only block, else
/// its only block with the size of `cell`, the cell of the cursor in the app. Each cell of a
/// terminal has the same size, and the other blocks of a field, such as the small marks that Herdr
/// draws in its sidebar, have another size.
fn cursor_in_look(look: &CursorLook, cell: Option<CellSize>) -> Option<ScreenRect> {
    if let [block] = look.blocks[..] {
        return Some(block);
    }
    let cell = cell?;
    only_block(look.blocks.iter().filter(|block| cell.fits(**block)))
}

/// The block of `blocks` when it has exactly one.
pub(super) fn only_block<'a>(mut blocks: impl Iterator<Item = &'a ScreenRect>) -> Option<ScreenRect> {
    match (blocks.next(), blocks.next()) {
        (Some(&block), None) => Some(block),
        _ => None,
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

    fn chars_to(self, other: Self) -> usize {
        self.chars.abs_diff(other.chars)
    }
}

impl CursorLooks {
    /// The looks of a session that starts in the place of `surroundings`.
    pub(super) fn in_place(surroundings: &Surroundings) -> Self {
        Self {
            drawn: surroundings.is_window_without_field.then(DrawnCursor::default),
            ..Self::default()
        }
    }

    /// Notes that a look, or a read with a look, starts after `typed_chars` typed characters.
    pub(super) fn note_start(&mut self, typed_chars: usize) {
        self.typed_at_start = typed_chars;
    }

    /// Keeps `look`, the look of `read` after the user typed up to `spot`, in an app whose cursor
    /// has the size of `cell`. A look that finds the cursor ([`CursorLooks::cursor_of`]) on another
    /// row moves the anchor to that cursor. On the row of the anchor, the anchor stays, so that the
    /// mirror does not move sideways while the user types. A look without pixels counts as a look
    /// that found no block, but not in the search in a window without a field. Returns the cursor
    /// that the look found. The look of the read whose look it kept last, which the platform can
    /// give before the text of the read and then with it, counts once.
    fn keep(
        &mut self,
        read: ScreenReadId,
        look: Option<&CursorLook>,
        spot: TypedSpot,
        cell: Option<CellSize>,
    ) -> Option<ScreenRect> {
        if let Some(kept) = self.newest_blocks.as_ref().filter(|newest| newest.read == read) {
            return kept.cursor;
        }
        self.typed_at_look = Some(spot);
        if look.is_none() && self.drawn.is_some() {
            self.looks_without_pixels += 1;
        } else {
            self.look_count += 1;
        }
        let cursor = look.and_then(|look| {
            self.cursor_of(look, spot, cell).map(|block| FoundCursor {
                block,
                field: look.field,
            })
        });
        if let Some(look) = look {
            self.newest_blocks = Some(LookedBlocks {
                read,
                look: look.clone(),
                typed: spot,
                cursor: cursor.map(|found| found.block),
            });
        }
        self.is_newest_found = cursor.is_some();
        self.note_in_echo(cursor, spot);
        if cursor.is_some_and(|found| self.found.is_none_or(|kept| !kept.is_on_the_row_of(found))) {
            self.found = cursor;
        }
        cursor.map(|found| found.block)
    }

    /// Gives the `cursor` of a look after the user typed up to `spot` to the search for the proof
    /// that the typed characters show. In a window without a field, only a block that moved with
    /// the typed characters is a cursor, so that cursor is the proof.
    fn note_in_echo(&mut self, cursor: Option<FoundCursor>, spot: TypedSpot) {
        if self.drawn.is_none() {
            let typed = self.typed_at_start.min(spot.chars)..=spot.chars;
            self.echo.note_look(cursor.map(|found| SeenCursor {
                block: found.block,
                field: found.field,
                typed,
            }));
        } else if cursor.is_some() {
            self.echo.prove();
        }
    }

    pub(super) fn echo(&self) -> &Echo {
        &self.echo
    }

    /// The block cursor of `look`, a look after the user typed up to `spot`, in an app whose
    /// cursor has the size of `cell`: the cursor that the look shows by itself
    /// ([`cursor_in_look`]), else its only block that moved since the newest look of the session in
    /// a field with the same frame, when the user typed since that look. A block that keeps its
    /// frame, such as a mark of a sidebar or the cursor of another pane, is not the cursor. A block
    /// that moves while the user types nothing, such as a spinner, is not the cursor either. A
    /// window without a field needs more proof ([`DrawnCursor::cursor_in`]).
    fn cursor_of(
        &mut self,
        look: &CursorLook,
        spot: TypedSpot,
        cell: Option<CellSize>,
    ) -> Option<ScreenRect> {
        if let Some(drawn) = &mut self.drawn {
            return drawn.cursor_in(look, self.typed_at_start.min(spot.chars)..=spot.chars);
        }
        if let Some(block) = cursor_in_look(look, cell) {
            return Some(block);
        }
        let earlier = self
            .newest_blocks
            .as_ref()
            .filter(|earlier| earlier.look.field == look.field && earlier.typed != spot)?;
        only_block(
            look.blocks
                .iter()
                .filter(|block| !earlier.look.blocks.contains(block)),
        )
    }

    /// The anchor of the mirror in `field`, the frame of the field now, when a look of the session
    /// found the cursor in a field with that frame.
    fn anchor(&self, field: ScreenRect) -> Option<MirrorAnchor> {
        self.found.filter(|found| found.field == field)?;
        self.newest_anchor()
    }

    /// The anchor of the mirror at the cursor that a look of the session found, in a field with any
    /// frame.
    pub(super) fn newest_anchor(&self) -> Option<MirrorAnchor> {
        let found = self.found?;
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

    /// The number of looks of the session.
    pub(super) fn count(&self) -> usize {
        self.look_count
    }

    /// Ends the look that runs without its answer, so that a later look can start.
    pub(super) fn end_unanswered(&mut self) {
        self.running = None;
    }

    /// Whether the session needs a new look after the user typed `typed`: no look runs, and the
    /// user typed [`CursorLooks::chars_between_looks`] since the newest look. The first look of a
    /// field that shows its text only on the screen comes with its read of the screen, and a window
    /// without a field has no such read. That window gets no look after its search ended
    /// ([`CursorLooks::is_search_over`]), because it can be a game or a list of files, which never
    /// gets a cursor.
    fn is_due(&self, typed: &str) -> bool {
        let is_typed_far_enough = self.typed_at_look.map_or(self.drawn.is_some(), |spot| {
            spot.chars_to(TypedSpot::of(typed)) >= self.chars_between_looks()
        });
        let is_far_enough = is_typed_far_enough || self.is_echo_look_due(typed);
        self.running.is_none() && is_far_enough && !self.is_search_over()
    }

    /// Whether the search in a window without a field ended, because no look found a terminal in
    /// it or the looks give no pixels.
    pub(super) fn is_search_over(&self) -> bool {
        let has_no_more_looks =
            self.look_count >= MAX_PROOF_LOOKS || self.looks_without_pixels >= MAX_LOOKS_WITHOUT_PIXELS;
        self.drawn.is_some() && self.found.is_none() && has_no_more_looks
    }

    /// Whether the user typed enough characters since the newest look for the next look that can
    /// prove whether the field shows them ([`Echo::chars_to_next_look`]). Deleted characters do not
    /// count.
    fn is_echo_look_due(&self, typed: &str) -> bool {
        let typed_chars = TypedSpot::of(typed).chars;
        self.typed_at_look
            .zip(self.echo.chars_to_next_look())
            .is_some_and(|(spot, chars)| typed_chars >= spot.chars.saturating_add(chars))
    }

    /// The characters between two looks: one in the first [`MAX_LOOKS_WITHOUT_CURSOR`] looks of a
    /// session whose looks found no cursor, and in a window without a field until a look finds it,
    /// because the next look finds a cursor that blinked off or that moved among marks. Else
    /// [`MAX_CHARS_AFTER_LOOK`], because the typed line can wrap onto the next row.
    fn chars_between_looks(&self) -> usize {
        let is_searching = self.drawn.is_some() || self.look_count < MAX_LOOKS_WITHOUT_CURSOR;
        if self.found.is_none() && is_searching {
            1
        } else {
            MAX_CHARS_AFTER_LOOK
        }
    }
}

/// What a read of the screen gave a session from the input line of a field that shows its text only
/// on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputLineOutcome {
    /// The session starts with the text before the block cursor.
    Taken,
    /// The session knows only the typed keys.
    NotTaken(NoInputLineText),
}

/// Starts the text of `session` with the text before `cursor` on the input line of `read`
/// ([`screen::text_before_cursor`]), when `read` is the read of the screen of the session and
/// `cursor` is the block cursor of its capture. The user can start a session on an input line that
/// holds text from before, and the field gives only its keys. The session takes that text once,
/// and never from a read that ran when it started ([`InputLineText::Closed`]). Returns what the
/// session took, or `None` for a read that has no input line for the session.
fn take_input_line_text(
    session: &mut Session,
    read: &ScreenRead,
    cursor: Option<ScreenRect>,
) -> Option<InputLineOutcome> {
    let screen_text = read.text.as_ref()?;
    if session.has_screen_read || session.field.text != FieldTextAccess::OnlyOnScreen {
        return None;
    }
    let held = match session.input_line {
        InputLineText::Taken(_) => return None,
        InputLineText::Closed => Err(NoInputLineText::EarlierRead),
        InputLineText::Open => cursor
            .ok_or(NoInputLineText::NoCursor)
            .and_then(|cursor| screen::text_before_cursor(screen_text, cursor)),
    };
    Some(match held {
        Ok(text) => {
            session.start_with_screen_text(&text);
            InputLineOutcome::Taken
        }
        Err(reason) => InputLineOutcome::NotTaken(reason),
    })
}

/// Gives the text of `read`, the newest read of the screen, with `cursor`, the cursor of its look,
/// to the search for the proof that the field shows the typed characters. A read that ran when the
/// session started can show the input line of the session before, so it tells nothing.
fn note_read_in_echo(session: &mut Session, read: &ScreenRead, cursor: Option<ScreenRect>) {
    let Some(screen_text) = &read.text else {
        return;
    };
    if session.input_line == InputLineText::Closed {
        return;
    }
    let typed = session.text_before_screen_read().to_owned();
    session.cursor_looks.echo.note_read(screen_text, cursor, &typed);
}

impl Engine {
    /// The anchor of the mirror in `field`, the frame of the field now, when the field of the
    /// session shows its text only on the screen: the block cursor that a look of the session
    /// found, else the bottom edge of the field. A terminal that the app draws in its window has no
    /// field frame, so only the cursor is its anchor. `None` in other fields.
    pub(crate) fn mirror_anchor(&self, field: Option<ScreenRect>) -> Option<MirrorAnchor> {
        let session = self
            .session
            .as_ref()
            .filter(|session| session.field.text == FieldTextAccess::OnlyOnScreen)?;
        if session.field.is_drawn_terminal() {
            return session.cursor_looks.newest_anchor();
        }
        let field = field?;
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
    /// runs or the newest read of the screen, also when `read` gives the look before its text.
    /// Returns whether the found block moved. The newest read of the screen also ends a look that
    /// runs, because the platform answers only the newest of the reads that wait together. The
    /// read of the screen of the session also gives the session the text before the cursor on the
    /// input line ([`take_input_line_text`]). A look with exactly one block also gives its size to
    /// the cell of the app ([`CursorCells`]), also without a session, but not a look in a window
    /// without a field, whose only block can be an icon. A session in such a window is in a
    /// terminal from the first look that finds the cursor.
    pub(crate) fn on_cursor_look(&mut self, read: &ScreenRead) -> bool {
        let is_newest_read = self.screen_reads.is_newest_reading(read.id);
        let is_in_window_without_field = self.screen_reads.is_reading_pane()
            || self
                .session
                .as_ref()
                .is_some_and(|session| session.field.is_window_without_field);
        if !is_in_window_without_field && (is_newest_read || self.is_cursor_look(read.id)) {
            self.learn_cursor_cell(read.cursor.as_ref());
        }
        let cell = self.cursor_cell();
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
        let found_before = looks.found;
        let cursor = if has_look {
            looks.keep(read.id, read.cursor.as_ref(), spot, cell)
        } else {
            None
        };
        let is_moved = looks.found != found_before;
        if is_newest_read {
            note_read_in_echo(session, read, cursor);
        }
        if !has_look {
            return false;
        }
        if cursor.is_some() && session.field.is_unproven_window() {
            session.field.text = FieldTextAccess::OnlyOnScreen;
            let proof = self.suggestion_log.is_on().then(|| session.proven_terminal());
            self.log_facts.extend(proof);
        }
        if let Some(outcome) = take_input_line_text(session, read, cursor) {
            self.input_line_outcome = Some(outcome);
        }
        is_moved
    }

    /// Returns what the newest read of the screen gave the session from its input line, once.
    pub(crate) fn take_input_line_outcome(&mut self) -> Option<InputLineOutcome> {
        self.input_line_outcome.take()
    }

    /// Returns `read` without the screen lines beside the pane of its field, when the read looked
    /// at the cursor: its field shows its text only on the screen and gives no caret
    /// ([`screen::in_field_pane`]). The pane is the column of the cursor that the session found in
    /// a field with the frame of the look, else of the cursor that the look shows by itself
    /// ([`cursor_in_look`]). That cursor is also the caret of the read, so the lines under its row
    /// are below the field, also before the terminal shows the typed key. A read of the pane of a
    /// drawn terminal gives no text when the session in that terminal ended.
    pub(crate) fn in_field_pane(&self, mut read: ScreenRead) -> ScreenRead {
        let is_pane_read = self.screen_reads.is_reading_pane();
        if is_pane_read && self.drawn_terminal_cursor().is_none() {
            read.text = None;
        }
        let Some(look) = &read.cursor else {
            return read;
        };
        let cursor = self
            .session
            .as_ref()
            .and_then(|session| session.cursor_looks.anchor(look.field))
            .map(|anchor| anchor.frame)
            .or_else(|| cursor_in_look(look, self.cursor_cell()).filter(|_| !is_pane_read));
        read.text = read.text.map(|text| ScreenText {
            caret: text.caret.or(cursor),
            ..screen::in_field_pane(text, cursor)
        });
        read
    }

    /// The id of the app of the looks at the cursor: the app of the session, else the app that had
    /// the focus at the last settle of the input.
    fn look_app_id(&self) -> Option<&str> {
        self.session_app()
            .map(|app| app.app_id.as_str())
            .or_else(|| self.app_screens.focused_app_id())
    }

    /// The cell of the cursor in the app of the looks.
    fn cursor_cell(&self) -> Option<CellSize> {
        self.cursor_cells.of(self.look_app_id()?)
    }

    /// Gives the size of the block of `look` to the cell of the app of the looks, when `look`
    /// found exactly one block ([`CursorCells::learn`]).
    fn learn_cursor_cell(&mut self, look: Option<&CursorLook>) {
        let (Some(look), Some(app_id)) = (look, self.look_app_id().map(str::to_owned)) else {
            return;
        };
        self.cursor_cells.learn(&app_id, look);
    }

    /// Whether the session needs a look at the cursor: its field shows its text only on the
    /// screen, or is a window that can hold a terminal, it gets suggestions, no read of the screen
    /// runs, and the user typed far enough since the newest look
    /// ([`CursorLooks::chars_between_looks`]).
    pub(crate) fn is_cursor_look_due(&self) -> bool {
        !self.screen_reads.is_reading()
            && self.session.as_ref().is_some_and(|session| {
                !session.field.is_excluded
                    && (session.field.text == FieldTextAccess::OnlyOnScreen
                        || session.field.is_unproven_window())
                    && session.cursor_looks.is_due(session.typed_text())
            })
    }

    /// Starts a look at the cursor when [`Engine::is_cursor_look_due`], and returns its id.
    pub(crate) fn start_cursor_look(&mut self) -> Option<ScreenReadId> {
        if !self.is_cursor_look_due() {
            return None;
        }
        let read = self.screen_reads.next_id();
        let session = self.session.as_mut()?;
        let typed_chars = session.typed_text().chars().count();
        session.cursor_looks.note_start(typed_chars);
        session.cursor_looks.running = Some(read);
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
    /// Marks with the size of a cell that a terminal program draws and keeps in place.
    const CELL_MARKS: [ScreenRect; 2] = [rect(20, 100, 29, 120), rect(20, 140, 29, 160)];
    const CURSOR: ScreenRect = rect(276, 713, 285, 733);
    const CURSOR_AFTER_TYPING: ScreenRect = rect(456, 713, 465, 733);
    const SPINNER: ScreenRect = rect(30, 120, 39, 140);
    const SPINNER_MOVED: ScreenRect = rect(39, 120, 48, 140);
    const HERDR: &str = "dev.herdr.app";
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

    /// A look in [`FIELD`] that found only `block`.
    fn look_with_only(block: ScreenRect) -> CursorLook {
        look_with_blocks(&[block])
    }

    /// A look in [`FIELD`] that found only `blocks`.
    fn look_with_blocks(blocks: &[ScreenRect]) -> CursorLook {
        CursorLook {
            field: FIELD,
            blocks: blocks.to_vec(),
        }
    }

    /// Returns the looks of a session that kept each look of `looks`, with how far the user typed
    /// at that look, as the look of a read of its own.
    fn looks_after(looks: &[(CursorLook, &str)]) -> CursorLooks {
        let mut cursor_looks = CursorLooks::default();
        let mut read = ScreenReadId::default();
        for (look, typed) in looks {
            read = read.next();
            cursor_looks.keep(read, Some(look), TypedSpot::of(typed), None);
        }
        cursor_looks
    }

    /// Returns the frame of the anchor in `field` after each look of `looks`, with how far the
    /// user typed at that look.
    fn anchor_after(looks: &[(CursorLook, &str)], field: ScreenRect) -> Option<ScreenRect> {
        looks_after(looks).anchor(field).map(|anchor| anchor.frame)
    }

    /// Returns whether a look is due after each `typed` of `typed_now`, after each look of
    /// `looks`, with how far the user typed at that look.
    fn is_due_after<const N: usize>(looks: &[(CursorLook, &str)], typed_now: [&str; N]) -> [bool; N] {
        let cursor_looks = looks_after(looks);
        typed_now.map(|typed| cursor_looks.is_due(typed))
    }

    #[test]
    fn look_without_a_block_makes_a_look_due_at_the_next_key() {
        let looks = [(look_with_blocks(&[]), FIRST_KEY)];

        assert_eq!(is_due_after(&looks, [FIRST_KEY, "De"]), [false, true]);
    }

    #[test]
    fn look_with_several_blocks_of_the_cell_size_makes_a_look_due_at_the_next_key() {
        let marks_and_cursor = look_with_blocks(&[CELL_MARKS.as_slice(), &[CURSOR]].concat());
        let looks = [(marks_and_cursor, FIRST_KEY)];

        assert_eq!(is_due_after(&looks, ["De"]), [true]);
    }

    #[test]
    fn ten_looks_without_a_cursor_wait_for_twenty_typed_characters() {
        let typed = "Deploy the staging servers in the harbor";
        let looks = [2, 9, 10].map(|count| {
            let looks = (1..=count).map(|chars| (look_with_blocks(&[]), &typed[..chars]));
            is_due_after(
                &looks.collect::<Vec<_>>(),
                [&typed[..=count], &typed[..count + 20]],
            )
        });

        assert_eq!(looks, [[true, true], [true, true], [false, true]]);
    }

    #[test]
    fn second_answer_of_the_same_read_counts_as_one_look() {
        let mut cursor_looks = CursorLooks::default();
        let read = ScreenReadId::default().next();
        cursor_looks.keep(read, Some(&look_with_blocks(&[])), TypedSpot::of("D"), None);

        cursor_looks.keep(read, Some(&look_with_blocks(&[])), TypedSpot::of("D"), None);

        assert!(cursor_looks.is_due("De"));
    }

    #[test]
    fn kept_cursor_that_moved_with_a_character_waits_for_twenty_typed_characters() {
        let cell = CURSOR.right - CURSOR.left;
        let after_the_second_key = ScreenRect {
            left: CURSOR.left + cell,
            right: CURSOR.right + cell,
            ..CURSOR
        };
        let looks = [
            (look_with_only(CURSOR), FIRST_KEY),
            (look_with_only(after_the_second_key), "De"),
            (look_with_blocks(&[]), TYPED),
        ];

        assert_eq!(is_due_after(&looks, ["Deploy the staging servers"]), [false]);
    }

    /// Returns the frame of the anchor after `look`, the first look of a session, in an app whose
    /// cursor has the size of `cell`.
    fn first_look_anchor(look: &CursorLook, cell: ScreenRect) -> Option<ScreenRect> {
        let mut cursor_looks = CursorLooks::default();
        cursor_looks.keep(
            ScreenReadId::default(),
            Some(look),
            TypedSpot::of(FIRST_KEY),
            Some(CellSize::of(cell)),
        );
        cursor_looks.anchor(look.field).map(|anchor| anchor.frame)
    }

    #[test]
    fn only_block_of_the_cell_size_among_smaller_blocks_is_the_cursor() {
        let look = look_in(FIELD, &[CURSOR]);

        assert_eq!(first_look_anchor(&look, CURSOR_AFTER_TYPING), Some(CURSOR));
    }

    #[test]
    fn block_that_moved_is_the_cursor_when_no_block_has_the_size_of_the_cell() {
        let mut cursor_looks = CursorLooks::default();
        let cell_of_another_font = Some(CellSize::of(rect(0, 0, 12, 26)));
        let first_read = ScreenReadId::default();
        let first_look = look_in(FIELD, &[CURSOR]);
        cursor_looks.keep(
            first_read,
            Some(&first_look),
            TypedSpot::of(FIRST_KEY),
            cell_of_another_font,
        );

        let look_after_typing = look_in(FIELD, &[CURSOR_AFTER_TYPING]);
        cursor_looks.keep(
            first_read.next(),
            Some(&look_after_typing),
            TypedSpot::of(TYPED),
            cell_of_another_font,
        );

        let anchor = cursor_looks.anchor(FIELD).map(|anchor| anchor.frame);
        assert_eq!(anchor, Some(CURSOR_AFTER_TYPING));
    }

    #[test]
    fn look_with_only_blocks_smaller_than_the_cell_finds_no_cursor() {
        let fifth_mark = rect(60, 600, 64, 610);
        let look = look_in(FIELD, &[fifth_mark]);

        assert_eq!(first_look_anchor(&look, CURSOR), None);
    }

    #[test]
    fn two_blocks_of_the_cell_size_find_no_cursor() {
        let other_pane_cursor = rect(1100, 400, 1109, 420);
        let look = look_in(FIELD, &[other_pane_cursor, CURSOR]);

        assert_eq!(first_look_anchor(&look, CURSOR), None);
    }

    #[test]
    fn block_one_point_larger_than_the_cell_is_a_cell_and_two_points_are_not() {
        let blocks = [rect(276, 713, 286, 734), rect(276, 713, 285, 735)];

        let anchors = blocks.map(|block| first_look_anchor(&look_in(FIELD, &[block]), CURSOR));

        assert_eq!(anchors, [Some(blocks[0]), None]);
    }

    #[test]
    fn single_block_of_a_new_size_replaces_the_cell_of_the_app() {
        let mut cells = CursorCells::default();
        let larger_font_cursor = rect(276, 713, 288, 739);
        cells.learn(HERDR, &look_with_only(CURSOR));

        cells.learn(HERDR, &look_with_only(larger_font_cursor));

        assert_eq!(cells.of(HERDR), Some(CellSize::of(larger_font_cursor)));
    }

    #[test]
    fn look_with_several_blocks_keeps_the_cell_of_the_app() {
        let mut cells = CursorCells::default();
        cells.learn(HERDR, &look_with_only(CURSOR));

        cells.learn(HERDR, &look_in(FIELD, &[]));

        assert_eq!(cells.of(HERDR), Some(CellSize::of(CURSOR)));
    }

    #[test]
    fn cell_of_one_app_is_not_the_cell_of_another_app() {
        let mut cells = CursorCells::default();

        cells.learn(HERDR, &look_with_only(CURSOR));

        assert_eq!(cells.of("com.mitchellh.ghostty"), None);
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
