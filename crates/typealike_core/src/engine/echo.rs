//! Whether a field that shows its text only on the screen, as a terminal, shows the characters that
//! the user types. At the prompt for a password, a terminal does not show them. The platform cannot
//! tell it, so the looks at the block cursor tell it: the cursor moves with each character that
//! shows, and it stays in place at a hidden prompt.

use std::ops::RangeInclusive;

use crate::desktop::{ScreenRect, ScreenText};
use crate::screen;
use crate::suggestion_log::{LoggedText, MaskedChars};

use super::Engine;
use super::cursor_anchor::MAX_LOOKS_WITHOUT_CURSOR;
use super::drawn_terminal::{cells_between, is_moved_by};
use super::session::{FieldTextAccess, Session};

/// The typed characters between two looks that can prove that the cursor stays in place. A look
/// starts at a key that the app did not handle yet, so its capture can lack that key.
const CHARS_TO_NEXT_LOOK: usize = 2;
/// The most looks of a session that find the cursor and only search for the proof that the typed
/// characters show, after the first look that found it. Most sessions need one. The others are for a
/// slow program, such as a remote shell, which shows the characters late.
const MAX_ECHO_LOOKS: usize = 4;
/// The most cells that one character takes, as a Chinese character does.
const MAX_CELLS_PER_CHAR: i32 = 2;
/// The fewest typed characters on the input line of a read that prove that the field shows them.
const MIN_SHOWN_CHARS: usize = 2;
/// The signs at the end of a line that asks for an input, such as the prompt for a password.
const INPUT_REQUEST_ENDS: [char; 2] = [':', '：'];

/// The cursor that a look found in a field, and the characters that the user typed in the session
/// until the start and until the answer of the look.
#[derive(Debug, Clone)]
pub(super) struct SeenCursor {
    pub(super) block: ScreenRect,
    pub(super) field: ScreenRect,
    pub(super) typed: RangeInclusive<usize>,
}

/// What the looks and the reads of a session tell about the typed characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Verdict {
    /// No look tells it yet.
    #[default]
    Unknown,
    /// The cursor stayed in place while the user typed.
    Hidden,
    /// The cursor moved with the typed characters, or a read shows them.
    Shown,
}

/// The input line of the newest read of the screen in the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputLine {
    /// The line ends with one of [`INPUT_REQUEST_ENDS`], and can ask for a password.
    AsksForInput,
    /// Text comes right after the found block, so the block is a mark in a text and not the cursor
    /// at the end of an input line.
    GoesOnAfterBlock,
    Other,
}

/// The search of a session for the proof that its field shows the typed characters.
#[derive(Debug, Default)]
pub(super) struct Echo {
    verdict: Verdict,
    /// The oldest look with the cursor at the place of the newest one.
    cursor: Option<SeenCursor>,
    /// The number of looks that found the cursor again after the first one.
    looks: usize,
    /// The number of looks after the first one that found no cursor, because it blinked off.
    blank_looks: usize,
    is_newest_look_blank: bool,
    /// `None` until a read of the screen answers with text in the session.
    input_line: Option<InputLine>,
}

impl Echo {
    /// Notes a look, and the cursor that it found (`seen`). The cursor at the same place after two
    /// typed characters is at a hidden prompt. The cursor that moved to the right on its row, as
    /// far as the typed characters go, shows them. A cursor on another row tells nothing, because
    /// a program can write its prompt while the user types.
    pub(super) fn note_look(&mut self, seen: Option<SeenCursor>) {
        if self.verdict == Verdict::Shown {
            return;
        }
        self.is_newest_look_blank = seen.is_none();
        let is_first = self.cursor.is_none();
        let Some(now) = seen else {
            self.blank_looks += usize::from(!is_first);
            return;
        };
        self.looks += usize::from(!is_first);
        let cells = self
            .cursor
            .as_ref()
            .filter(|earlier| earlier.field == now.field)
            .and_then(|earlier| Some((earlier.block, cells_between(&earlier.typed, &now.typed)?)));
        match cells {
            Some((block, cells)) if block == now.block => {
                if *cells.start() >= 1 {
                    self.verdict = Verdict::Hidden;
                }
            }
            Some((block, cells)) if shows_typed(block, now.block, *cells.end()) => self.prove(),
            _ => self.cursor = Some(now),
        }
    }

    /// Notes that a proof of another kind shows the typed characters.
    pub(super) fn prove(&mut self) {
        self.verdict = Verdict::Shown;
    }

    /// Notes `screen`, the text of a read in the session, with `cursor`, the cursor of its look,
    /// and `typed`, the text that the user typed until the read started.
    pub(super) fn note_read(&mut self, screen: &ScreenText, cursor: Option<ScreenRect>, typed: &str) {
        let line = screen::input_line(screen, cursor).unwrap_or_default();
        let typed = typed.trim();
        let is_typed_shown =
            cursor.is_some() && typed.chars().count() >= MIN_SHOWN_CHARS && line.ends_with(typed);
        if is_typed_shown {
            self.prove();
        }
        self.input_line = Some(if asks_for_input(&line) {
            InputLine::AsksForInput
        } else if cursor.is_some_and(|cursor| screen::has_text_after(screen, cursor)) {
            InputLine::GoesOnAfterBlock
        } else {
            InputLine::Other
        });
    }

    /// Whether the session gives no suggestion: the field hides the typed characters, or the line
    /// before the cursor asks for an input and no look proved yet that the field shows them.
    fn withholds_suggestions(&self) -> bool {
        self.has_input_cursor()
            && match self.verdict {
                Verdict::Hidden => true,
                Verdict::Unknown => self.input_line == Some(InputLine::AsksForInput),
                Verdict::Shown => false,
            }
    }

    /// Whether a look found a cursor that can be the cursor of the input line.
    fn has_input_cursor(&self) -> bool {
        self.cursor.is_some() && self.input_line != Some(InputLine::GoesOnAfterBlock)
    }

    /// Whether the field can hide the typed characters, as far as the looks and the reads tell:
    /// the search has a cursor to follow or a line that asks for an input, and no proof.
    fn can_hide_typed(&self) -> bool {
        self.verdict != Verdict::Shown
            && (self.has_input_cursor() || self.input_line == Some(InputLine::AsksForInput))
    }

    fn is_proven(&self) -> bool {
        self.verdict == Verdict::Shown
    }

    /// The characters between the newest look and the next look that can prove whether the field
    /// shows the typed characters. The next character can already prove it when the session waits
    /// for the proof, or when the cursor blinked off at the newest look. `None` when the search ended
    /// or has no cursor to follow.
    pub(super) fn chars_to_next_look(&self) -> Option<usize> {
        let has_looks_left = self.looks < MAX_ECHO_LOOKS && self.blank_looks < MAX_LOOKS_WITHOUT_CURSOR;
        let is_searching = self.cursor.is_some() && self.verdict != Verdict::Shown && has_looks_left;
        let waits_for_proof = self.verdict == Verdict::Unknown && self.withholds_suggestions();
        is_searching.then_some(if waits_for_proof || self.is_newest_look_blank {
            1
        } else {
            CHARS_TO_NEXT_LOOK
        })
    }
}

/// Whether the cursor moved from `before` to `after` on its row as typed characters move it, by at
/// most the cells of `most_chars` characters.
fn shows_typed(before: ScreenRect, after: ScreenRect, most_chars: i32) -> bool {
    is_moved_by(before, after, 1..=most_chars.saturating_mul(MAX_CELLS_PER_CHAR))
}

/// Whether `line` ends with a sign that asks for an input. The signs after it that are no letters
/// and digits do not count, such as an icon, or the cursor as text recognition reads it.
fn asks_for_input(line: &str) -> bool {
    let is_after_request =
        |character: char| !character.is_alphanumeric() && !INPUT_REQUEST_ENDS.contains(&character);
    line.trim_end_matches(is_after_request)
        .ends_with(INPUT_REQUEST_ENDS)
}

impl Session {
    /// Whether the session gives no suggestion, because its field does not show the typed text, or
    /// because it is in a window in which the looks found no place for a ghost text
    /// ([`super::cursor_anchor::CursorLooks::is_search_over`]).
    pub(super) fn withholds_suggestions(&self) -> bool {
        if self.field.is_unproven_window() {
            return self.cursor_looks.is_search_over();
        }
        self.field.text == FieldTextAccess::OnlyOnScreen && self.echo().withholds_suggestions()
    }

    /// Whether the field can hide the typed text, as far as its looks and its reads tell.
    pub(super) fn can_hide_typed_text(&self) -> bool {
        self.field.text == FieldTextAccess::OnlyOnScreen && self.echo().can_hide_typed()
    }

    /// How a record of the suggestion log holds the text of the session: masked until a proof. A
    /// cursor that blinked off or a bar cursor can be at a hidden prompt, so no found cursor is no
    /// proof.
    pub(super) fn logged_text(&self) -> LoggedText {
        if self.needs_proof() {
            LoggedText::Masked
        } else {
            LoggedText::Plain
        }
    }

    /// Whether no look and no read proved yet that the field shows the typed text, or that the window
    /// without a field shows a terminal.
    fn needs_proof(&self) -> bool {
        self.field.is_unproven_window()
            || self.field.text == FieldTextAccess::OnlyOnScreen && !self.echo().is_proven()
    }

    /// The end of a prompt that a record of the suggestion log masks, when the prompt ends with
    /// `text`, the text of the session.
    pub(super) fn masked_chars(&self, text: &str) -> MaskedChars {
        match self.logged_text() {
            LoggedText::Plain => MaskedChars::default(),
            LoggedText::Masked => MaskedChars(text.chars().count()),
        }
    }

    fn echo(&self) -> &Echo {
        self.cursor_looks.echo()
    }
}

impl Engine {
    /// Whether the session gives no suggestion now ([`Session::withholds_suggestions`]).
    pub(crate) fn withholds_suggestions(&self) -> bool {
        self.session.as_ref().is_some_and(Session::withholds_suggestions)
    }

    /// How a record of the suggestion log holds the text of the session ([`Session::logged_text`]),
    /// masked without a session.
    pub(crate) fn logged_text(&self) -> LoggedText {
        self.session
            .as_ref()
            .map_or(LoggedText::Masked, Session::logged_text)
    }

    /// Whether the session needs a look for a proof also without a ghost text: for a terminal in a
    /// window without a field, or for a field that shows the typed characters.
    pub(crate) fn needs_proof(&self) -> bool {
        self.session.as_ref().is_some_and(Session::needs_proof)
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::*;
    use crate::desktop::{Confidence, ScreenLine};

    const FIELD: ScreenRect = rect(0, 30, 1500, 900);
    const MOVED_FIELD: ScreenRect = rect(0, 60, 1500, 930);
    const CELL: i32 = 9;

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The cell in `column` on `row` of the terminal.
    const fn cell(column: i32, row: i32) -> ScreenRect {
        rect(
            20 + CELL * column,
            100 + 18 * row,
            29 + CELL * column,
            118 + 18 * row,
        )
    }

    fn seen(field: ScreenRect, block: ScreenRect, typed: RangeInclusive<usize>) -> SeenCursor {
        SeenCursor { block, field, typed }
    }

    /// The verdict after the looks `earlier` and `now` in one field, each with its cursor and the
    /// characters typed until its start and its answer.
    fn verdict_after(
        earlier: (ScreenRect, RangeInclusive<usize>),
        now: (ScreenRect, RangeInclusive<usize>),
    ) -> Verdict {
        let mut echo = Echo::default();
        for (block, typed) in [earlier, now] {
            echo.note_look(Some(seen(FIELD, block, typed)));
        }
        echo.verdict
    }

    /// A screen with `line` from the first column of the row 5, and a line above it.
    fn screen_with(line: &str) -> ScreenText {
        let columns = i32::try_from(line.chars().count()).expect("a short line");
        let screen_line = |text: &str, row: i32, columns: i32| ScreenLine {
            text: text.to_owned(),
            confidence: Confidence::CERTAIN,
            frame: rect(
                cell(0, row).left,
                cell(0, row).top,
                cell(columns, row).left,
                cell(0, row).bottom,
            ),
        };
        ScreenText {
            lines: vec![
                screen_line("Harbor report:", 4, 14),
                screen_line(line, 5, columns),
            ],
            caret: None,
            field: FIELD,
        }
    }

    #[test]
    fn cursor_in_place_is_at_a_hidden_prompt_only_when_the_capture_must_show_a_new_character() {
        let typed_at_the_second_look = [2..=2, 3..=3, 3..=5];

        let verdicts =
            typed_at_the_second_look.map(|typed| verdict_after((cell(20, 5), 1..=1), (cell(20, 5), typed)));

        assert_eq!(verdicts, [Verdict::Unknown, Verdict::Hidden, Verdict::Hidden]);
    }

    #[test]
    fn deleted_characters_do_not_make_a_hidden_prompt() {
        let verdict = verdict_after((cell(20, 5), 6..=6), (cell(20, 5), 4..=4));

        assert_eq!(verdict, Verdict::Unknown);
    }

    #[test]
    fn looks_at_each_character_find_the_hidden_prompt_together() {
        let mut echo = Echo::default();

        for typed in 1..=3 {
            echo.note_look(Some(seen(FIELD, cell(20, 5), typed..=typed)));
        }

        assert_eq!(echo.verdict, Verdict::Hidden);
    }

    #[test]
    fn only_a_move_to_the_right_as_far_as_the_typed_characters_shows_them() {
        let after_two_characters = [cell(21, 5), cell(24, 5), cell(40, 5), cell(18, 5), cell(3, 6)];

        let verdicts = after_two_characters.map(|after| verdict_after((cell(20, 5), 1..=1), (after, 3..=3)));

        assert_eq!(
            verdicts,
            [
                Verdict::Shown,
                Verdict::Shown,
                Verdict::Unknown,
                Verdict::Unknown,
                Verdict::Unknown
            ]
        );
    }

    #[test]
    fn prompt_that_comes_while_the_user_types_is_hidden_after_two_characters_on_its_row() {
        let mut echo = Echo::default();
        let looks = [(cell(30, 4), 1..=1), (cell(20, 5), 3..=3), (cell(20, 5), 5..=5)];

        let verdicts = looks.map(|(block, typed)| {
            echo.note_look(Some(seen(FIELD, block, typed)));
            echo.verdict
        });

        assert_eq!(verdicts, [Verdict::Unknown, Verdict::Unknown, Verdict::Hidden]);
    }

    #[test]
    fn looks_in_a_field_that_moved_prove_nothing() {
        let mut echo = Echo::default();
        echo.note_look(Some(seen(FIELD, cell(20, 5), 1..=1)));

        echo.note_look(Some(seen(MOVED_FIELD, cell(20, 5), 4..=4)));

        assert_eq!(echo.verdict, Verdict::Unknown);
    }

    #[test]
    fn search_ends_after_four_looks_that_find_the_cursor_or_ten_that_do_not() {
        let next_looks = |cursor: Option<SeenCursor>| {
            let mut echo = Echo::default();
            echo.note_look(Some(seen(FIELD, cell(20, 5), 1..=1)));
            iter::from_fn(|| {
                let chars = echo.chars_to_next_look();
                echo.note_look(cursor.clone());
                chars
            })
            .collect::<Vec<_>>()
        };

        let in_place = next_looks(Some(seen(FIELD, cell(20, 5), 1..=1)));
        let blinked_off = next_looks(None);

        assert_eq!(in_place, [2; 4]);
        assert_eq!(blinked_off, [2, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
    }

    #[test]
    fn field_without_a_cursor_starts_no_search() {
        let mut echo = Echo::default();

        echo.note_look(None);

        assert_eq!(echo.chars_to_next_look(), None);
    }

    #[test]
    fn mark_with_text_after_it_is_no_cursor_of_a_hidden_prompt() {
        let mut echo = Echo::default();
        let mark = cell(2, 5);
        echo.note_look(Some(seen(FIELD, mark, 1..=1)));
        echo.note_read(&screen_with("ab harbor crane"), Some(mark), "m");

        echo.note_look(Some(seen(FIELD, mark, 4..=4)));

        assert!(!echo.withholds_suggestions());
    }

    #[test]
    fn read_with_the_typed_characters_before_the_cursor_shows_them() {
        let lines = [
            ("$ git", "git"),
            ("Name: git", "git "),
            ("Password:", "git"),
            ("$ g", "g"),
        ];

        let verdicts = lines.map(|(line, typed)| {
            let mut echo = Echo::default();
            let cursor = cell(i32::try_from(line.chars().count()).expect("a short line"), 5);
            echo.note_read(&screen_with(line), Some(cursor), typed);
            echo.verdict
        });

        assert_eq!(
            verdicts,
            [Verdict::Shown, Verdict::Shown, Verdict::Unknown, Verdict::Unknown]
        );
    }

    #[test]
    fn line_asks_for_an_input_when_it_ends_with_a_colon_before_other_signs() {
        let lines = [
            "Password:",
            "密码：",
            "Password: 🔑",
            "Password: █",
            "Name: Mia",
            "$",
            "",
        ];

        assert_eq!(
            lines.map(asks_for_input),
            [true, true, true, true, false, false, false]
        );
    }
}
