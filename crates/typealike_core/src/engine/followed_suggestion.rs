//! Follows the suggestion of one completion to its end, for the suggestion log.

use std::mem;

use crate::log_facts::{FirstWord, LogFact, SuggestionKind, SuggestionOutcome};
use crate::suggestion_log::SuggestionLog;

use super::Engine;
use super::offer::Offer;
use super::suggestion::{is_word_character, split_next_part};
use super::{OfferSource, WordFix};

/// The suggestion of one completion, and what the user did with it so far.
pub(super) struct FollowedSuggestion {
    source: OfferSource,
    kind: SuggestionKind,
    /// The whole suggestion, also the part that is before the caret now.
    text: String,
    early_chars: usize,
    typed_chars: usize,
    accepted_chars: usize,
    /// The last typed character that did not continue `text`.
    other: Option<char>,
    was_visible: bool,
    is_answered: bool,
}

impl FollowedSuggestion {
    /// Follows the suggestion `text` of the request `source`, whose first `early_chars` the user
    /// typed before it came.
    fn new(source: OfferSource, kind: SuggestionKind, text: String, early_chars: usize) -> Self {
        Self {
            source,
            kind,
            text,
            early_chars,
            typed_chars: 0,
            accepted_chars: 0,
            other: None,
            was_visible: false,
            is_answered: false,
        }
    }

    fn taken_chars(&self) -> usize {
        self.early_chars + self.typed_chars + self.accepted_chars
    }

    /// Makes `text` the whole suggestion, of which `taken_chars` are before the caret.
    fn grow(&mut self, text: String, taken_chars: usize) {
        self.typed_chars = taken_chars.saturating_sub(self.early_chars + self.accepted_chars);
        self.text = text;
        self.other = None;
    }

    fn on_typed(&mut self, character: char) {
        if self.text.chars().nth(self.taken_chars()) == Some(character) {
            self.typed_chars += 1;
        } else {
            self.other = Some(character);
        }
    }

    fn outcome(&self) -> SuggestionOutcome {
        SuggestionOutcome {
            kind: self.kind,
            first_word: self.first_word(),
            suggested_chars: self.text.chars().count(),
            early_chars: self.early_chars,
            typed_chars: self.typed_chars,
            accepted_chars: self.accepted_chars,
            was_visible: self.was_visible,
            is_answered: self.is_answered,
        }
    }

    fn first_word(&self) -> FirstWord {
        let (part, _) = split_next_part(&self.text);
        let word = part.trim_end_matches(|character| !is_word_character(character));
        let first_part = if word.is_empty() { part } else { word };
        let word_end = first_part.chars().count();
        let is_made_longer = self.taken_chars() == word_end && self.other.is_some_and(is_word_character);
        if self.taken_chars() >= word_end && !is_made_longer {
            FirstWord::Right
        } else if self.other.is_some() {
            FirstWord::TypedOtherwise
        } else {
            FirstWord::NotFinished
        }
    }
}

impl Engine {
    /// Collects the facts for the suggestion log from now on when `suggestion_log` is on.
    pub(crate) fn use_suggestion_log(&mut self, suggestion_log: SuggestionLog) {
        self.suggestion_log = suggestion_log;
    }

    /// Returns the facts that the engine collected since the last call. A suggestion that ended
    /// since then gives its outcome.
    pub(crate) fn take_log_facts(&mut self) -> Vec<LogFact> {
        if self.has_followed_suggestion_ended() {
            let ended = self.followed_suggestion.take();
            self.log_facts
                .extend(ended.map(|suggestion| LogFact::SuggestionOutcome(suggestion.outcome())));
        }
        mem::take(&mut self.log_facts)
    }

    /// Whether the offer is no longer the suggestion that the engine follows. A suggestion whose
    /// text is before the caret goes on while its completion runs, because more words can come.
    fn has_followed_suggestion_ended(&self) -> bool {
        self.followed_suggestion.as_ref().is_some_and(|suggestion| {
            suggestion.source != self.offer_source || matches!(self.offer, Offer::Idle | Offer::Waiting)
        })
    }

    /// Follows the ghost text of the completion of the newest request after a change. A ghost text
    /// that is empty now keeps the suggestion as it was.
    pub(super) fn follow_ghost_text(&mut self) {
        let Offer::Growing { typed, shown, .. } = &self.offer else {
            return;
        };
        if !self.suggestion_log.is_on() || shown.is_empty() {
            return;
        }
        let text = format!("{typed}{shown}");
        let taken_chars = typed.chars().count();
        match &mut self.followed_suggestion {
            Some(suggestion) if suggestion.source == self.offer_source => suggestion.grow(text, taken_chars),
            followed => {
                *followed = Some(FollowedSuggestion::new(
                    self.offer_source,
                    SuggestionKind::Text,
                    text,
                    taken_chars,
                ));
            }
        }
    }

    /// Notes that the completion of the newest request answered, and follows its fix, if any. The
    /// answer of a preparation can come while an older fix shows, which goes on.
    pub(super) fn follow_answer(&mut self) {
        let is_followed = self
            .followed_suggestion
            .as_ref()
            .is_some_and(|suggestion| suggestion.source == self.offer_source);
        if let Offer::Fix(fix) = &self.offer
            && self.suggestion_log.is_on()
            && !is_followed
        {
            let text = format!("{}{}", fix.word, fix.rest);
            self.followed_suggestion = Some(FollowedSuggestion::new(
                self.offer_source,
                SuggestionKind::Fix,
                text,
                0,
            ));
        }
        if let Some(suggestion) = &mut self.followed_suggestion {
            suggestion.is_answered = true;
        }
    }

    /// Notes that the user typed `character` while the followed suggestion waits after the caret.
    /// A character after a fix is no part of it.
    pub(super) fn follow_typed(&mut self, character: char) {
        if let Some(suggestion) = &mut self.followed_suggestion
            && !matches!(self.offer, Offer::Fix(_))
        {
            suggestion.on_typed(character);
        }
    }

    /// Notes that Tab typed `part` of the followed suggestion.
    pub(super) fn follow_accepted(&mut self, part: &str) {
        if let Some(suggestion) = &mut self.followed_suggestion {
            suggestion.accepted_chars += part.chars().count();
        }
    }

    /// Notes that Tab replaced the typo of `fix`, which can hold the signs that the user typed after
    /// the typo.
    pub(super) fn follow_accepted_fix(&mut self, fix: &WordFix) {
        if let Some(suggestion) = &mut self.followed_suggestion {
            suggestion.text = format!("{}{}", fix.word, fix.rest);
            suggestion.accepted_chars = fix.word.chars().count();
        }
    }

    /// Notes that the ghost text of the offer is on the screen.
    pub(crate) fn note_visible_suggestion(&mut self) {
        if let Some(suggestion) = &mut self.followed_suggestion {
            suggestion.was_visible = true;
        }
    }
}
