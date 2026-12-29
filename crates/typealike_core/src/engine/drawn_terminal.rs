//! A terminal that an app draws in its window without a field, as `RSCode` does. The platform tells
//! only that the window has no field, so a session there is in a terminal only after a look found
//! a block that moved with the typed characters, as a block cursor does.

use std::collections::VecDeque;
use std::ops::RangeInclusive;

use crate::desktop::{CursorLook, ScreenRect, Surroundings};
use crate::log_facts::{LogFact, TerminalSearch, TerminalSearchEnd};

use super::Engine;
use super::cursor_anchor::{CellSize, only_block};
use super::session::{Session, SessionField};

/// The most looks of a session in a window without a field in which no look finds a terminal. Most
/// such windows hold none, and each look is a capture of the window.
pub(super) const MAX_PROOF_LOOKS: usize = 4;

/// The looks of a session in a window without a field, and the cell of the cursor that they proved.
#[derive(Debug, Default)]
pub(super) struct DrawnCursor {
    /// The newest looks, oldest first, at most [`MAX_PROOF_LOOKS`]. A look can miss the cursor, so
    /// the search for a moved block reads all of them.
    earlier: VecDeque<TimedLook>,
    /// The cell of the cursor that moved.
    cell: Option<CellSize>,
}

/// A look, and the characters that the user typed in the session until its start and its answer.
#[derive(Debug)]
struct TimedLook {
    look: CursorLook,
    typed: RangeInclusive<usize>,
}

impl DrawnCursor {
    /// The cursor of the terminal in `look`, whose capture was at a time in `typed`, the typed
    /// characters of the session until the start and until the answer of the look: the only block
    /// with the size of the proven cursor, else the only block that moved with the typed
    /// characters. One block alone is no cursor, because an icon can have the shape of a cell.
    pub(super) fn cursor_in(
        &mut self,
        look: &CursorLook,
        typed: RangeInclusive<usize>,
    ) -> Option<ScreenRect> {
        let now = TimedLook {
            look: look.clone(),
            typed,
        };
        let cursor = self
            .cell
            .and_then(|cell| only_block(look.blocks.iter().filter(|block| cell.fits(**block))))
            .or_else(|| {
                self.earlier
                    .iter()
                    .rev()
                    .find_map(|earlier| now.moved_cursor_since(earlier))
            });
        if let Some(cursor) = cursor {
            self.cell = Some(CellSize::of(cursor));
        }
        self.earlier.push_back(now);
        if self.earlier.len() > MAX_PROOF_LOOKS {
            self.earlier.pop_front();
        }
        cursor
    }
}

impl TimedLook {
    /// The only new block of this look that is a block of `earlier` which moved to the right on
    /// its row, by one cell for each character that the app can show since `earlier`.
    fn moved_cursor_since(&self, earlier: &Self) -> Option<ScreenRect> {
        let moved_cells = self.cells_since(earlier)?;
        let (now, before) = (&self.look.blocks, &earlier.look.blocks);
        let gone = before
            .iter()
            .filter(|block| !now.contains(block))
            .collect::<Vec<_>>();
        only_block(now.iter().filter(|block| {
            !before.contains(block)
                && gone
                    .iter()
                    .any(|gone| is_moved_by(**gone, **block, moved_cells.clone()))
        }))
    }

    /// The cells that a cursor can move between the captures of `earlier` and of this look, in a
    /// window with the same frame ([`cells_between`]).
    fn cells_since(&self, earlier: &Self) -> Option<RangeInclusive<i32>> {
        let cells = cells_between(&earlier.typed, &self.typed)?;
        (self.look.field == earlier.look.field).then(|| (*cells.start()).max(1)..=*cells.end())
    }
}

/// The cells that the cursor moves between the captures of two looks when each typed character
/// takes one cell. `earlier` and `now` are the typed characters of the session until the start and
/// until the answer of each look. A look starts at a key that the app did not handle yet, so its
/// capture can lack that key. Deleted characters make the cells negative.
pub(super) fn cells_between(
    earlier: &RangeInclusive<usize>,
    now: &RangeInclusive<usize>,
) -> Option<RangeInclusive<i32>> {
    let chars = |count: &usize| i32::try_from(*count).ok();
    let fewest = chars(now.start())? - 1 - chars(earlier.end())?;
    let most = chars(now.end())? + 1 - chars(earlier.start())?;
    Some(fewest..=most)
}

/// Whether `after` is the block `before` moved to the right on its row by a number of its cells in
/// `cells`. A cell can be a part of a point wider than its block, so each cell can add 1 point.
pub(super) fn is_moved_by(before: ScreenRect, after: ScreenRect, mut cells: RangeInclusive<i32>) -> bool {
    let is_same_row = before.top == after.top && before.bottom == after.bottom;
    let shift = after.left - before.left;
    let width = before.right - before.left;
    is_same_row
        && CellSize::of(before).fits(after)
        && cells.any(|cells| (shift - cells * width).abs() <= cells)
}

impl SessionField {
    /// Whether the session is in a window without a field in which no look found a terminal yet.
    pub(super) fn is_unproven_window(&self) -> bool {
        self.is_window_without_field && !self.holds_text()
    }

    /// Whether the session is in a terminal that the app draws in its window without a field.
    pub(super) fn is_drawn_terminal(&self) -> bool {
        self.is_window_without_field && self.holds_text()
    }
}

impl Session {
    /// The search of a session whose newest look proved the terminal.
    pub(super) fn proven_terminal(&self) -> LogFact {
        self.terminal_search(TerminalSearchEnd::Proven)
    }

    fn terminal_search(&self, end: TerminalSearchEnd) -> LogFact {
        LogFact::TerminalSearch(TerminalSearch {
            end,
            looks: self.cursor_looks.count(),
            typed_chars: self.typed_text().chars().count(),
        })
    }

    /// The search of a session that ends without a proof, in a window without a field that gets
    /// suggestions.
    fn unproven_terminal(&self) -> Option<LogFact> {
        if !self.field.is_unproven_window() || self.field.is_excluded {
            return None;
        }
        let end = if self.cursor_looks.count() < MAX_PROOF_LOOKS {
            TerminalSearchEnd::SessionEnded
        } else {
            TerminalSearchEnd::LooksUsedUp
        };
        Some(self.terminal_search(end))
    }
}

impl Engine {
    /// Ends the session, and notes for the suggestion log that its search for a terminal gave no
    /// proof.
    pub(super) fn take_session(&mut self) -> Option<Session> {
        let session = self.session.take()?;
        if self.suggestion_log.is_on() {
            self.log_facts.extend(session.unproven_terminal());
        }
        Some(session)
    }

    /// Whether the session is in a window without a field in which no look found a terminal yet.
    pub(crate) fn is_in_unproven_window(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.field.is_unproven_window())
    }

    /// The cursor of the session in a terminal that the app draws in its window without a field.
    /// `None` in other places.
    pub(crate) fn drawn_terminal_cursor(&self) -> Option<ScreenRect> {
        self.session
            .as_ref()
            .filter(|session| session.field.is_drawn_terminal())
            .and_then(|session| session.cursor_looks.newest_anchor())
            .map(|anchor| anchor.frame)
    }

    /// Returns `surroundings` as the session sees them: the window of a drawn terminal is a field
    /// that shows its text only on the screen.
    pub(crate) fn as_session_sees(&self, surroundings: Surroundings) -> Surroundings {
        let is_drawn_terminal =
            surroundings.is_window_without_field && self.drawn_terminal_cursor().is_some();
        Surroundings {
            shows_text_only_on_screen: surroundings.shows_text_only_on_screen || is_drawn_terminal,
            has_unreadable_text: surroundings.has_unreadable_text || is_drawn_terminal,
            ..surroundings
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: ScreenRect = rect(200, 80, 1224, 848);
    const ICON: ScreenRect = rect(1142, 94, 1148, 104);

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    const fn cell(left: i32, top: i32) -> ScreenRect {
        rect(left, top, left + 8, top + 17)
    }

    /// The cursor that the last of `looks` gives, each look with its blocks and the characters
    /// typed until its start and its answer.
    fn cursor_after(looks: &[(&[ScreenRect], RangeInclusive<usize>)]) -> Option<ScreenRect> {
        let mut cursor = DrawnCursor::default();
        looks
            .iter()
            .map(|(blocks, typed)| {
                let look = CursorLook {
                    field: WINDOW,
                    blocks: blocks.to_vec(),
                };
                cursor.cursor_in(&look, typed.clone())
            })
            .last()
            .flatten()
    }

    #[test]
    fn capture_can_lack_the_key_that_started_its_look_or_show_the_keys_after_it() {
        let shifts = [0, 8, 16, 24, 32];

        let cursors = shifts.map(|shift| {
            let after = cell(300 + shift, 500);
            cursor_after(&[(&[cell(300, 500)], 1..=1), (&[after], 2..=3)]) == Some(after)
        });

        assert_eq!(cursors, [false, true, true, true, false]);
    }

    #[test]
    fn cells_with_a_part_of_a_point_move_by_more_than_the_width_of_the_cursor() {
        let after_six_cells_of_eight_and_a_half_points = cell(351, 500);

        let cursor = cursor_after(&[
            (&[ICON, cell(300, 500)], 1..=1),
            (&[ICON, after_six_cells_of_eight_and_a_half_points], 7..=7),
        ]);

        assert_eq!(cursor, Some(after_six_cells_of_eight_and_a_half_points));
    }

    #[test]
    fn block_on_another_row_or_of_another_size_is_not_the_cursor_that_moved() {
        let moved = [cell(308, 517), rect(308, 500, 318, 517), rect(308, 500, 316, 519)];

        let cursors = moved.map(|moved| cursor_after(&[(&[cell(300, 500)], 1..=1), (&[moved], 2..=2)]));

        assert_eq!(cursors, [None; 3]);
    }

    #[test]
    fn two_blocks_that_moved_give_no_cursor() {
        let cursor = cursor_after(&[
            (&[cell(300, 500), cell(700, 500)], 1..=1),
            (&[cell(308, 500), cell(708, 500)], 2..=2),
        ]);

        assert_eq!(cursor, None);
    }

    #[test]
    fn block_that_moved_while_the_user_typed_nothing_is_not_the_cursor() {
        let cursor = cursor_after(&[(&[cell(300, 500)], 1..=1), (&[cell(316, 500)], 1..=1)]);

        assert_eq!(cursor, None);
    }

    #[test]
    fn proven_cursor_can_be_on_any_row() {
        let on_the_next_row = cell(240, 517);

        let cursor = cursor_after(&[
            (&[ICON, cell(300, 500)], 1..=1),
            (&[ICON, cell(308, 500)], 2..=2),
            (&[ICON, on_the_next_row], 22..=22),
        ]);

        assert_eq!(cursor, Some(on_the_next_row));
    }
}
