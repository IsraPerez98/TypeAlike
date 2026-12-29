//! The text near the caret on the screen, as the prompt shows it: the lines of its scope, without
//! noise and without the times of chat headers and messages, the nearest lines first, up to a
//! budget of tokens, above and below the caret.

mod conversation;

pub(crate) use conversation::ConversationLines;

use std::collections::{BTreeMap, HashSet};
use std::fmt;

use crate::desktop::{Confidence, FieldText, ReadArea, ScreenLine, ScreenRect, ScreenText, Surroundings};
use crate::excerpt::{
    estimated_tokens, first_tokens, from_word, icons_as_spaces, last_tokens, one_line, start_at_word,
};
use crate::inference::TokenCount;
use crate::place::Format;

/// The lowest confidence of a recognized line that is not noise. Vision gives 30% to its guesses.
const MIN_CONFIDENCE: Confidence = Confidence(40);
/// The most signs in a line that is not noise, in percent of its characters.
const MAX_SIGN_PERCENT: usize = 20;
/// The fewest characters of a line that repeats a part of a line of the field. A shorter line,
/// such as "Yes", is often a reply that the field only quotes.
const MIN_REPEATED_PART_CHARS: usize = 20;
/// The signs that plain text has often, which do not count as signs of noise.
const PLAIN_PUNCTUATION: [char; 15] = [
    '.', ',', ';', ':', '!', '?', '\'', '’', '"', '“', '”', '(', ')', '-', '…',
];
/// The most words of the name in a chat header, as in "Laura Méndez 11:02". A short message with
/// a time at its end, such as "mañana 9:00", has the same form and also loses its time.
const MAX_HEADER_NAME_WORDS: usize = 2;
/// The words after a time that give the half of the day.
const HALVES_OF_DAY: [&str; 2] = ["am", "pm"];
/// The most characters of the check marks of a sent or read message as text recognition reads
/// them after its time, as "V/" or "VV".
const MAX_CHECK_MARK_CHARS: usize = 2;
/// The first of the symbols of Unicode that a message can end with, such as "☀", "❤" or the emoji
/// from U+1F000 on. Text recognition does not read check marks as such symbols.
const FIRST_MESSAGE_SYMBOL: char = '\u{2600}';
/// The words of a day before the time of a chat header, as in "`chips_dev` — Today at 21:03".
const DAY_WORDS: [&str; 4] = ["today", "yesterday", "hoy", "ayer"];
/// The words between a day word and its time, as in "Today at 21:03" or "Hoy a las 21:03".
const DAY_TIME_JOINS: [&str; 4] = ["at", "a", "las", "la"];
/// The fewest words with a letter in the lines of a read of the accessibility tree that the prompt
/// can keep, for a read without an OCR. The tree of an app that draws its text itself, such as the
/// editor of VS Code, often gives only the labels of the app.
const MIN_TREE_WORDS: usize = 40;
/// The tokens that the lines of the last prompt in a chat can use above the budget, in percent of
/// the budget. Thus new messages do not change the start of the prompt at each read.
const KEPT_LINES_SLACK_PERCENT: u32 = 25;
/// The sign between the part of a line that the prompt keeps and the part that does not fit, so
/// that the model reads the part as a part.
const CUT_MARK: &str = "…";
/// The most cells between the end of the typed line of a terminal and its block cursor. Before the
/// terminal writes a key back, the cursor is one space after the prompt mark.
const MAX_TYPED_LINE_GAP_IN_CELLS: i32 = 2;
/// The least space between the end of the typed line of a terminal and its block cursor that is a
/// space after the text, in percent of a cell. The frame of a line without a space at its end stops
/// at most about a third of a cell before the cursor, also after a narrow sign such as a period.
const MIN_END_SPACE_PERCENT_OF_CELL: i32 = 50;

/// What the prompt knows of the text of the focused field, for the lines of the screen.
#[derive(Debug, Clone, Copy)]
pub(crate) enum FieldContent<'text> {
    /// The platform reads the text of the field, if the field has text.
    Read(Option<&'text FieldText>),
    /// The field hides its text from the platform, so its lines on the screen are its text, such as
    /// the line of the caret in the editor of VS Code, or the screen of a terminal without a caret.
    Hidden {
        /// The text that the user typed before the caret, which a line of the field can show again.
        typed: &'text str,
    },
}

impl<'text> FieldContent<'text> {
    /// Returns what the prompt knows of the text of the field of `surroundings`, where the user
    /// typed `typed` before the caret.
    pub(crate) fn of(surroundings: &'text Surroundings, typed: &'text str) -> Self {
        if surroundings.hides_field_text() {
            Self::Hidden { typed }
        } else {
            Self::Read(surroundings.field_text.as_ref())
        }
    }

    fn text(self) -> Option<&'text FieldText> {
        match self {
            Self::Read(text) => text,
            Self::Hidden { .. } => None,
        }
    }

    /// Whether a line at `frame`, inside `field` on the screen, holds text of the field.
    fn holds(self, frame: ScreenRect, field: ScreenRect) -> bool {
        matches!(self, Self::Hidden { .. }) && is_inside(frame, field)
    }

    /// Whether the line `text` at `frame`, inside `field` on the screen, shows a part of the typed
    /// text of a field that hides its text. The signs at its start, such as the prompt mark of a
    /// terminal, do not count.
    fn shows_typed_text(self, text: &str, frame: ScreenRect, field: ScreenRect) -> bool {
        let Self::Hidden { typed } = self else {
            return false;
        };
        let words = without_prompt_mark(text).trim_end();
        !words.is_empty() && is_inside(frame, field) && one_line(typed).contains(words)
    }

    /// Whether the line `text` at `frame` looks like noise. In a field that hides its text, the
    /// signs at the start of a line are the prompt mark of a terminal, so a short command after it,
    /// such as "❯ ls", is no noise.
    fn shows_noise(self, text: &str, frame: ScreenRect, field: ScreenRect) -> bool {
        if !self.holds(frame, field) {
            return is_noise(text);
        }
        let words = without_prompt_mark(text);
        words.is_empty() || is_noise(words)
    }

    /// Returns the frame of the last line of `screen` that shows the typed text of a field that
    /// hides its text, which is the line of the caret when the platform does not know the caret.
    fn typed_line(self, screen: &ScreenText) -> Option<ScreenRect> {
        screen
            .lines
            .iter()
            .filter(|line| self.shows_typed_text(&one_line(&line.text), line.frame, screen.field))
            .map(|line| line.frame)
            .max_by_key(|frame| (frame.top, frame.left))
    }
}

/// A line of text that the prompt can show.
struct Candidate {
    text: String,
    frame: ScreenRect,
    /// Whether the line is the header of a chat message. Its text is then the name in the header.
    is_header: bool,
}

/// The lines of the screen that the prompt shows, each side of the caret in reading order. `Debug`
/// shows only the number of lines, so logs never hold the text on the screen.
#[derive(Default, PartialEq, Eq)]
pub(crate) struct NearbyLines {
    /// The lines whose middle is above the middle of the caret, such as the messages of a chat.
    pub(crate) above: Vec<String>,
    /// The other lines, such as the quote of an email below a reply.
    pub(crate) below: Vec<String>,
}

impl fmt::Debug for NearbyLines {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NearbyLines")
            .field("above", &self.above.len())
            .field("below", &self.below.len())
            .finish()
    }
}

/// How far a line is from the caret. Lines beside the field, such as side panels, rank after all
/// lines above and below it: they are often near the caret, but they are seldom a part of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Distance {
    is_beside_field: bool,
    vertical_gap: u32,
}

/// The lines of the screen that the prompt can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineScope {
    /// All the lines of the window, because a panel beside a form or a document, such as its help,
    /// can tell what the field needs.
    Window,
    /// The lines in the column of the field. Beside the column, a chat or an email app shows the
    /// list of the other conversations, which is not a part of the conversation in the field.
    Column,
}

impl LineScope {
    /// Returns the scope of the field in `surroundings`: its column in a chat or an email app, else
    /// the window.
    pub(crate) fn of(surroundings: &Surroundings) -> Self {
        match Format::of(surroundings) {
            Some(Format::Chat | Format::Email) => Self::Column,
            Some(Format::Document | Format::WebPage) | None => Self::Window,
        }
    }

    /// Returns the lines of `screen` in the scope. A field without width has no column, so all
    /// its lines are in the scope.
    pub(crate) fn lines(self, screen: &ScreenText) -> impl Iterator<Item = &ScreenLine> {
        let column = match self {
            Self::Window => None,
            Self::Column => Column::of(screen),
        };
        screen
            .lines
            .iter()
            .filter(move |line| column.is_none_or(|column| column.holds(line.frame)))
    }
}

/// Returns `screen` without the lines wholly left or right of the pane of its field, for a field
/// that shows its text only on the screen, as a terminal. In Herdr, that field is the whole window,
/// with a sidebar and other panes beside the terminal. The pane is the column of `cursor`, the
/// block cursor of the terminal ([`Column::of_cursor`]), when a line of the field is wholly left
/// of that column: then the field holds more than the pane. Else it is the column of the field,
/// which in Ghostty is the focused pane of a split. A terminal starts its lines at its left edge,
/// and the text at its right, such as the status of a shell prompt, stays.
pub(crate) fn in_field_pane(mut screen: ScreenText, cursor: Option<ScreenRect>) -> ScreenText {
    let Some(field) = Column::of_frame(screen.field) else {
        return screen;
    };
    let pane = cursor
        .filter(|cursor| field.holds(*cursor))
        .map(|cursor| Column::of_cursor(&screen.lines, cursor, field))
        .filter(|pane| {
            screen
                .lines
                .iter()
                .any(|line| field.holds(line.frame) && line.frame.right <= pane.left)
        })
        .unwrap_or(field);
    screen.lines.retain(|line| pane.holds(line.frame));
    screen
}

/// Returns the typed line of `cursor`, the block cursor of a terminal: the line on its row that
/// ends nearest to it, at most [`MAX_TYPED_LINE_GAP_IN_CELLS`] cells before it.
fn typed_line_of(lines: &[ScreenLine], cursor: ScreenRect) -> Option<&ScreenLine> {
    let max_gap = (cursor.right - cursor.left).saturating_mul(MAX_TYPED_LINE_GAP_IN_CELLS);
    lines
        .iter()
        .filter(|line| is_on_the_row_of(line.frame, cursor) && line.frame.left < cursor.left)
        .filter(|line| cursor.left - line.frame.right <= max_gap)
        .max_by_key(|line| line.frame.right)
}

/// Returns the text of the input line of a terminal: the typed line of `cursor`
/// ([`typed_line_of`]), else, without a cursor, the lowest line of `screen`.
pub(crate) fn input_line(screen: &ScreenText, cursor: Option<ScreenRect>) -> Option<String> {
    let line = match cursor {
        Some(cursor) => typed_line_of(&screen.lines, cursor),
        None => screen.lines.iter().max_by_key(|line| line.frame.bottom),
    };
    line.map(|line| plain_text(&line.text))
}

/// Whether text comes right after `block` on its row, at most [`MAX_TYPED_LINE_GAP_IN_CELLS`] cells
/// after it. Nothing comes after the cursor at the end of an input line.
pub(crate) fn has_text_after(screen: &ScreenText, block: ScreenRect) -> bool {
    let cell = block.right - block.left;
    let farthest_start = block
        .right
        .saturating_add(cell.saturating_mul(MAX_TYPED_LINE_GAP_IN_CELLS));
    screen.lines.iter().any(|line| {
        is_on_the_row_of(line.frame, block)
            && line.frame.left <= farthest_start
            && line.frame.right > block.right.saturating_add(cell / 2)
    })
}

/// Why a session in a field that shows its text only on the screen took no text from its input
/// line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoInputLineText {
    /// The read of the screen ran before the session started, so it can show the input line of the
    /// session before.
    EarlierRead,
    /// The look of the read found no block cursor.
    NoCursor,
    /// No line ends right before the cursor on its row.
    NoLine,
    /// Text recognition is not sure of the line.
    UnsureText,
    /// The line goes on past the middle of the cursor: the cursor is on a letter, as on the
    /// placeholder of an empty input.
    CursorOnText,
    /// The line does not start with a prompt mark, as a shell prompt with the name of the user, or
    /// the second row of a long input.
    NoPromptMark,
    /// The line holds only its prompt mark.
    OnlyPromptMark,
}

/// Returns the text before `cursor`, the block cursor of a field that shows its text only on the
/// screen, as `screen` shows it: the typed line of the cursor ([`typed_line_of`]) after the words
/// at its start that hold no letter or digit, such as the prompt mark of a terminal. Text
/// recognition gives no space at the end of a line, so the text ends with a space when the line
/// ends at least [`MIN_END_SPACE_PERCENT_OF_CELL`] of a cell before the cursor. Fails when that
/// line is missing, uncertain, without such a mark or without text after it, or when it goes on
/// past the middle of the cursor.
pub(crate) fn text_before_cursor(screen: &ScreenText, cursor: ScreenRect) -> Result<String, NoInputLineText> {
    let line = typed_line_of(&screen.lines, cursor).ok_or(NoInputLineText::NoLine)?;
    if line.confidence < MIN_CONFIDENCE {
        return Err(NoInputLineText::UnsureText);
    }
    if line.frame.right > cursor.left.midpoint(cursor.right) {
        return Err(NoInputLineText::CursorOnText);
    }
    let text = plain_text(&line.text);
    let words = after_prompt_marks(&text).ok_or(NoInputLineText::NoPromptMark)?;
    if words.is_empty() {
        return Err(NoInputLineText::OnlyPromptMark);
    }
    let free_space = cursor.left - line.frame.right;
    let cell = cursor.right - cursor.left;
    let has_end_space = free_space.saturating_mul(100) >= cell.saturating_mul(MIN_END_SPACE_PERCENT_OF_CELL);
    Ok(if has_end_space {
        format!("{words} ")
    } else {
        words.to_owned()
    })
}

/// Returns the text after the words at the start of `text` that hold no letter or digit, as "❯" or
/// "$". `None` when `text` does not start with such a word.
fn after_prompt_marks(text: &str) -> Option<&str> {
    let is_prompt_mark = |word: &str| !word.chars().any(char::is_alphanumeric);
    let mut rest = text.trim_start();
    if !rest.split_whitespace().next().is_some_and(is_prompt_mark) {
        return None;
    }
    while let Some(word) = rest.split_whitespace().next().filter(|word| is_prompt_mark(word)) {
        rest = rest[word.len()..].trim_start();
    }
    Some(rest)
}

/// Returns the part of the window that a read of the tree or an OCR keeps for the field of
/// `surroundings`. A browser shows its tabs, its address bar and its bookmarks around the page, so
/// a read keeps the content of the field there, and also outside of a chat or an email app. In a chat or an email app, the
/// name in the header of a chat or the address of an email can be outside of that content. A
/// field that shows its text only on the screen, as a terminal, holds all of its text, so the OCR
/// reads only the field. Text recognition joins the rows of two panes of a split into one line.
pub(crate) fn read_area(surroundings: &Surroundings) -> ReadArea {
    let is_browser = Format::of_place(surroundings.app_id.as_deref(), None) == Some(Format::WebPage);
    if surroundings.shows_text_only_on_screen {
        ReadArea::Field
    } else if is_browser || LineScope::of(surroundings) == LineScope::Window {
        ReadArea::Content
    } else {
        ReadArea::Window
    }
}

/// The span from left to right of the field and of the lines that reach into that span, such as
/// the messages of a chat that start left of its input box. A line wholly left or right of the
/// column is beside the field, such as a sidebar or the list of the other chats.
#[derive(Clone, Copy)]
struct Column {
    left: i32,
    right: i32,
}

impl Column {
    /// Returns the column of the field of `screen`, or `None` when the field has no width.
    fn of(screen: &ScreenText) -> Option<Self> {
        let field = Self::of_frame(screen.field)?;
        Some(field.with_reaching(&screen.lines))
    }

    /// Returns the span of `frame` from left to right, or `None` when it has no width.
    fn of_frame(frame: ScreenRect) -> Option<Self> {
        (frame.left < frame.right).then_some(Self {
            left: frame.left,
            right: frame.right,
        })
    }

    /// Returns the column of the pane of `cursor` in `field`: the span from the start of the line
    /// before the cursor on its row to the cursor, with the `lines` that reach into that span, as
    /// far as `field` goes. The line before the cursor is the typed line, so that a cursor far
    /// right of the other lines of its pane still gets them.
    fn of_cursor(lines: &[ScreenLine], cursor: ScreenRect, field: Self) -> Self {
        let typed_line_left = typed_line_of(lines, cursor).map_or(cursor.left, |line| line.frame.left);
        let typed_span = Self {
            left: typed_line_left,
            right: cursor.right,
        };
        let pane = typed_span.with_reaching(lines);
        Self {
            left: pane.left.max(field.left),
            right: pane.right.min(field.right),
        }
    }

    /// Returns this column with each of `lines` that reaches into it.
    fn with_reaching(self, lines: &[ScreenLine]) -> Self {
        lines
            .iter()
            .filter(|line| self.holds(line.frame))
            .fold(self, |column, line| Self {
                left: column.left.min(line.frame.left),
                right: column.right.max(line.frame.right),
            })
    }

    /// Whether a part of `frame` is in the column.
    fn holds(self, frame: ScreenRect) -> bool {
        frame.left < self.right && self.left < frame.right
    }
}

/// Returns the text of the lines of `screen` in `scope` that the prompt shows, above and below the
/// caret: the nearest lines to the caret that fit in `budget`, without the noise and the lines that
/// repeat the text of `field`. Of the first line that does not fit, the part nearest to the caret
/// that fits stays, after or before a [`CUT_MARK`]. The lines of a field that hides its text count
/// as above the caret.
pub(crate) fn nearby_lines(
    screen: &ScreenText,
    field: FieldContent<'_>,
    budget: TokenCount,
    scope: LineScope,
) -> NearbyLines {
    let lines = in_reading_order(screen, field, candidates(screen, field, scope));
    let nearest = within_budget(screen, field, &lines, budget);
    split_at_caret(screen, field, &lines, nearest)
}

/// Returns the text of the lines of `screen` in the column of the field that the prompt shows,
/// after a prompt in the same field that showed `shown_above`. These lines stay first while they
/// are still on the screen in the same order, and the lines of [`nearby_lines`] after them follow.
/// Thus a new chat message does not change the start of the prompt. The lines of
/// [`nearby_lines`] come again when these lines need more than [`KEPT_LINES_SLACK_PERCENT`] above
/// `budget`. They also come again when these lines leave out a whole line of [`nearby_lines`].
pub(crate) fn nearby_lines_from(
    shown_above: &[String],
    screen: &ScreenText,
    field: FieldContent<'_>,
    budget: TokenCount,
) -> NearbyLines {
    let lines = in_reading_order(screen, field, candidates(screen, field, LineScope::Column));
    let nearest = within_budget(screen, field, &lines, budget);
    let kept = shown_and_newer(shown_above, &lines, &nearest)
        .filter(|kept| tokens_of(kept) <= with_slack(budget))
        .filter(|kept| keeps_whole_lines_of(kept, &nearest, &lines))
        .unwrap_or(nearest);
    split_at_caret(screen, field, &lines, kept)
}

/// Returns the text of the lines of `screen` in the column of the field above the caret, in
/// reading order, without the chat headers, the noise and the lines that repeat the text of
/// `field`: the messages above the input box of a chat.
pub(crate) fn message_lines_above(screen: &ScreenText, field: FieldContent<'_>) -> Vec<String> {
    let caret = caret_of(screen, field);
    let mut messages = candidates(screen, field, LineScope::Column)
        .into_iter()
        .filter(|candidate| !candidate.is_header && is_above(candidate.frame, caret))
        .collect::<Vec<_>>();
    messages.sort_by_key(|candidate| (candidate.frame.top, candidate.frame.left));
    messages.into_iter().map(|candidate| candidate.text).collect()
}

/// Whether the lines of `screen` that the prompt can keep for the field of `surroundings` hold at
/// least [`MIN_TREE_WORDS`] words with a letter. A field that hides its text needs the lines of an
/// OCR, which hold its text.
pub(crate) fn has_enough_words(screen: &ScreenText, surroundings: &Surroundings) -> bool {
    !surroundings.hides_field_text()
        && has_enough_candidate_words(
            screen,
            FieldContent::of(surroundings, ""),
            LineScope::of(surroundings),
        )
}

/// Whether the lines of `screen`, a read of the window of an app that does not have the focus,
/// that the prompt can keep hold at least [`MIN_TREE_WORDS`] words with a letter. The lines of the
/// field of that window count, because the prompt keeps them.
pub(crate) fn has_enough_window_words(screen: &ScreenText) -> bool {
    has_enough_candidate_words(screen, FieldContent::Hidden { typed: "" }, LineScope::Window)
}

/// Whether the lines of `screen` in `scope` that the prompt can keep for a field with `field`
/// hold at least [`MIN_TREE_WORDS`] words with a letter.
fn has_enough_candidate_words(screen: &ScreenText, field: FieldContent<'_>, scope: LineScope) -> bool {
    let candidates = candidates(screen, field, scope);
    let words = candidates
        .iter()
        .flat_map(|candidate| candidate.text.split_whitespace())
        .filter(|word| word.chars().any(char::is_alphabetic));
    words.take(MIN_TREE_WORDS).count() == MIN_TREE_WORDS
}

/// Returns the lines of `screen` in `scope` that the prompt can show: without the noise, the lines
/// inside a field that gives its text, the lines that repeat the text of `field`, the lines without
/// a letter beside the field, such as line numbers, and the second copy of a line with the same
/// text and frame, which the tree of an Electron app gives. A chat header gives only its name.
fn candidates(screen: &ScreenText, field: FieldContent<'_>, scope: LineScope) -> Vec<Candidate> {
    let field_lines = FieldLines::of(field.text());
    let mut seen = HashSet::new();
    let lines = scope
        .lines(screen)
        .filter(|line| seen.insert((line.text.as_str(), line.frame)))
        .filter(|line| line.confidence >= MIN_CONFIDENCE)
        .filter(|line| field.holds(line.frame, screen.field) || !is_inside(line.frame, screen.field))
        .filter(|line| !is_beside(line.frame, screen.field) || line.text.chars().any(char::is_alphabetic))
        .filter(|line| !is_mostly_icons(&line.text))
        .collect::<Vec<_>>();
    let message_times = MessageTimes::of(&lines, scope);
    lines
        .into_iter()
        .map(|line| {
            let text = plain_text(&line.text);
            match header_name(&text) {
                Some(name) => Candidate {
                    text: name,
                    frame: line.frame,
                    is_header: true,
                },
                None => Candidate {
                    text: message_times.without_time_of_message(text, line.frame),
                    frame: line.frame,
                    is_header: false,
                },
            }
        })
        .filter(|candidate| {
            !candidate.text.is_empty()
                && !field.shows_noise(&candidate.text, candidate.frame, screen.field)
                && !field_lines.repeats(&candidate.text)
                && !field.shows_typed_text(&candidate.text, candidate.frame, screen.field)
        })
        .collect()
}

/// Whether `screen` tells the row of the caret: it has the caret, the field gives its text, a line
/// shows the typed text of a field that hides its text, or that field holds at most one line. Else
/// all the lines of the field, such as the status line of a terminal, count as above the caret.
pub(crate) fn knows_caret_row(screen: &ScreenText, field: FieldContent<'_>) -> bool {
    let field_lines = screen
        .lines
        .iter()
        .filter(|line| field.holds(line.frame, screen.field));
    screen.caret.is_some() || field.typed_line(screen).is_some() || field_lines.take(2).count() < 2
}

/// Returns the caret of `screen`, else the line that shows the typed text of a field that hides
/// its text, else the frame of the field.
fn caret_of(screen: &ScreenText, field: FieldContent<'_>) -> ScreenRect {
    screen
        .caret
        .or_else(|| field.typed_line(screen))
        .unwrap_or(screen.field)
}

/// Whether the middle of `line` is above the middle of `caret`.
fn is_above(line: ScreenRect, caret: ScreenRect) -> bool {
    line.top.midpoint(line.bottom) < caret.top.midpoint(caret.bottom)
}

/// Whether the middle of `line` is below the row of `caret`.
fn is_below_row(line: ScreenRect, caret: ScreenRect) -> bool {
    line.top.midpoint(line.bottom) >= caret.bottom
}

/// Returns `lines` from top to bottom, then from left to right, then the nearest to the caret of
/// `screen` first. The lines of a field that hides its text come after the other lines, so that
/// they lead to the caret, also when a panel beside the field has lines nearer to the caret row.
fn in_reading_order(
    screen: &ScreenText,
    field: FieldContent<'_>,
    mut lines: Vec<Candidate>,
) -> Vec<Candidate> {
    let caret = caret_of(screen, field);
    lines.sort_by_key(|line| {
        (
            field.holds(line.frame, screen.field),
            line.frame.top,
            line.frame.left,
            distance(line.frame, caret, screen.field),
        )
    });
    lines
}

/// Returns the positions of `lines`, the nearest to the caret of `screen` first. Lines at the same
/// distance keep their order.
fn by_distance(screen: &ScreenText, field: FieldContent<'_>, lines: &[Candidate]) -> Vec<usize> {
    let caret = caret_of(screen, field);
    let mut ranked = (0..lines.len()).collect::<Vec<_>>();
    ranked.sort_by_key(|&position| distance(lines[position].frame, caret, screen.field));
    ranked
}

/// Returns the text that the prompt shows of the nearest `lines` to the caret of `screen` that fit
/// in `budget`, by their positions: each whole line up to the first line that does not fit, then
/// the part of that line that fits ([`nearest_part`]).
fn within_budget(
    screen: &ScreenText,
    field: FieldContent<'_>,
    lines: &[Candidate],
    budget: TokenCount,
) -> BTreeMap<usize, String> {
    let ranked = by_distance(screen, field, lines);
    let mut left = budget.0;
    let whole_count = ranked
        .iter()
        .map_while(|&position| {
            left = left.checked_sub(estimated_tokens(&lines[position].text).0)?;
            Some(position)
        })
        .count();
    let caret = caret_of(screen, field);
    let whole = ranked[..whole_count]
        .iter()
        .map(|&position| (position, lines[position].text.clone()));
    let part = ranked.get(whole_count).and_then(|&position| {
        let side = side_of(screen, field, caret, lines[position].frame);
        nearest_part(&lines[position].text, side, TokenCount(left)).map(|part| (position, part))
    });
    whole.chain(part).collect()
}

/// The side of the caret where the prompt shows a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Above,
    Below,
}

/// Returns the side of `caret` where the prompt shows the line at `frame` of `screen`. The lines of
/// a field that hides its text count as above the caret, also on the row of the caret, but the
/// lines of the field below that row are below the caret.
fn side_of(screen: &ScreenText, field: FieldContent<'_>, caret: ScreenRect, frame: ScreenRect) -> Side {
    if is_above(frame, caret) || (field.holds(frame, screen.field) && !is_below_row(frame, caret)) {
        Side::Above
    } else {
        Side::Below
    }
}

/// Returns the part of `text` nearest to the caret that fits in `budget` with the [`CUT_MARK`],
/// from a whole word: the end of a line above the caret, the start of a line below it. `None` when
/// no whole word fits.
fn nearest_part(text: &str, side: Side, budget: TokenCount) -> Option<String> {
    let mark_tokens = estimated_tokens(&format!("{CUT_MARK} ")).0;
    let room = TokenCount(budget.0.checked_sub(mark_tokens)?);
    let part = match side {
        Side::Above => from_word(text, last_tokens(text, room)),
        Side::Below => start_at_word(text, first_tokens(text, room)),
    };
    (!part.is_empty()).then(|| match side {
        Side::Above => format!("{CUT_MARK} {part}"),
        Side::Below => format!("{part} {CUT_MARK}"),
    })
}

/// Returns the text of the `lines` that show `shown` again in the same order, by their positions,
/// and of the `nearest` lines after them. Each line of `shown` takes the last line that it shows
/// ([`shows_line`]) before the line that `shown` has after it. `None` when `shown` is empty or a
/// line of it is not in `lines`.
fn shown_and_newer(
    shown: &[String],
    lines: &[Candidate],
    nearest: &BTreeMap<usize, String>,
) -> Option<BTreeMap<usize, String>> {
    let mut end = lines.len();
    let shown_again = shown
        .iter()
        .rev()
        .map(|text| {
            end = lines[..end]
                .iter()
                .rposition(|line| shows_line(text, &line.text))?;
            Some((end, text.clone()))
        })
        .collect::<Option<Vec<_>>>()?;
    let &(last_shown, _) = shown_again.first()?;
    let newer = nearest
        .range(last_shown + 1..)
        .map(|(&position, text)| (position, text.clone()));
    Some(shown_again.into_iter().chain(newer).collect())
}

/// Whether `shown`, a line that a prompt showed above the caret, shows the line `text`: the same
/// text, or the end of `text` after the [`CUT_MARK`].
fn shows_line(shown: &str, text: &str) -> bool {
    shown
        .strip_prefix(CUT_MARK)
        .and_then(|part| part.strip_prefix(' '))
        .map_or(shown == text, |part| text.ends_with(part))
}

/// Whether `kept` shows each line that `nearest` shows whole, also whole.
fn keeps_whole_lines_of(
    kept: &BTreeMap<usize, String>,
    nearest: &BTreeMap<usize, String>,
    lines: &[Candidate],
) -> bool {
    nearest
        .iter()
        .filter(|&(&position, text)| *text == lines[position].text)
        .all(|(position, text)| kept.get(position) == Some(text))
}

fn tokens_of(kept: &BTreeMap<usize, String>) -> u32 {
    kept.values()
        .map(|text| estimated_tokens(text).0)
        .fold(0, u32::saturating_add)
}

/// Returns `budget` with [`KEPT_LINES_SLACK_PERCENT`] more.
fn with_slack(budget: TokenCount) -> u32 {
    budget
        .0
        .saturating_add(budget.0.saturating_mul(KEPT_LINES_SLACK_PERCENT) / 100)
}

/// Returns the `kept` text of `lines` by their positions, each side of the caret of `screen`
/// ([`side_of`]) in reading order.
fn split_at_caret(
    screen: &ScreenText,
    field: FieldContent<'_>,
    lines: &[Candidate],
    kept: BTreeMap<usize, String>,
) -> NearbyLines {
    let caret = caret_of(screen, field);
    let (above, below) = kept.into_iter().partition::<Vec<_>, _>(|&(position, _)| {
        side_of(screen, field, caret, lines[position].frame) == Side::Above
    });
    NearbyLines {
        above: above.into_iter().map(|(_, text)| text).collect(),
        below: below.into_iter().map(|(_, text)| text).collect(),
    }
}

/// The text of the focused field, to find the screen lines that repeat it.
struct FieldLines {
    text: String,
    lines: HashSet<String>,
}

impl FieldLines {
    fn of(field_text: Option<&FieldText>) -> Self {
        let text = field_text.map_or_else(String::new, |text| {
            format!("{}{}", text.before_caret, text.after_caret)
        });
        Self {
            lines: text.lines().map(one_line).collect(),
            text: one_line(&text),
        }
    }

    /// Whether `line` is a line of the field, or a long part of its text.
    fn repeats(&self, line: &str) -> bool {
        self.lines.contains(line)
            || (line.chars().count() >= MIN_REPEATED_PART_CHARS && self.text.contains(line))
    }
}

fn distance(line: ScreenRect, caret: ScreenRect, field: ScreenRect) -> Distance {
    let vertical_gap = if line.bottom <= caret.top {
        line.bottom.abs_diff(caret.top)
    } else if caret.bottom <= line.top {
        caret.bottom.abs_diff(line.top)
    } else {
        0
    };
    Distance {
        is_beside_field: is_beside(line, field),
        vertical_gap,
    }
}

/// Whether `line` is wholly left or right of `field`, as a sidebar or the line numbers of an
/// editor are.
fn is_beside(line: ScreenRect, field: ScreenRect) -> bool {
    line.right <= field.left || field.right <= line.left
}

/// Whether the middle of `line` is in `field`. Such a line is text of the field, such as its
/// placeholder or the text that the user types.
fn is_inside(line: ScreenRect, field: ScreenRect) -> bool {
    let middle_x = line.left.midpoint(line.right);
    let middle_y = line.top.midpoint(line.bottom);
    (field.left..field.right).contains(&middle_x) && (field.top..field.bottom).contains(&middle_y)
}

/// Returns the text of a screen line on one line, with a space for each icon.
fn plain_text(line: &str) -> String {
    one_line(&icons_as_spaces(line))
}

/// Returns `line` without the signs at its start, such as the prompt mark of a terminal ("❯ ").
pub(crate) fn without_prompt_mark(line: &str) -> &str {
    line.trim_start_matches(|character: char| !character.is_alphanumeric())
}

/// Whether `line` holds icons and looks like noise when its icons count as signs, as a toolbar
/// with short labels does.
fn is_mostly_icons(line: &str) -> bool {
    icons_as_spaces(line) != line && is_noise(line)
}

/// Whether `line` looks like noise: many signs, or a digit between two lowercase letters of a word,
/// as text recognition makes them. A digit between capital letters is often a code, such as a
/// booking code, which the user can need.
fn is_noise(line: &str) -> bool {
    let characters = line.chars().count();
    let signs = line
        .chars()
        .filter(|&character| {
            !character.is_alphanumeric()
                && !character.is_whitespace()
                && !PLAIN_PUNCTUATION.contains(&character)
        })
        .count();
    signs.saturating_mul(100) > characters.saturating_mul(MAX_SIGN_PERCENT)
        || has_digit_inside_a_lowercase_word(line)
}

fn has_digit_inside_a_lowercase_word(line: &str) -> bool {
    line.chars()
        .collect::<Vec<_>>()
        .windows(3)
        .any(|run| run[0].is_lowercase() && run[1].is_numeric() && run[2].is_lowercase())
}

/// Returns the name of a chat header: at most [`MAX_HEADER_NAME_WORDS`] words, then a time with
/// maybe a day before it, as in "Laura Méndez 11:02" or "`chips_dev` — Today at 21:03". The name of
/// a line with only a time is empty. `None` when `line` is not a chat header. A message keeps its
/// times, because a time is often what it tells.
fn header_name(line: &str) -> Option<String> {
    let mut words = line.split(' ').collect::<Vec<_>>();
    words.pop_if(|word| is_any_of(word, &HALVES_OF_DAY));
    words.pop_if(|word| is_time(word))?;
    if let Some(day) = words.iter().rposition(|word| is_any_of(word, &DAY_WORDS))
        && words[day + 1..]
            .iter()
            .all(|word| is_any_of(word, &DAY_TIME_JOINS))
        && (day == 0 || is_separator(words[day - 1]))
    {
        words.truncate(day);
    }
    words.pop_if(|word| is_separator(word));
    (words.len() <= MAX_HEADER_NAME_WORDS).then(|| words.join(" "))
}

/// Whether a chat or an email app gives the time of each message at the end of its bubble, as
/// chats on a phone do. Text recognition reads that time as a line of its own when a gap divides
/// it from the message, else as the end of the last line of the message.
enum MessageTimes {
    /// No line shows such a time.
    Hidden,
    /// A line holds only a time, or ends with a time and the check marks of a sent or read message.
    Shown {
        /// The frames of the lines that hold only a time, maybe with the check marks after it.
        time_lines: Vec<ScreenRect>,
    },
}

impl MessageTimes {
    fn of(lines: &[&ScreenLine], scope: LineScope) -> Self {
        if scope == LineScope::Window {
            return Self::Hidden;
        }
        let texts = lines
            .iter()
            .map(|line| (plain_text(&line.text), line.frame))
            .collect::<Vec<_>>();
        let time_lines = texts
            .iter()
            .filter(|(text, _)| without_time_at_end(text).is_some_and(|rest| rest.is_empty()))
            .map(|&(_, frame)| frame)
            .collect::<Vec<_>>();
        let has_check_marks = texts
            .iter()
            .any(|(text, _)| without_check_marks(text).len() < text.len());
        if time_lines.is_empty() && !has_check_marks {
            return Self::Hidden;
        }
        Self::Shown { time_lines }
    }

    /// Returns `text` of the line at `frame` without the time of its message at its end. The line
    /// keeps its time when the app shows no times of messages, or when the time of its message is
    /// another line on the same row: then the time at its end is a part of the message.
    fn without_time_of_message(&self, text: String, frame: ScreenRect) -> String {
        let Self::Shown { time_lines } = self else {
            return text;
        };
        if time_lines
            .iter()
            .any(|&time| time != frame && is_on_the_row_of(time, frame))
        {
            return text;
        }
        without_time_at_end(&text).unwrap_or(text)
    }
}

/// Returns `line` without the time at its end and the check marks after it, as "9:57 PM",
/// "21:57" or "9:57 PM V/". `None` when `line` does not end with a time.
fn without_time_at_end(line: &str) -> Option<String> {
    let mut words = without_check_marks(line).split(' ').collect::<Vec<_>>();
    words.pop_if(|word| is_any_of(word, &HALVES_OF_DAY));
    words.pop_if(|word| is_time(word))?;
    Some(words.join(" ").trim_end().to_owned())
}

/// Returns `line` without the check marks of a sent or read message after the time at its end
/// ([`is_check_mark`]), as text recognition reads them in "9:57 PM V/".
fn without_check_marks(line: &str) -> &str {
    line.rsplit_once(' ')
        .filter(|&(rest, last)| {
            is_check_mark(last) && !is_any_of(last, &HALVES_OF_DAY) && ends_with_time(rest)
        })
        .map_or(line, |(rest, _)| rest)
}

/// Whether `word` has the form of the check marks of a sent or read message, as text recognition
/// reads them: at most [`MAX_CHECK_MARK_CHARS`] letters with a case and signs, as "V/", "VV", "//"
/// or "v". Two letters with a lowercase letter, as "ok", are a word of the message.
fn is_check_mark(word: &str) -> bool {
    let characters = word.chars().collect::<Vec<_>>();
    let is_lowercase_word = characters.len() > 1
        && characters.iter().all(|character| character.is_alphabetic())
        && characters.iter().any(|character| character.is_lowercase());
    (1..=MAX_CHECK_MARK_CHARS).contains(&characters.len())
        && !is_lowercase_word
        && characters
            .iter()
            .all(|&character| is_check_mark_character(character))
}

/// Whether text recognition can read `character` in the check marks of a message: a letter with
/// a case, or a sign that is not plain punctuation and comes before [`FIRST_MESSAGE_SYMBOL`]. A
/// letter without a case, as in Chinese, is a word of the message.
fn is_check_mark_character(character: char) -> bool {
    let is_cased_letter = character.is_uppercase() || character.is_lowercase();
    let is_sign = !character.is_alphanumeric()
        && !PLAIN_PUNCTUATION.contains(&character)
        && character < FIRST_MESSAGE_SYMBOL;
    is_cased_letter || is_sign
}

/// Whether `text` ends with a time, maybe with the half of the day after it.
fn ends_with_time(text: &str) -> bool {
    let mut words = text.rsplit(' ').peekable();
    words.next_if(|word| is_any_of(word, &HALVES_OF_DAY));
    words.next().is_some_and(is_time)
}

/// Whether the middle of `line` is between the top and the bottom of `row`.
fn is_on_the_row_of(line: ScreenRect, row: ScreenRect) -> bool {
    (row.top..row.bottom).contains(&line.top.midpoint(line.bottom))
}

/// Whether `word` is a time such as "9:05" or "21:03", maybe with the half of the day joined to
/// it, as text recognition reads "9:41PM".
fn is_time(word: &str) -> bool {
    word.split_once(':').is_some_and(|(hours, rest)| {
        let Some((minutes, half_of_day)) = rest.split_at_checked(2) else {
            return false;
        };
        (1..=2).contains(&hours.len())
            && (half_of_day.is_empty() || is_any_of(half_of_day, &HALVES_OF_DAY))
            && hours
                .chars()
                .chain(minutes.chars())
                .all(|character| character.is_ascii_digit())
    })
}

fn is_any_of(word: &str, known_words: &[&str]) -> bool {
    known_words.iter().any(|known| known.eq_ignore_ascii_case(word))
}

/// Whether `word` only divides the parts of a line, as "—" does.
fn is_separator(word: &str) -> bool {
    !word.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUDGET: TokenCount = TokenCount(1200);
    const FIELD: ScreenRect = rect(300, 900, 1400, 960);
    const CARET: ScreenRect = rect(320, 920, 321, 940);
    /// The budget of four chat messages.
    const CHAT_BUDGET: TokenCount = TokenCount(40);
    /// Chat messages of 10 estimated tokens each, oldest first.
    const CABIN: &str = "Did you book the cabin by now?";
    const FRIDAY: &str = "Yes, it is ours from Friday on";
    const KAYAKS: &str = "Great, I can bring the kayaks.";
    const COOLER: &str = "Bring the big cooler too, okay";
    const DRIVER: &str = "Sure, who drives us on Friday?";
    const SIX: &str = "I can drive, I leave at six pm";
    const SEE_YOU: &str = "Perfect, see you all at six pm";
    /// A chat message of 20 estimated tokens.
    const SAUNA: &str = "Did you see that the lake cabin has a sauna and a boat now?";
    /// A line of 22 estimated tokens.
    const AIRPORT: &str = "Can someone pick me up at the airport or should I take the train?";

    const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    fn line(text: &str, frame: ScreenRect) -> ScreenLine {
        ScreenLine {
            text: text.to_owned(),
            confidence: Confidence::CERTAIN,
            frame,
        }
    }

    /// A line in the column of the field, `rows` lines of 40 pixels above the field.
    fn above(text: &str, rows: i32) -> ScreenLine {
        line(text, rect(300, 900 - 40 * rows, 900, 930 - 40 * rows))
    }

    /// The time of a chat message in a line of its own, at the right end of the bubble `rows`
    /// lines above the field, as text recognition reads it when a gap divides it from the message.
    fn message_time(text: &str, rows: i32) -> ScreenLine {
        line(text, rect(1000, 902 - 40 * rows, 1060, 928 - 40 * rows))
    }

    fn screen(lines: Vec<ScreenLine>) -> ScreenText {
        ScreenText {
            lines,
            caret: Some(CARET),
            field: FIELD,
        }
    }

    fn texts(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|&text| text.to_owned()).collect()
    }

    fn above_the_field(lines: &[&str]) -> NearbyLines {
        NearbyLines {
            above: texts(lines),
            below: Vec::new(),
        }
    }

    fn below_the_field(lines: &[&str]) -> NearbyLines {
        NearbyLines {
            above: Vec::new(),
            below: texts(lines),
        }
    }

    /// Returns the lines that a chat shows with [`CHAT_BUDGET`] after a prompt that showed
    /// `shown_above`, each line of `messages` `rows` lines above the field.
    fn chat_lines_after(shown_above: &[&str], messages: &[(&str, i32)]) -> NearbyLines {
        let lines = messages.iter().map(|&(text, rows)| above(text, rows)).collect();
        nearby_lines_from(
            &texts(shown_above),
            &screen(lines),
            FieldContent::Read(None),
            CHAT_BUDGET,
        )
    }

    /// Returns the text that the prompt keeps of each line, one screen for each line.
    fn kept_texts<const COUNT: usize>(lines: [&str; COUNT]) -> [Vec<String>; COUNT] {
        lines.map(|text| {
            nearby_lines(
                &screen(vec![above(text, 1)]),
                FieldContent::Read(None),
                BUDGET,
                LineScope::Window,
            )
            .above
        })
    }

    #[test]
    fn debug_of_the_nearby_lines_hides_the_text() {
        let lines = NearbyLines {
            above: texts(&["From: Sam Reyes", "See you at 7?"]),
            below: texts(&["Sent from my phone"]),
        };

        let debug = format!("{lines:?}");

        assert_eq!(debug, "NearbyLines { above: 2, below: 1 }");
    }

    #[test]
    fn lines_show_in_reading_order() {
        let screen = screen(vec![
            above("See you at 7?", 1),
            above("From: Sam Reyes", 3),
            above("Dinner on Saturday", 2),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(
            lines,
            above_the_field(&["From: Sam Reyes", "Dinner on Saturday", "See you at 7?"])
        );
    }

    #[test]
    fn budget_keeps_the_nearest_lines() {
        let screen = screen(vec![
            above(&"a".repeat(30), 3),
            above(&"b".repeat(30), 2),
            above(&"c".repeat(30), 1),
        ]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(None),
            TokenCount(15),
            LineScope::Window,
        );

        assert_eq!(lines, above_the_field(&[&"c".repeat(30)]));
    }

    #[test]
    fn line_above_that_does_not_fit_keeps_its_end_after_a_cut_mark() {
        let screen = screen(vec![above(AIRPORT, 1)]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(None),
            TokenCount(10),
            LineScope::Window,
        );

        assert_eq!(lines, above_the_field(&["… should I take the train?"]));
    }

    #[test]
    fn line_below_that_does_not_fit_keeps_its_start_before_a_cut_mark() {
        let screen = screen(vec![line(AIRPORT, rect(300, 980, 900, 1010))]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(None),
            TokenCount(10),
            LineScope::Window,
        );

        assert_eq!(lines, below_the_field(&["Can someone pick me up …"]));
    }

    #[test]
    fn lines_farther_than_a_line_that_does_not_fit_go() {
        let screen = screen(vec![above(AIRPORT, 1), above("See you", 2)]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(None),
            TokenCount(3),
            LineScope::Window,
        );

        assert_eq!(lines, NearbyLines::default());
    }

    #[test]
    fn nearest_line_wins_also_below_the_caret() {
        let below = line("> Priya wrote: the budget is final", rect(300, 980, 900, 1010));
        let screen = screen(vec![above("Older message", 2), below]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(None),
            TokenCount(15),
            LineScope::Window,
        );

        assert_eq!(lines, below_the_field(&["> Priya wrote: the budget is final"]));
    }

    #[test]
    fn line_beside_the_field_ranks_after_the_lines_above_it() {
        let sidebar = line("General channel", rect(0, 920, 250, 940));
        let screen = screen(vec![sidebar, above("Can you send the deck?", 5)]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(None),
            TokenCount(10),
            LineScope::Window,
        );

        assert_eq!(lines, above_the_field(&["Can you send the deck?"]));
    }

    #[test]
    fn line_beside_the_column_of_the_field_goes() {
        let sidebar = line("General channel", rect(0, 920, 250, 940));
        let screen = screen(vec![sidebar, above("Can you send the deck?", 5)]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(lines, above_the_field(&["Can you send the deck?"]));
    }

    #[test]
    fn short_message_left_of_the_field_stays_when_a_message_reaches_into_the_field() {
        let long = line("Can you send the deck before the call?", rect(200, 780, 900, 810));
        let short = line("Thanks", rect(200, 820, 280, 850));
        let screen = screen(vec![long, short]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(
            lines,
            above_the_field(&["Can you send the deck before the call?", "Thanks"])
        );
    }

    #[test]
    fn chat_and_email_apps_show_the_column_and_other_places_the_window() {
        let scope_of = |app_id: &str| {
            LineScope::of(&Surroundings {
                app_id: Some(app_id.to_owned()),
                ..Surroundings::default()
            })
        };

        let scopes = [
            "com.tinyspeck.slackmacgap",
            "com.apple.mail",
            "com.microsoft.Word",
            "notepad.exe",
        ]
        .map(scope_of);

        assert_eq!(
            scopes,
            [
                LineScope::Column,
                LineScope::Column,
                LineScope::Window,
                LineScope::Window
            ]
        );
    }

    #[test]
    fn field_without_width_keeps_the_lines_beside_it() {
        let screen = ScreenText {
            lines: vec![line("General channel", rect(0, 100, 250, 120))],
            caret: Some(CARET),
            field: rect(300, 900, 300, 960),
        };

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(lines, above_the_field(&["General channel"]));
    }

    #[test]
    fn field_frame_stands_for_an_unknown_caret() {
        let screen = ScreenText {
            lines: vec![
                line("Above the field", rect(300, 300, 900, 330)),
                line("Below the field", rect(300, 640, 900, 670)),
            ],
            caret: None,
            field: rect(300, 500, 1400, 600),
        };

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(None),
            TokenCount(6),
            LineScope::Window,
        );

        assert_eq!(lines, below_the_field(&["Below the field"]));
    }

    #[test]
    fn whitespace_runs_become_one_space_and_empty_lines_go() {
        let screen = screen(vec![above("  Sure,\n  see\tyou ", 1), above(" \n ", 2)]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, above_the_field(&["Sure, see you"]));
    }

    #[test]
    fn noisy_lines_go() {
        let screen = screen(vec![
            above("|| ~~ == ##", 1),
            above("he1lo w0rld", 2),
            above("#@%& tags", 3),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, NearbyLines::default());
    }

    #[test]
    fn icons_of_a_line_go() {
        let screen = screen(vec![
            above("\u{eb99} Did you book the cabin?\u{e000}", 1),
            above("Lunch\u{f0000}today", 2),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(
            lines,
            above_the_field(&["Lunch today", "Did you book the cabin?"])
        );
    }

    #[test]
    fn chat_header_with_icons_keeps_its_name_without_its_time() {
        let kept = kept_texts(["\u{e0b0} Omar Haddad  9:12 AM", "Laura Méndez 11:02 \u{f101}"]);

        assert_eq!(kept, [texts(&["Omar Haddad"]), texts(&["Laura Méndez"])]);
    }

    #[test]
    fn line_of_icons_and_a_short_label_stays_noise() {
        let screen = screen(vec![above("\u{ea60}\u{ea61} main", 1)]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, NearbyLines::default());
    }

    #[test]
    fn line_with_a_code_of_capital_letters_and_digits_stays() {
        let screen = screen(vec![above("Your booking code is KX7P2Q", 1)]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, above_the_field(&["Your booking code is KX7P2Q"]));
    }

    #[test]
    fn lines_that_the_ocr_is_not_sure_of_go() {
        let screen = screen(vec![
            ScreenLine {
                confidence: Confidence::from_fraction(0.3),
                ..above("Dinner at 7?", 1)
            },
            ScreenLine {
                confidence: Confidence::from_fraction(0.5),
                ..above("See you there", 2)
            },
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, above_the_field(&["See you there"]));
    }

    #[test]
    fn line_that_the_platform_gives_twice_shows_once() {
        let screen = screen(vec![above("EXPLORER", 2), above("EXPLORER", 2), above("Fine", 1)]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, above_the_field(&["EXPLORER", "Fine"]));
    }

    #[test]
    fn same_text_at_two_places_shows_twice() {
        let screen = screen(vec![above("Fine", 2), above("Fine", 1)]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, above_the_field(&["Fine", "Fine"]));
    }

    #[test]
    fn line_inside_a_field_that_hides_its_text_is_the_last_line_above() {
        let screen = screen(vec![
            above("41. Parking is free after six.", 1),
            line("and QA signs off on", rect(320, 915, 600, 945)),
        ]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Hidden { typed: "" },
            BUDGET,
            LineScope::Window,
        );

        assert_eq!(
            lines,
            above_the_field(&["41. Parking is free after six.", "and QA signs off on"])
        );
    }

    const TERMINAL: ScreenRect = rect(0, 0, 1000, 800);
    const TYPED_PROMPT: &str = "fix the login bug in the auth module and then add a test for it ";

    /// A row of a terminal whose whole screen is a field without a caret, `index` rows from the top.
    fn terminal_row(text: &str, index: i32) -> ScreenLine {
        line(text, rect(10, 20 * index, 990, 20 * index + 16))
    }

    fn terminal(lines: Vec<ScreenLine>) -> ScreenText {
        ScreenText {
            lines,
            caret: None,
            field: TERMINAL,
        }
    }

    #[test]
    fn rows_of_a_hidden_field_that_show_the_typed_text_after_a_marker_go() {
        let screen = terminal(vec![
            terminal_row("I changed login.rs and the tests pass.", 0),
            terminal_row("❯ fix the login bug in the auth module and then", 1),
            terminal_row("add a test for it", 2),
        ]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Hidden { typed: TYPED_PROMPT },
            BUDGET,
            LineScope::Window,
        );

        assert_eq!(
            lines,
            above_the_field(&["I changed login.rs and the tests pass."])
        );
    }

    #[test]
    fn rows_after_the_typed_text_of_a_hidden_field_are_below_the_caret() {
        let screen = terminal(vec![
            terminal_row("I changed login.rs and the tests pass.", 0),
            terminal_row("❯ fix the login bug in the auth module and then", 1),
            terminal_row("add a test for it", 2),
            terminal_row("auto mode on", 3),
        ]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Hidden { typed: TYPED_PROMPT },
            BUDGET,
            LineScope::Window,
        );

        assert_eq!(
            lines,
            NearbyLines {
                above: texts(&["I changed login.rs and the tests pass."]),
                below: texts(&["auto mode on"]),
            }
        );
    }

    #[test]
    fn rows_of_a_hidden_field_below_a_known_caret_are_below_it() {
        let screen = ScreenText {
            caret: Some(rect(200, 20, 200, 36)),
            ..terminal(vec![
                terminal_row("I changed login.rs and the tests pass.", 0),
                terminal_row("❯ fix the login bug in the auth", 1),
                terminal_row("auto mode on", 3),
            ])
        };

        let lines = nearby_lines(
            &screen,
            FieldContent::Hidden { typed: "module" },
            BUDGET,
            LineScope::Window,
        );

        assert_eq!(
            lines,
            NearbyLines {
                above: texts(&[
                    "I changed login.rs and the tests pass.",
                    "❯ fix the login bug in the auth"
                ]),
                below: texts(&["auto mode on"]),
            }
        );
    }

    #[test]
    fn rows_of_a_hidden_field_come_after_the_other_lines_above_the_caret() {
        let screen = ScreenText {
            lines: vec![
                line("I changed login.rs and the tests pass.", rect(310, 100, 990, 116)),
                line("chore: release 0.5.0", rect(0, 140, 290, 156)),
            ],
            caret: Some(rect(320, 180, 320, 196)),
            field: rect(300, 0, 1000, 800),
        };

        let lines = nearby_lines(
            &screen,
            FieldContent::Hidden { typed: TYPED_PROMPT },
            BUDGET,
            LineScope::Window,
        );

        assert_eq!(
            lines,
            above_the_field(&["chore: release 0.5.0", "I changed login.rs and the tests pass."])
        );
    }

    #[test]
    fn rows_nearest_the_typed_text_of_a_hidden_field_fit_first() {
        let screen = terminal(vec![
            terminal_row("The first answer is far above the prompt.", 0),
            terminal_row("The newest answer is just above the prompt.", 1),
            terminal_row("❯ fix the login bug in the auth module and then", 2),
        ]);
        let one_line = estimated_tokens("The newest answer is just above the prompt.");

        let lines = nearby_lines(
            &screen,
            FieldContent::Hidden { typed: TYPED_PROMPT },
            one_line,
            LineScope::Window,
        );

        assert_eq!(
            lines,
            above_the_field(&["The newest answer is just above the prompt."])
        );
    }

    #[test]
    fn line_without_letters_beside_the_field_goes() {
        let screen = screen(vec![
            line("60", rect(250, 905, 290, 925)),
            line("General channel", rect(0, 905, 250, 925)),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, above_the_field(&["General channel"]));
    }

    #[test]
    fn line_inside_the_field_goes() {
        let screen = screen(vec![
            above("Dinner at 7?", 1),
            line("Write a message", rect(320, 915, 600, 945)),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines, above_the_field(&["Dinner at 7?"]));
    }

    #[test]
    fn plain_lines_with_punctuation_and_numbers_stay() {
        let screen = screen(vec![
            above("Yes.", 1),
            above("Re: Q3 budget, 10:42 AM", 2),
            above("Total: $12.50 (incl. tax)", 3),
            above("Apt 3B, 1458 Maple Avenue", 4),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(lines.above.len(), 4, "{lines:?}");
    }

    #[test]
    fn short_line_inside_a_line_of_the_field_stays() {
        let field_text = FieldText {
            before_caret: "Yes, works for me. See you at ".to_owned(),
            after_caret: String::new(),
        };
        let screen = screen(vec![above("Yes", 1)]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(Some(&field_text)),
            BUDGET,
            LineScope::Window,
        );

        assert_eq!(lines, above_the_field(&["Yes"]));
    }

    #[test]
    fn lines_that_repeat_the_field_text_go() {
        let field_text = FieldText {
            before_caret: "Hi Sam,\n\nSaturday  works great".to_owned(),
            after_caret: " for us.".to_owned(),
        };
        let screen = screen(vec![
            above("Saturday works great for us.", 1),
            above("Hi Sam,", 2),
            above("Want to come over?", 3),
        ]);

        let lines = nearby_lines(
            &screen,
            FieldContent::Read(Some(&field_text)),
            BUDGET,
            LineScope::Window,
        );

        assert_eq!(lines, above_the_field(&["Want to come over?"]));
    }

    #[test]
    fn lines_split_at_the_middle_of_the_caret() {
        let screen = screen(vec![
            line("Sent from my phone", rect(300, 980, 900, 1010)),
            above("See you at 7?", 1),
            line("Sam", rect(0, 915, 250, 935)),
            line("Ana", rect(0, 925, 250, 945)),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Window);

        assert_eq!(
            lines,
            NearbyLines {
                above: texts(&["See you at 7?", "Sam"]),
                below: texts(&["Ana", "Sent from my phone"]),
            }
        );
    }

    #[test]
    fn chat_header_keeps_its_name_without_its_time() {
        let headers = [
            ("chips_dev — Today at 21:03", "chips_dev"),
            ("Laura Méndez  11:02", "Laura Méndez"),
            ("nova  10:43 AM", "nova"),
            ("deploy-bot  APP  3:01 pm", "deploy-bot APP"),
            ("ferris_cl — Hoy a las 21:05", "ferris_cl"),
            ("Marco — Yesterday at 9:15 PM", "Marco"),
            ("nova  10:43AM", "nova"),
            ("Marco — Yesterday at 9:15pm", "Marco"),
        ];

        let kept = kept_texts(headers.map(|(header, _)| header));

        assert_eq!(kept, headers.map(|(_, name)| texts(&[name])));
    }

    #[test]
    fn line_with_only_a_time_goes() {
        let kept = kept_texts(["12:31", "Today at 08:02", "4:15PM"]);

        assert_eq!(kept, [Vec::<String>::new(), Vec::new(), Vec::new()]);
    }

    #[test]
    fn message_keeps_its_time() {
        let messages = [
            "llega a las 8:40",
            "see you at 8:40",
            "8:40 works for me",
            "standup moved to 3:30 today, same room",
            "Cami: el pasaje decia 8:40",
            "nos vemos hoy a las 9:00",
        ];

        let kept = kept_texts(messages);

        assert_eq!(kept, messages.map(|message| texts(&[message])));
    }

    #[test]
    fn message_loses_the_time_that_the_chat_shows_at_its_end() {
        let screen = screen(vec![
            above("Did you book the cabin by now?", 3),
            message_time("9:41 PM", 2),
            above("Yes, it is ours from Friday on 9:57 PM", 1),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(
            lines,
            above_the_field(&["Did you book the cabin by now?", "Yes, it is ours from Friday on"])
        );
    }

    #[test]
    fn message_loses_the_time_with_the_half_of_the_day_joined_that_the_chat_shows_at_its_end() {
        let screen = screen(vec![
            above("Did you book the cabin by now?", 3),
            message_time("9:41PM", 2),
            above("Yes, it is ours from Friday on 9:57PM", 1),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(
            lines,
            above_the_field(&["Did you book the cabin by now?", "Yes, it is ours from Friday on"])
        );
    }

    #[test]
    fn message_keeps_the_time_at_its_end_in_a_chat_that_shows_no_message_times() {
        let messages = ["AF 1288, lands at 18:05", "mine is AF 1240, it lands at 17:40"];
        let screen = screen(vec![above(messages[0], 2), above(messages[1], 1)]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(lines, above_the_field(&messages));
    }

    #[test]
    fn message_keeps_the_time_at_its_end_when_its_own_time_is_beside_it() {
        let screen = screen(vec![
            above("nos vemos en la plaza a las 21:30", 1),
            message_time("21:52", 1),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(lines, above_the_field(&["nos vemos en la plaza a las 21:30"]));
    }

    /// Returns the lines above the field of a chat that shows the time of each message at the end
    /// of its bubble, with `message` as the last line above the field.
    fn chat_lines_with_message_times(message: &str) -> Vec<String> {
        let screen = screen(vec![
            above(CABIN, 3),
            message_time("9:41 PM", 2),
            above(message, 1),
        ]);
        nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column).above
    }

    #[test]
    fn message_loses_the_time_and_the_check_marks_that_the_chat_shows_at_its_end() {
        let messages = [
            "Yes, it is ours from Friday on 9:57 PM V/",
            "Yes, it is ours from Friday on 21:57 VV",
            "Yes, it is ours from Friday on 9:57PM //",
            "Yes, it is ours from Friday on 9:57 pm v/",
            "Yes, it is ours from Friday on 21:57 W",
            "Yes, it is ours from Friday on 21:57 √√",
            "Yes, it is ours from Friday on 21:57 v",
        ];

        let lines = messages.map(chat_lines_with_message_times);

        assert_eq!(lines, messages.map(|_| texts(&[CABIN, FRIDAY])));
    }

    #[test]
    fn message_keeps_a_word_of_its_own_after_a_time_in_a_chat_that_shows_message_times() {
        let messages = [
            "llegamos a las 9:30 ok",
            "nos vemos a las 9:41 p. m.",
            "On se voit à 21:30 ?",
            "nos vemos 21:30 Ok",
            "the flight still lands at 14:25 👍",
            "see you at 9:30 ❤️",
            "明天 9:30 见",
        ];

        let lines = messages.map(chat_lines_with_message_times);

        assert_eq!(lines, messages.map(|message| texts(&[CABIN, message])));
    }

    #[test]
    fn one_letter_or_two_capital_letters_after_a_time_count_as_check_marks() {
        let messages = [
            ("see you at 21:30 OK", "see you at"),
            ("nos vemos a las 9:30 y", "nos vemos a las"),
        ];

        let lines = messages.map(|(message, _)| chat_lines_with_message_times(message));

        assert_eq!(lines, messages.map(|(_, kept)| texts(&[CABIN, kept])));
    }

    #[test]
    fn line_with_only_a_time_and_check_marks_shows_that_the_chat_shows_message_times() {
        let screen = screen(vec![
            above(CABIN, 3),
            message_time("9:41 PM V/", 2),
            above("Yes, it is ours from Friday on 9:57 PM", 1),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(lines, above_the_field(&[CABIN, FRIDAY]));
    }

    #[test]
    fn line_that_ends_with_a_time_and_check_marks_shows_that_the_chat_shows_message_times() {
        let screen = screen(vec![
            above(CABIN, 3),
            above("Yes, it is ours from Friday on 9:57 PM V/", 2),
            above("Great, I can bring the kayaks. 9:58 PM", 1),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(lines, above_the_field(&[CABIN, FRIDAY, KAYAKS]));
    }

    #[test]
    fn message_keeps_the_time_at_its_end_when_its_own_time_with_check_marks_is_beside_it() {
        let screen = screen(vec![
            above("nos vemos en la plaza a las 21:30", 1),
            message_time("21:52 V/", 1),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(lines, above_the_field(&["nos vemos en la plaza a las 21:30"]));
    }

    #[test]
    fn chat_header_keeps_its_name_in_a_chat_that_shows_message_times() {
        let screen = screen(vec![
            above("chips_dev — Today at 21:03", 6),
            above("alguien probó la nueva versión?", 5),
            above("Today at 21:04", 4),
            above("Laura Méndez 21:05", 3),
            above("yo sí, anda bien", 2),
            message_time("21:05", 2),
            above("see you there 21:06", 1),
        ]);

        let lines = nearby_lines(&screen, FieldContent::Read(None), BUDGET, LineScope::Column);

        assert_eq!(
            lines,
            above_the_field(&[
                "chips_dev",
                "alguien probó la nueva versión?",
                "Laura Méndez",
                "yo sí, anda bien",
                "see you there",
            ])
        );
    }

    #[test]
    fn message_lines_leave_out_the_headers_in_a_chat_that_shows_message_times() {
        let screen = screen(vec![
            above("Dana Kim 9:58", 4),
            above("Standup in 5? Same room as yesterday", 3),
            message_time("9:58", 3),
            above("Today at 9:59", 2),
            above("Leo Park 9:59", 1),
        ]);

        let lines = message_lines_above(&screen, FieldContent::Read(None));

        assert_eq!(lines, texts(&["Standup in 5? Same room as yesterday"]));
    }

    #[test]
    fn message_lines_are_the_column_lines_above_the_caret_without_the_headers() {
        let screen = screen(vec![
            line("General channel", rect(0, 700, 250, 730)),
            above("Dana Kim 9:58", 4),
            above("Standup in 5?", 3),
            above("same room as yesterday", 2),
            line("Sent from my phone", rect(300, 980, 900, 1000)),
        ]);

        let lines = message_lines_above(&screen, FieldContent::Read(None));

        assert_eq!(lines, texts(&["Standup in 5?", "same room as yesterday"]));
    }

    #[test]
    fn lines_of_the_last_prompt_stay_first_and_the_new_message_comes_after_them() {
        let messages = [
            (CABIN, 6),
            (FRIDAY, 5),
            (KAYAKS, 4),
            (COOLER, 3),
            (DRIVER, 2),
            (SIX, 1),
        ];

        let lines = chat_lines_after(&[FRIDAY, KAYAKS, COOLER, DRIVER], &messages);

        assert_eq!(lines, above_the_field(&[FRIDAY, KAYAKS, COOLER, DRIVER, SIX]));
    }

    #[test]
    fn lines_of_the_last_prompt_stay_first_when_the_check_marks_after_a_time_change() {
        let messages = [
            (CABIN, 6),
            (FRIDAY, 5),
            ("Sure 9:41 PM V/", 4),
            (COOLER, 3),
            (DRIVER, 2),
            (SIX, 1),
        ];

        let lines = chat_lines_after(&[FRIDAY, "Sure", COOLER, DRIVER], &messages);

        assert_eq!(lines, above_the_field(&[FRIDAY, "Sure", COOLER, DRIVER, SIX]));
    }

    #[test]
    fn lines_of_the_last_prompt_go_when_they_need_more_than_the_slack() {
        let messages = [
            (CABIN, 7),
            (FRIDAY, 6),
            (KAYAKS, 5),
            (COOLER, 4),
            (DRIVER, 3),
            (SIX, 2),
            (SEE_YOU, 1),
        ];

        let lines = chat_lines_after(&[FRIDAY, KAYAKS, COOLER, DRIVER], &messages);

        assert_eq!(lines, above_the_field(&[COOLER, DRIVER, SIX, SEE_YOU]));
    }

    #[test]
    fn lines_of_the_last_prompt_go_when_their_first_line_left_the_screen() {
        let messages = [(FRIDAY, 5), (KAYAKS, 4), (COOLER, 3), (DRIVER, 2), (SIX, 1)];

        let lines = chat_lines_after(&[CABIN, FRIDAY, KAYAKS, COOLER], &messages);

        assert_eq!(lines, above_the_field(&[KAYAKS, COOLER, DRIVER, SIX]));
    }

    #[test]
    fn lines_of_the_last_prompt_go_when_a_new_message_comes_between_them() {
        let messages = [
            (CABIN, 6),
            (FRIDAY, 5),
            (KAYAKS, 4),
            (COOLER, 3),
            (DRIVER, 2),
            ("Seen", 1),
        ];

        let lines = chat_lines_after(&[FRIDAY, KAYAKS, COOLER, "Seen"], &messages);

        assert_eq!(
            lines,
            above_the_field(&["… from Friday on", KAYAKS, COOLER, DRIVER, "Seen"])
        );
    }

    #[test]
    fn cut_line_of_the_last_prompt_stays_first_when_a_new_message_comes() {
        let messages = [(SAUNA, 5), (KAYAKS, 4), (COOLER, 3), (DRIVER, 2), (SIX, 1)];
        let shown = ["… sauna and a boat now?", KAYAKS, COOLER, DRIVER];

        let lines = chat_lines_after(&shown, &messages);

        assert_eq!(
            lines,
            above_the_field(&["… sauna and a boat now?", KAYAKS, COOLER, DRIVER, SIX])
        );
    }

    #[test]
    fn short_lines_of_the_last_prompt_far_from_the_caret_stay() {
        let messages = [
            ("Ana", 7),
            (CABIN, 6),
            ("Ana", 5),
            (FRIDAY, 4),
            (KAYAKS, 3),
            (COOLER, 2),
            (DRIVER, 1),
        ];

        let lines = chat_lines_after(&["Ana", "Ana", FRIDAY, KAYAKS, COOLER], &messages);

        assert_eq!(
            lines,
            above_the_field(&["Ana", "Ana", FRIDAY, KAYAKS, COOLER, DRIVER])
        );
    }

    #[test]
    fn older_lines_that_fit_the_budget_come_back_before_the_lines_of_the_last_prompt() {
        let messages = [(CABIN, 4), (FRIDAY, 3), (KAYAKS, 2), (COOLER, 1)];

        let lines = chat_lines_after(&[KAYAKS, COOLER], &messages);

        assert_eq!(lines, above_the_field(&[CABIN, FRIDAY, KAYAKS, COOLER]));
    }

    /// A window that shows its text only on the screen, as the window of Herdr: a sidebar, the
    /// pane of a terminal and a panel at the right.
    const WINDOW_FIELD: ScreenRect = rect(0, 0, 1512, 882);
    /// The block cursor on the input line of the terminal pane.
    const PANE_CURSOR: ScreenRect = rect(276, 578, 285, 598);

    fn terminal_screen(field: ScreenRect, lines: Vec<ScreenLine>) -> ScreenText {
        ScreenText {
            lines,
            caret: None,
            field,
        }
    }

    fn texts_in_pane(screen: ScreenText, cursor: Option<ScreenRect>) -> Vec<String> {
        in_field_pane(screen, cursor)
            .lines
            .into_iter()
            .map(|line| line.text)
            .collect()
    }

    #[test]
    fn pane_of_the_cursor_keeps_only_the_lines_of_its_pane() {
        let screen = terminal_screen(
            WINDOW_FIELD,
            vec![
                line("Spaces", rect(18, 62, 60, 74)),
                line("Deploy the staging server first", rect(260, 110, 1157, 125)),
                line("ok", rect(277, 172, 300, 184)),
                line("12 files changed", rect(925, 705, 1040, 717)),
                line("Changes", rect(1212, 73, 1316, 86)),
                line("Agents working", rect(19, 507, 120, 517)),
            ],
        );

        let lines = texts_in_pane(screen, Some(PANE_CURSOR));

        assert_eq!(
            lines,
            texts(&["Deploy the staging server first", "ok", "12 files changed"])
        );
    }

    #[test]
    fn pane_of_a_cursor_after_typed_text_reaches_from_the_typed_line() {
        let screen = terminal_screen(
            WINDOW_FIELD,
            vec![
                line("Spaces", rect(18, 100, 200, 115)),
                line("ls", rect(300, 100, 320, 115)),
                line("notes.txt", rect(300, 120, 380, 135)),
                line("$ echo the garden is ready", rect(300, 140, 560, 155)),
            ],
        );

        let lines = texts_in_pane(screen, Some(rect(560, 138, 569, 157)));

        assert_eq!(lines, texts(&["ls", "notes.txt", "$ echo the garden is ready"]));
    }

    #[test]
    fn pane_without_a_cursor_is_the_column_of_the_field() {
        let screen = terminal_screen(
            rect(0, 32, 723, 856),
            vec![
                line("Last login on the console", rect(2, 40, 300, 55)),
                line("cat", rect(60, 600, 90, 615)),
                line("Garden planner release notes", rect(726, 40, 1000, 55)),
            ],
        );

        let lines = texts_in_pane(screen, None);

        assert_eq!(lines, texts(&["Last login on the console", "cat"]));
    }

    #[test]
    fn ocr_of_a_field_that_shows_its_text_only_on_the_screen_reads_only_the_field() {
        let areas = [true, false].map(|shows_text_only_on_screen| {
            read_area(&Surroundings {
                app_id: Some("com.mitchellh.ghostty".to_owned()),
                has_unreadable_text: true,
                shows_text_only_on_screen,
                ..Surroundings::default()
            })
        });

        assert_eq!(areas, [ReadArea::Field, ReadArea::Content]);
    }

    #[test]
    fn pane_of_a_cursor_with_no_line_left_of_it_is_the_column_of_the_field() {
        let screen = terminal_screen(
            rect(0, 32, 1448, 856),
            vec![
                line("hello world", rect(2, 100, 120, 115)),
                line("12:04:10", rect(1339, 120, 1422, 135)),
                line("the quick brown fox", rect(2, 140, 200, 155)),
            ],
        );

        let lines = texts_in_pane(screen, Some(rect(202, 138, 210, 157)));

        assert_eq!(lines, texts(&["hello world", "12:04:10", "the quick brown fox"]));
    }

    /// The block cursor of a terminal with cells of 9 x 19 pixels, on the row of [`input_line`].
    const INPUT_CURSOR: ScreenRect = rect(560, 138, 569, 157);

    /// A screen line with `text` on the row of [`INPUT_CURSOR`] from `left` to `right`.
    fn input_line(text: &str, left: i32, right: i32) -> ScreenLine {
        line(text, rect(left, 140, right, 155))
    }

    fn text_before_input_cursor(lines: Vec<ScreenLine>) -> Result<String, NoInputLineText> {
        text_before_cursor(&terminal_screen(WINDOW_FIELD, lines), INPUT_CURSOR)
    }

    #[test]
    fn text_before_cursor_is_the_typed_line_without_its_prompt_marks() {
        let rows = [
            vec![input_line("❯ fix the bu", 300, 560)],
            vec![input_line("$ git che", 470, 559)],
            vec![input_line("> - ❯ /review the", 380, 558)],
            vec![
                line("Spaces", rect(18, 140, 200, 155)),
                input_line("› run the te", 450, 560),
            ],
        ];

        let texts = rows.map(text_before_input_cursor);

        assert_eq!(
            texts,
            [
                Ok("fix the bu".to_owned()),
                Ok("git che".to_owned()),
                Ok("/review the".to_owned()),
                Ok("run the te".to_owned()),
            ]
        );
    }

    #[test]
    fn text_before_cursor_ends_with_a_space_when_half_a_cell_is_free_before_the_cursor() {
        let rows = [
            input_line("❯ fix the bug", 300, 551),
            input_line("❯ fix the bug", 300, 555),
            input_line("❯ fix the bug", 300, 556),
        ];

        let texts = rows.map(|row| text_before_input_cursor(vec![row]));

        assert_eq!(
            texts,
            [
                Ok("fix the bug ".to_owned()),
                Ok("fix the bug ".to_owned()),
                Ok("fix the bug".to_owned())
            ]
        );
    }

    #[test]
    fn text_before_cursor_tells_why_no_typed_text_is_before_the_cursor() {
        let low_confidence = ScreenLine {
            confidence: Confidence(30),
            ..input_line("❯ fix the bu", 300, 560)
        };
        let rows = [
            vec![input_line("❯", 540, 551)],
            vec![input_line("❯ Try \"fix the lint errors\"", 540, 800)],
            vec![input_line("❯ fix the bu", 300, 530)],
            vec![line("❯ fix the bu", rect(300, 100, 560, 115))],
            vec![low_confidence],
        ];

        let texts = rows.map(text_before_input_cursor);

        assert_eq!(
            texts,
            [
                Err(NoInputLineText::OnlyPromptMark),
                Err(NoInputLineText::CursorOnText),
                Err(NoInputLineText::NoLine),
                Err(NoInputLineText::NoLine),
                Err(NoInputLineText::UnsureText),
            ]
        );
    }

    #[test]
    fn text_before_cursor_needs_a_prompt_mark_at_the_start_of_the_line() {
        let rows = [
            input_line("owen@mini shop-api %", 380, 551),
            input_line("owen@mini shop-api % git che", 300, 560),
            input_line("fix the bu", 400, 560),
        ];

        let texts = rows.map(|row| text_before_input_cursor(vec![row]));

        assert_eq!(
            texts,
            [
                Err(NoInputLineText::NoPromptMark),
                Err(NoInputLineText::NoPromptMark),
                Err(NoInputLineText::NoPromptMark),
            ]
        );
    }

    #[test]
    fn window_field_without_a_cursor_keeps_every_line() {
        let screen = terminal_screen(
            WINDOW_FIELD,
            vec![
                line("Spaces", rect(18, 62, 60, 74)),
                line("Deploy the staging server first", rect(260, 110, 1157, 125)),
            ],
        );

        let lines = texts_in_pane(screen, None);

        assert_eq!(lines, texts(&["Spaces", "Deploy the staging server first"]));
    }

    #[test]
    fn same_screen_shows_the_lines_of_the_last_prompt_again() {
        let screen = screen(vec![
            above(CABIN, 5),
            above(FRIDAY, 4),
            above(KAYAKS, 3),
            above(COOLER, 2),
            above(DRIVER, 1),
            line("Sent", rect(300, 980, 900, 1010)),
            line(SEE_YOU, rect(300, 1100, 900, 1130)),
        ]);
        let shown = nearby_lines(&screen, FieldContent::Read(None), CHAT_BUDGET, LineScope::Column);

        let lines = nearby_lines_from(&shown.above, &screen, FieldContent::Read(None), CHAT_BUDGET);

        assert_eq!(
            lines,
            NearbyLines {
                above: texts(&["… from Friday on", KAYAKS, COOLER, DRIVER]),
                below: texts(&["Sent"]),
            }
        );
    }
}
