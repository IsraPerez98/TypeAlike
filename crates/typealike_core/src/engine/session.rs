//! Holds the text of a typing session and keeps it in the token budget of the prompt.

use std::rc::Rc;

use crate::desktop::{AfterCaret, LinesBelow, Surroundings, Timestamp, line_after_caret};
use crate::excerpt::{estimated_tokens, from_word, last_chars, last_tokens};
use crate::inference::TokenCount;
use crate::place;
use crate::private_window;
use crate::prompt::{self, Preface};
use crate::settings::{ScreenTextApp, SuggestionLength, TextLimits, is_terminal};

use super::cursor_anchor::CursorLooks;
use super::new_line::EnterWait;
use super::preface::{EXAMPLE_STEP_TOKENS, OcrLines, SCREEN_ONLY_EXAMPLE_STEP_TOKENS};
use super::preface_facts::LoggedPreface;
use super::previous_app::FoundApps;
use super::shown_suggestions::ShownSuggestions;

/// The facts of the field where a session types, which stay the same for the whole session. A
/// session whose field held no text can take another field once ([`Session::take_field_of`]).
#[expect(
    clippy::struct_excessive_bools,
    reason = "each flag is a separate fact of the field"
)]
pub(super) struct SessionField {
    /// The app where the user types, if it has an id.
    pub(super) app: Option<ScreenTextApp>,
    /// The host of the web page where the user types, if any.
    pub(super) domain: Option<String>,
    /// What the platform reads of the text of the field.
    pub(super) text: FieldTextAccess,
    /// Whether the field gets no suggestions, so that Tab moves the focus out of it.
    pub(super) is_excluded: bool,
    /// Whether the field is in a private window of a browser.
    pub(super) is_private_window: bool,
    /// Whether the field hides the text on the line of the caret, so that text can follow the
    /// caret also when the field gives no text after the caret.
    is_caret_line_hidden: bool,
    /// Whether the field is a window without a field, in which the app can draw a terminal.
    pub(super) is_window_without_field: bool,
    /// The typing context of the window, if its title names one.
    pub(super) typing_context: Option<String>,
}

impl SessionField {
    fn of(surroundings: &Surroundings) -> Self {
        Self {
            typing_context: crate::history::typing_context(
                surroundings.app_name.as_deref(),
                surroundings.window_title.as_deref(),
            ),
            app: ScreenTextApp::of(surroundings),
            domain: surroundings.domain.clone(),
            text: FieldTextAccess::of(surroundings),
            is_excluded: place::is_excluded_field(surroundings),
            is_private_window: private_window::is_private_window(surroundings),
            is_caret_line_hidden: surroundings.is_caret_line_hidden,
            is_window_without_field: surroundings.is_window_without_field,
        }
    }
}

/// What the platform reads of the text of a field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldTextAccess {
    /// The platform reads the text of the field.
    Readable,
    /// The field shows text that the platform cannot read, as the editor of VS Code while its
    /// screen reader mode is off.
    Unreadable,
    /// The field gives no caret and no text, and shows its text only on the screen, as the
    /// terminal of Ghostty and the window of Herdr do.
    OnlyOnScreen,
    /// The field holds no text, as far as the platform can tell.
    NoText,
}

impl FieldTextAccess {
    fn of(surroundings: &Surroundings) -> Self {
        if surroundings.field_text.is_some() {
            Self::Readable
        } else if surroundings.shows_text_only_on_screen {
            Self::OnlyOnScreen
        } else if surroundings.has_unreadable_text {
            Self::Unreadable
        } else {
            Self::NoText
        }
    }
}

impl SessionField {
    /// Whether the platform reads the text of the field.
    pub(super) fn is_text_field(&self) -> bool {
        self.text == FieldTextAccess::Readable
    }

    /// Whether the field holds text, also when the platform cannot read it.
    pub(super) fn holds_text(&self) -> bool {
        self.text != FieldTextAccess::NoText
    }

    /// Whether the earlier writing may keep the text of the session. A field that the platform
    /// cannot find gives keys that can belong to any other place, such as a remote desktop, and the
    /// terminal of an app can ask for a password that it does not show.
    pub(super) fn can_keep_text(&self) -> bool {
        self.holds_text() && !self.is_caret_line_hidden && !self.is_window_without_field
    }

    /// Whether the field is in a terminal app, or is the input box of a terminal panel, which
    /// hides the line of its caret.
    pub(super) fn is_terminal(&self) -> bool {
        self.is_caret_line_hidden || self.app.as_ref().is_some_and(|app| is_terminal(&app.app_id))
    }
}

/// The text that the input line of a field that shows its text only on the screen held before the
/// block cursor when the session started. Text recognition can misread it, so it stays out of the
/// earlier writing, the word bias and the typo checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum InputLineText {
    /// The session can take the text from its read of the screen.
    Open,
    /// The session took the text: these characters at the start of `text_before`.
    Taken(usize),
    /// A read of the screen ran when the session started. Its capture can show the input line of
    /// the session before, so the session takes no text.
    Closed,
}

impl InputLineText {
    /// The characters at the start of `text_before` that the session took from the input line.
    pub(super) fn chars(self) -> usize {
        match self {
            Self::Taken(chars) => chars,
            Self::Open | Self::Closed => 0,
        }
    }

    fn with_chars(self, change: impl FnOnce(usize) -> usize) -> Self {
        match self {
            Self::Taken(chars) => Self::Taken(change(chars)),
            Self::Open | Self::Closed => self,
        }
    }
}

/// Whether the session uses the preface with its newest screen text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NewestPreface {
    InUse,
    /// The screen text came with few new words while the user typed, so the session takes its
    /// preface when the input settles.
    WaitsForSettle,
}

/// The typing in one place: what the model reads before the text, and the text before the caret.
/// It starts at the first key after a reset, when the key has not reached the app yet, or at a
/// preparation.
pub(super) struct Session {
    pub(super) preface: Preface,
    /// What the suggestion log needs of `preface`, while the log is on.
    pub(super) logged_preface: Option<Rc<LoggedPreface>>,
    /// The reads of other apps that the prefaces of the session can show.
    pub(super) found_apps: FoundApps,
    pub(super) text_before: String,
    /// The characters at the start of `text_before` that the field held when the session started.
    pub(super) field_chars: usize,
    /// The characters at the start of `text_before` that the last read of the field showed, up to
    /// the word at the caret of that read. The app can still change the text after them, as an
    /// autocorrect does when the user finishes a word.
    pub(super) read_chars: usize,
    /// How much of `text_before` the session keeps on the backend of the model.
    pub(super) limits: TextLimits,
    /// The most estimated tokens of `text_before`, so that the prompt fits in the context.
    pub(super) max_tokens_before: TokenCount,
    pub(super) text_after: String,
    pub(super) field: SessionField,
    pub(super) has_accepted: bool,
    /// Whether a read of the screen answered during the session. Until then, the preface holds the
    /// stored text of a read before the session, if any. After it, the session starts no other
    /// read, so that the start of its prompt changes at most one time.
    pub(super) has_screen_read: bool,
    pub(super) ocr_lines: OcrLines,
    /// The reads of the screen that started after waits for the OCR since the OCR last answered.
    pub(super) reads_after_ocr_waits: u32,
    pub(super) newest_preface: NewestPreface,
    /// The texts at Enter, while the session waits for the read of its field after Enter.
    pub(super) enter_wait: Option<EnterWait>,
    /// The suggestions that the ghost text showed in the session, which a backspace or a retype
    /// shows again. They all have the text after the caret of the session.
    pub(super) shown_suggestions: ShownSuggestions,
    /// When the session started, if the desktop has a clock.
    pub(super) started_at: Option<Timestamp>,
    /// The words of the message that the user answers, from the screen text of the preface.
    pub(super) reply_to: Vec<String>,
    /// Whether the session has a request for a suggestion, and the user pressed no key after the
    /// newest one.
    pub(super) has_untouched_request: bool,
    /// The step of the text before the caret when the session picked its examples
    /// ([`Session::example_step_now`]).
    pub(super) example_step: u32,
    /// The text before the caret up to the end of the last finished word that a completed request
    /// checked for a typo, while no fix of it shows. A request after the space after that word does
    /// not check it again.
    pub(super) checked_word: String,
    /// What the looks at the block cursor of the field found, in a field that shows its text only
    /// on the screen.
    pub(super) cursor_looks: CursorLooks,
    /// The text that the input line held before the block cursor when the session started.
    pub(super) input_line: InputLineText,
    /// The characters of the typed text ([`Session::typed_text`]) when the newest read of the
    /// screen in the session started. That read cannot show the keys after them.
    typed_chars_at_screen_read: usize,
}

impl Session {
    /// Starts a session at `started_at` in the field of `surroundings`, where the model reads
    /// `preface` before the text. The session keeps the end of the field text before the caret
    /// that fits after it and in `limits`.
    pub(super) fn new(
        preface: Preface,
        surroundings: &Surroundings,
        started_at: Option<Timestamp>,
        limits: TextLimits,
    ) -> Self {
        let max_tokens_before = tokens_before_caret(&preface.text, limits.context_tokens);
        let (text_before, text_after) = surroundings
            .field_text
            .as_ref()
            .map(|field_text| {
                (
                    recent_text(&field_text.before_caret, limits, max_tokens_before).to_owned(),
                    field_text.after_caret.clone(),
                )
            })
            .unwrap_or_default();
        let mut session = Self {
            preface,
            logged_preface: None,
            found_apps: FoundApps::default(),
            field_chars: text_before.chars().count(),
            read_chars: finished_chars(&text_before),
            text_before,
            limits,
            max_tokens_before,
            text_after,
            field: SessionField::of(surroundings),
            has_accepted: false,
            has_screen_read: false,
            ocr_lines: OcrLines::Complete,
            reads_after_ocr_waits: 0,
            newest_preface: NewestPreface::InUse,
            enter_wait: None,
            shown_suggestions: ShownSuggestions::default(),
            started_at,
            reply_to: Vec::new(),
            has_untouched_request: false,
            example_step: 0,
            checked_word: String::new(),
            cursor_looks: CursorLooks::in_place(surroundings),
            input_line: InputLineText::Open,
            typed_chars_at_screen_read: 0,
        };
        session.example_step = session.example_step_now();
        session
    }

    /// The step of the text before the caret for a new pick of the examples ([`example_step_of`]).
    /// The steps start sooner in a field that shows its text only on the screen.
    pub(super) fn example_step_now(&self) -> u32 {
        let step_tokens = if self.field.text == FieldTextAccess::OnlyOnScreen {
            SCREEN_ONLY_EXAMPLE_STEP_TOKENS
        } else {
            EXAMPLE_STEP_TOKENS
        };
        example_step_of(&self.text_before, step_tokens)
    }

    /// Whether a read of the field shows the text before the caret of the session: the platform
    /// reads the field, the field shows the line of the caret, and no read after Enter waits.
    pub(super) fn can_follow_field(&self) -> bool {
        self.field.is_text_field() && !self.field.is_caret_line_hidden && self.enter_wait.is_none()
    }

    /// Whether the line of the caret has no text after the caret, as a look that sees `after` shows
    /// it. Without a look that tells, the text that the session read at its start counts. A field
    /// that hides its line never has the caret at the end, because text can follow it there.
    pub(super) fn is_caret_at_line_end(&self, after: AfterCaret) -> bool {
        if self.field.is_caret_line_hidden {
            return false;
        }
        match after {
            AfterCaret::Nothing | AfterCaret::TextBelow => true,
            AfterCaret::Text | AfterCaret::Selection => false,
            AfterCaret::Unknown => self.line_after().is_empty(),
        }
    }

    /// The text after the caret on its line, or empty when that line has only whitespace after
    /// the caret.
    pub(super) fn line_after(&self) -> &str {
        line_after_caret(&self.text_after)
    }

    /// What the text after the caret that the session read shows on the lines below the line of
    /// the caret.
    pub(super) fn lines_below(&self) -> LinesBelow {
        LinesBelow::of(&self.text_after)
    }

    /// Makes `preface` what the model reads before the text, and drops the oldest text before the
    /// caret that does not fit after it.
    pub(super) fn use_preface(&mut self, preface: Preface) {
        self.max_tokens_before = tokens_before_caret(&preface.text, self.limits.context_tokens);
        self.preface = preface;
        self.keep_recent_text();
    }

    /// Adds `text` before the caret, and drops the oldest text before the caret that does not fit.
    pub(super) fn append_text(&mut self, text: &str) {
        self.text_before.push_str(text);
        self.keep_recent_text();
    }

    pub(super) fn keep_recent_text(&mut self) {
        let kept = recent_text(&self.text_before, self.limits, self.max_tokens_before).len();
        let dropped_chars = self
            .text_before
            .drain(..self.text_before.len() - kept)
            .as_str()
            .chars()
            .count();
        self.field_chars = self.field_chars.saturating_sub(dropped_chars);
        self.read_chars = self.read_chars.saturating_sub(dropped_chars);
        self.input_line = self
            .input_line
            .with_chars(|chars| chars.saturating_sub(dropped_chars));
    }

    /// Starts the text before the caret with `screen_text`, the text before the block cursor on
    /// the input line at the read of the screen of the session ([`Session::input_line`]). The
    /// read can come after the field showed the first typed keys, so the end of `screen_text` that
    /// the text before the caret starts with goes.
    pub(super) fn start_with_screen_text(&mut self, screen_text: &str) {
        let shown_typed_len = self
            .text_before
            .char_indices()
            .rev()
            .map(|(index, character)| index + character.len_utf8())
            .find(|&end| screen_text.ends_with(&self.text_before[..end]))
            .unwrap_or(0);
        let held = &screen_text[..screen_text.len() - shown_typed_len];
        self.text_before.insert_str(0, held);
        self.input_line = InputLineText::Taken(held.chars().count());
        self.keep_recent_text();
    }

    /// The text before the caret without the screen text at its start ([`Session::input_line`])
    /// and without the rest of the word that the screen text ends in.
    pub(super) fn text_without_screen_text(&self) -> &str {
        if self.input_line.chars() == 0 {
            return &self.text_before;
        }
        from_word(&self.text_before, self.typed_text())
    }

    /// Notes that a read of the screen starts now.
    pub(super) fn start_screen_read(&mut self) {
        self.typed_chars_at_screen_read = self.typed_text().chars().count();
        self.cursor_looks.note_start(self.typed_chars_at_screen_read);
    }

    /// The text before the caret that the newest read of the screen in the session can show: the
    /// text of the input line at that read, and the keys that the user typed before it started.
    /// It is empty before the session starts a read, because an earlier read shows no key of the
    /// session.
    pub(super) fn text_before_screen_read(&self) -> &str {
        let shown_chars = self.input_line.chars() + self.typed_chars_at_screen_read;
        let end = self
            .text_before
            .char_indices()
            .nth(shown_chars)
            .map_or(self.text_before.len(), |(index, _)| index);
        &self.text_before[..end]
    }

    /// The text before the caret after the screen text at its start ([`Session::input_line`]): the
    /// text that the user typed in the session.
    pub(super) fn typed_text(&self) -> &str {
        let typed_start = self
            .text_before
            .char_indices()
            .nth(self.input_line.chars())
            .map_or(self.text_before.len(), |(index, _)| index);
        &self.text_before[typed_start..]
    }

    /// Whether the last two words of the text before the caret, the word at the caret and the
    /// finished word before it that the typo checks read, hold screen text
    /// ([`Session::input_line`]).
    pub(super) fn has_screen_text_in_last_words(&self) -> bool {
        let is_word_character = |character: char| !character.is_whitespace();
        let before_last_words = self
            .text_before
            .trim_end_matches(is_word_character)
            .trim_end()
            .trim_end_matches(is_word_character);
        before_last_words.chars().count() < self.input_line.chars()
    }

    pub(super) fn delete_last_character(&mut self) {
        self.text_before.pop();
        self.keep_counts_inside_text();
    }

    /// Deletes as many characters as `typo` has from the end of the text before the caret, as the
    /// app does, then adds `word` and drops the oldest text before the caret that does not fit.
    pub(super) fn replace_end(&mut self, typo: &str, word: &str) {
        let deleted = last_chars(&self.text_before, typo.chars().count()).len();
        self.text_before.truncate(self.text_before.len() - deleted);
        self.keep_counts_inside_text();
        self.append_text(word);
    }

    /// Takes the facts and the text of the field of `surroundings` when that field shows text in
    /// the app of the session, for a session whose field held no text, as the grid of a
    /// spreadsheet before the editor of the cell opens, and for a session in a drawn terminal,
    /// which then reads the screen of that field. Of the field text before the caret, only the end
    /// that the session typed counts as typed. Returns whether the session took the field.
    pub(super) fn take_field_of(&mut self, surroundings: &Surroundings) -> bool {
        let app_id = self.field.app.as_ref().map(|app| app.app_id.as_str());
        let Some(field_text) = surroundings
            .field_text
            .as_ref()
            .filter(|_| app_id == surroundings.app_id.as_deref())
        else {
            return false;
        };
        let typed_chars = self
            .typed_text()
            .chars()
            .rev()
            .zip(field_text.before_caret.chars().rev())
            .take_while(|(typed, shown)| typed == shown)
            .count();
        self.field_chars = field_text.before_caret.chars().count() - typed_chars;
        self.has_screen_read &= !self.field.is_drawn_terminal();
        self.field = SessionField::of(surroundings);
        self.text_after.clone_from(&field_text.after_caret);
        self.use_read_text(field_text.before_caret.clone());
        true
    }

    /// Makes `text_before` the text before the caret that a read of the field showed, and drops
    /// the oldest text before the caret that does not fit.
    pub(super) fn use_read_text(&mut self, text_before: String) {
        self.read_chars = finished_chars(&text_before);
        self.input_line = self.input_line.with_chars(|_| 0);
        self.text_before = text_before;
        self.keep_counts_inside_text();
        self.keep_recent_text();
    }

    fn keep_counts_inside_text(&mut self) {
        let chars = self.text_before.chars().count();
        self.field_chars = self.field_chars.min(chars);
        self.read_chars = self.read_chars.min(chars);
        self.input_line = self.input_line.with_chars(|held| held.min(chars));
    }
}

/// Returns the characters of `text` before the word at its end, or all of them when `text` ends
/// with whitespace.
fn finished_chars(text: &str) -> usize {
    text.trim_end_matches(|character: char| !character.is_whitespace())
        .chars()
        .count()
}

/// Returns the most estimated tokens of the text before the caret in a prompt with `preface`, so
/// that the prompt leaves room for the longest completion in a context of `context_tokens`.
fn tokens_before_caret(preface: &str, context_tokens: TokenCount) -> TokenCount {
    let room = context_tokens
        .0
        .saturating_sub(SuggestionLength::VeryLong.max_tokens().0);
    let prompt_without_text = prompt::prompt(preface, "");
    TokenCount(room.saturating_sub(estimated_tokens(&prompt_without_text.0).0))
}

/// Returns the end of `text` that a session keeps: all of it while it is shorter than the
/// `max_chars` of `limits` and `max_tokens`, else its last `trimmed_chars`, within three quarters
/// of `max_tokens`.
pub(super) fn recent_text(text: &str, limits: TextLimits, max_tokens: TokenCount) -> &str {
    if text.chars().count() < limits.max_chars && estimated_tokens(text) < max_tokens {
        return text;
    }
    let trimmed_tokens = TokenCount(max_tokens.0 / 4 * 3);
    last_tokens(last_chars(text, limits.trimmed_chars), trimmed_tokens)
}

/// Returns the step of `text` for a new pick of the examples: 0 below `step_tokens` estimated
/// tokens, then one more each time the text doubles.
fn example_step_of(text: &str, step_tokens: u32) -> u32 {
    let steps = estimated_tokens(text).0 / step_tokens;
    steps.checked_ilog2().map_or(0, |doublings| doublings + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_step_starts_at_sixteen_tokens_and_grows_each_time_the_text_doubles() {
        let texts = [
            String::new(),
            "abc ".repeat(11),
            "abc ".repeat(12),
            "abc ".repeat(23),
            "abc ".repeat(24),
            "abc ".repeat(48),
        ];

        let steps = texts.map(|text| example_step_of(&text, EXAMPLE_STEP_TOKENS));

        assert_eq!(steps, [0, 0, 1, 1, 2, 3]);
    }
}
