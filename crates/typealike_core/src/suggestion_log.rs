//! Whether the suggestion log takes the records of this run, and the mask of the typed text that no
//! record can hold.

use std::borrow::Cow;
use std::sync::OnceLock;

use crate::key::Key;

/// The state of the suggestion log for this run, which the bin sets once when it starts the logs.
static STATE_OF_RUN: OnceLock<SuggestionLog> = OnceLock::new();

/// Whether the suggestion log takes the records of this run. Only a build with the
/// `suggestion-log` feature can turn it on, and only when the file of the log exists at start.
///
/// The code that collects a record asks [`SuggestionLog::of_run`] first, so that it does no work
/// while the log is off. The state is one value for the whole process, because that code runs in
/// many crates and threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionLog {
    /// No record goes to the suggestion log.
    Off,
    /// The records go to the suggestion log.
    On,
}

impl SuggestionLog {
    /// The state of this run: the state that [`SuggestionLog::set_for_run`] set, else `Off`.
    #[must_use]
    pub fn of_run() -> Self {
        STATE_OF_RUN.get().copied().unwrap_or(Self::Off)
    }

    /// Sets this state as the state of the run. Only the first call sets it: the bin calls it once,
    /// before it starts the other threads.
    pub fn set_for_run(self) {
        // A later call cannot change the state that the code of the run already read.
        let _ = STATE_OF_RUN.set(self);
    }

    /// Whether the records go to the suggestion log.
    #[must_use]
    pub fn is_on(self) -> bool {
        self == Self::On
    }
}

/// What a record holds in place of each masked character.
const MASK: char = '•';

/// How a record holds the text of a session. A terminal does not show the characters that the user
/// types at the prompt for a password, so a record holds the text only after core knows that the
/// field shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoggedText {
    /// The text as it is.
    #[default]
    Plain,
    /// A mark in place of each character.
    Masked,
}

impl LoggedText {
    /// Returns `text` as a record holds it.
    ///
    /// ```
    /// use typealike_core::LoggedText;
    ///
    /// assert_eq!(LoggedText::Plain.of("maple"), "maple");
    /// assert_eq!(LoggedText::Masked.of("maple"), "•••••");
    /// ```
    #[must_use]
    pub fn of(self, text: &str) -> Cow<'_, str> {
        match self {
            Self::Plain => Cow::Borrowed(text),
            Self::Masked => Cow::Owned(text.chars().map(|_| MASK).collect()),
        }
    }
}

/// The number of characters at the end of a prompt that a record holds masked: the text of the
/// field, when it can have typed characters that the field does not show. Zero masks nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MaskedChars(pub usize);

impl MaskedChars {
    /// Returns `prompt` as a record holds it, with a mark in place of each masked character.
    ///
    /// ```
    /// use typealike_core::MaskedChars;
    ///
    /// assert_eq!(MaskedChars(3).mask_end_of("Text: map"), "Text: •••");
    /// ```
    #[must_use]
    pub fn mask_end_of(self, prompt: &str) -> String {
        let plain_chars = prompt.chars().count().saturating_sub(self.0);
        prompt
            .chars()
            .enumerate()
            .map(|(index, character)| if index < plain_chars { character } else { MASK })
            .collect()
    }

    /// How a record holds the other text of the request and the text of its answer, which can
    /// repeat the masked characters.
    #[must_use]
    pub fn logged_text(self) -> LoggedText {
        if self.0 == 0 {
            LoggedText::Plain
        } else {
            LoggedText::Masked
        }
    }
}

/// Returns `key` as a record holds it: a key that types a character does not name the character,
/// because the key can be a part of a password.
pub(crate) fn logged_key(key: Key) -> Key {
    match key {
        Key::Char(_) => Key::Char(MASK),
        _ => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_keeps_the_first_state_that_the_bin_sets() {
        SuggestionLog::On.set_for_run();
        SuggestionLog::Off.set_for_run();

        let state = SuggestionLog::of_run();

        assert_eq!(state, SuggestionLog::On);
    }

    #[test]
    fn mask_covers_only_the_characters_at_the_end_of_the_prompt() {
        let prompts = [0, 4, 40].map(|chars| MaskedChars(chars).mask_end_of("Text:\nño 7"));

        assert_eq!(prompts, ["Text:\nño 7", "Text:\n••••", "••••••••••"]);
    }

    #[test]
    fn logged_key_names_no_typed_character() {
        let keys = [Key::Char('q'), Key::Enter, Key::Tab].map(logged_key);

        assert_eq!(keys, [Key::Char('•'), Key::Enter, Key::Tab]);
    }
}
