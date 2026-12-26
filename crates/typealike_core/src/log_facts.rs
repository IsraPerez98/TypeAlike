//! The facts that only the suggestion log needs: what became of each suggestion. Core collects them
//! only while the log is on, and gives them to the shell, which writes their records. No fact
//! changes a suggestion or a prompt.

/// A fact for the suggestion log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogFact {
    /// A suggestion ended.
    SuggestionOutcome(SuggestionOutcome),
}

/// What became of the suggestion of one completion, from its first ghost text to its end. The parts
/// of a completion and its answer give one outcome. A phrase of the writer and a suggestion that a
/// Backspace shows again come without a completion, so they give none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuggestionOutcome {
    /// Whether the suggestion added text or fixed a typo.
    pub kind: SuggestionKind,
    /// Whether the first word of the suggestion was the word of the user.
    pub first_word: FirstWord,
    /// The characters of the whole suggestion.
    pub suggested_chars: usize,
    /// The characters of the suggestion that the user typed after the request and before the first
    /// ghost text.
    pub early_chars: usize,
    /// The characters of the suggestion that the user typed after its first ghost text.
    pub typed_chars: usize,
    /// The characters of the suggestion that Tab typed.
    pub accepted_chars: usize,
    /// Whether the suggestion was on the screen.
    pub was_visible: bool,
    /// Whether the completion answered before the end. Else the suggestion had only parts of it.
    pub is_answered: bool,
}

/// What a suggestion does to the text before the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    /// It adds text.
    Text,
    /// It replaces a typo.
    Fix,
}

/// What the user did with the first word of a suggestion, or with the rest of the word at the caret
/// when the suggestion starts inside that word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstWord {
    /// The user typed the word to its end or took it with Tab, and the next typed character did not
    /// make it longer. When the suggestion ends with the word, no later character counts.
    Right,
    /// The user typed another character in the word, or one that made it longer. A letter in the
    /// other case is another character.
    TypedOtherwise,
    /// The suggestion ended before one of these, such as at a Backspace, a click or a new prompt. A
    /// fix that Tab did not take also counts here.
    NotFinished,
}
