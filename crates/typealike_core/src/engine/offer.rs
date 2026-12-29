//! Grows the suggestion from the completions and tracks what the ghost text offers.

use std::mem;

use crate::inference::{Completion, Correction, InferenceError, LogProbability, TypoCheck};
use crate::settings::TypoFix;

use super::spelling::{DictionaryFix, WrittenWords, known_start, starts_screen_word, typed_letters_fix};
use super::suggestion::{
    before_frame_copy_start, complete_words, hiding_rule, hiding_rule_after_typed, is_bad_suggestion,
    suggestion_after, suggestion_after_typed, through_finished_word, typed_after_word, word_fix,
};
use super::{Engine, HidingRule, Reaction, WordFix};

/// Why the answer of a completion with text shows no ghost text, when no rule hid its suggestion
/// ([`HidingRule`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoGhostReason {
    /// A newer request runs, or waits for the turn after its key, so only the completion of that
    /// request can show.
    NewerRequest,
    /// The answer asked for a new completion: again without the typo rule, with the typo rule,
    /// with the guesses of the dictionary, or for the text that the user typed or accepted since
    /// the request. The ghost text of that completion shows.
    AskedAgain,
    /// No suggestion waited for the answer, because a key, a click or a move of the focus ended it
    /// first, such as Enter, Escape or a key that ends the session.
    SuggestionEnded,
    /// The answer gives no ghost text: it has no text on the line of the caret, or it fixes a typo
    /// with a fix that cannot show.
    NothingToShow,
    /// The ghost text of the answer waited for the caret, and a key, a click or a move of the focus
    /// hid it before the caret settled.
    HiddenBeforeDraw,
    /// The ghost text of the answer waited for the caret, but each look at the caret gave it no
    /// place, such as selected text after the caret or a caret far from its field. Then a key, a
    /// click or a move of the focus ended the wait.
    NoPlaceAtCaret,
}

#[derive(Default)]
pub(super) enum Offer {
    #[default]
    Idle,
    /// The request at the caret waits for the turn after the key ([`Engine::on_guess_turn`]),
    /// because the dictionary must give new guesses for it first.
    Waiting,
    /// The completion of the newest request runs, and its parts grow the ghost text.
    Growing {
        /// The text that the user typed or accepted after the request, which continues `added`.
        typed: String,
        /// The ghost text after `typed`, which is empty before the first part.
        shown: String,
        /// The text that the completion added so far after the text of the request, also the
        /// text that the ghost text does not show yet.
        added: String,
        /// The typo check of the request.
        typo_check: TypoCheck,
        /// The minimum for the finished word before the last typed space, when the request checks
        /// that word for a typo.
        finished_word_fix: Option<LogProbability>,
        /// What the request does with typed letters that the dictionary knows as a word.
        known_word: KnownWord,
        /// What the dictionary gave this request. With a fix of the accents, the completion shows
        /// as this fix, and its parts do not show.
        dictionary_fix: DictionaryFix,
    },
    Shown(String),
    /// The fix of a typo before the caret.
    Fix(WordFix),
}

/// The step of the requests for typed letters that the dictionary knows as a word. A typo there,
/// such as "Snit" for "Sintra", needs two requests: one with the typo rule for the fix, and one
/// without it for the suggestion. The fix shows only when the request without the rule continues
/// the letters but gives no ghost text.
#[derive(Default)]
pub(super) enum KnownWord {
    /// The first request for the letters.
    #[default]
    First,
    /// The request without the rule after a request with the rule took the letters for a typo,
    /// with the fix that it gave, if any.
    WithoutRule(Option<WordFix>),
    /// The request with the rule after a request without it, for letters that the dictionary of
    /// the text knows. It asks nothing again.
    WithRule,
}

impl Offer {
    /// Returns the ghost text, which is empty when none shows.
    pub(super) fn shown(&self) -> &str {
        match self {
            Self::Idle | Self::Waiting | Self::Fix(_) => "",
            Self::Growing { shown, .. } | Self::Shown(shown) => shown,
        }
    }

    /// Records that `taken`, the start of the ghost text, is now before the caret, and that
    /// `rest` stays as the ghost text.
    pub(super) fn take(&mut self, taken: &str, rest: &str) {
        match self {
            Self::Growing { typed, shown, .. } => {
                typed.push_str(taken);
                rest.clone_into(shown);
            }
            Self::Idle | Self::Waiting | Self::Shown(_) | Self::Fix(_) => {
                *self = if rest.is_empty() {
                    Self::Idle
                } else {
                    Self::Shown(rest.to_owned())
                };
            }
        }
    }

    /// Whether the newest request continues a fix of the accents of the finished word before the
    /// caret.
    fn has_accent_fix(&self) -> bool {
        matches!(
            self,
            Self::Growing {
                dictionary_fix: DictionaryFix::Accent(_),
                ..
            }
        )
    }

    /// Returns the reaction that shows the ghost text, or hides it when it is empty.
    pub(super) fn reaction(&self) -> Reaction {
        if let Self::Fix(fix) = self {
            return Reaction::ShowFix(fix.clone());
        }
        match self.shown() {
            "" => Reaction::Hide,
            shown => Reaction::Show(shown.to_owned()),
        }
    }

    /// Returns what stays after the newest completion ends: the ghost text or the fix, else
    /// nothing.
    fn settle(self) -> Self {
        match self {
            Self::Growing { shown, .. } | Self::Shown(shown) if !shown.is_empty() => Self::Shown(shown),
            Self::Fix(fix) => Self::Fix(fix),
            Self::Waiting => Self::Waiting,
            Self::Idle | Self::Growing { .. } | Self::Shown(_) => Self::Idle,
        }
    }
}

impl Engine {
    /// Handles the completion of the oldest [`Reaction::Request`] that has no completion yet.
    /// Only the completion of the newest request can show, and none while a request waits for the
    /// turn after the key. When the user typed or accepted text after the newest request and its
    /// completion gives no ghost text after that text, it returns what a typed key gets, because
    /// the completion ended before the text that the user waits for. A failed completion gets
    /// nothing. Notes why the answer shows no ghost text, when no rule hid it.
    pub(crate) fn on_completion(&mut self, result: Result<Completion, InferenceError>) -> Reaction {
        self.unanswered_requests = self.unanswered_requests.saturating_sub(1);
        self.hiding_rule = None;
        if self.unanswered_requests > 0 || matches!(self.offer, Offer::Waiting) {
            self.no_ghost_reason = Some(NoGhostReason::NewerRequest);
            return self.offer.reaction();
        }
        if let Ok(completion) = &result {
            self.note_checked_word();
            self.note_copy(completion);
        }
        let reason_if_hidden = if matches!(self.offer, Offer::Idle) {
            NoGhostReason::SuggestionEnded
        } else {
            NoGhostReason::NothingToShow
        };
        let is_answered = result.is_ok();
        let reaction = self.answer_completion(result);
        if is_answered {
            self.follow_answer();
        }
        if let (Offer::Fix(fix), Some(session)) = (&self.offer, &mut self.session)
            && !typed_after_word(&fix.typo).is_empty()
        {
            session.checked_word.clear();
        }
        self.no_ghost_reason = match reaction {
            Reaction::Request(_) | Reaction::RequestAfterKey => Some(NoGhostReason::AskedAgain),
            Reaction::Hide if self.hiding_rule.is_none() => Some(reason_if_hidden),
            Reaction::Hide
            | Reaction::Show(_)
            | Reaction::ShowFix(_)
            | Reaction::Accept { .. }
            | Reaction::Replace { .. }
            | Reaction::Swallow
            | Reaction::PauseField => None,
        };
        reaction
    }

    /// Notes the finished word that the newest request checked for a typo, so that the next
    /// requests do not check it again.
    fn note_checked_word(&mut self) {
        let (
            Some(session),
            Offer::Growing {
                typed,
                finished_word_fix: Some(_),
                ..
            },
        ) = (&mut self.session, &self.offer)
        else {
            return;
        };
        let through_word = session
            .text_before
            .strip_suffix(typed.as_str())
            .and_then(through_finished_word);
        if let Some(through_word) = through_word {
            session.checked_word = through_word.to_owned();
        }
    }

    /// Handles the completion of the newest request, as [`Engine::on_completion`] tells.
    fn answer_completion(&mut self, result: Result<Completion, InferenceError>) -> Reaction {
        let result = result.map(|completion| self.with_accent_fix(completion));
        if let Ok(completion) = &result
            && self.has_typo_in_known_letters(completion)
        {
            return self.request_without_typo_rule(completion);
        }
        if let Ok(completion) = &result
            && let Some((typo_check, guesses)) = self.guesses_after_typo_stop(completion)
        {
            return self.request_with_fix(typo_check, None, guesses);
        }
        if let Ok(completion) = &result
            && self.has_typo_stop_in_screen_word(completion)
        {
            return self.request_completion(TypoCheck::Off, None);
        }
        let has_typed = matches!(&self.offer, Offer::Growing { typed, .. } if !typed.is_empty());
        let is_answered = result.is_ok();
        match result {
            Ok(Completion {
                correction: None,
                text,
                typed_log_probability,
                ..
            }) => {
                if let Some(reaction) = self.grow_or_fix_known_word(&text, typed_log_probability) {
                    return reaction;
                }
            }
            Ok(Completion {
                correction: Some(correction),
                text,
                ..
            }) => match self.fix_of(&correction, &text) {
                Some(fix) => self.offer = Offer::Fix(fix),
                None if !has_typed && !typed_after_word(&correction.typed).is_empty() => {
                    return self.request_completion(TypoCheck::Off, None);
                }
                None => {}
            },
            Err(_) => {}
        }
        self.offer = mem::take(&mut self.offer).settle();
        if is_answered && has_typed && matches!(self.offer, Offer::Idle) {
            return self.suggest();
        }
        self.offer.reaction()
    }

    /// Returns `completion` of the newest request with the fix of the accents that the prompt of
    /// that request holds, if any.
    fn with_accent_fix(&self, completion: Completion) -> Completion {
        match &self.offer {
            Offer::Growing {
                dictionary_fix: DictionaryFix::Accent(fix),
                ..
            } => Completion {
                correction: Some(fix.clone()),
                ..completion
            },
            _ => completion,
        }
    }

    /// Asks again without the typo rule, after the `completion` of the newest request took known
    /// letters for a typo. The new request keeps the fix of that completion, unless the user typed
    /// a space after the word, because the new request then starts the next word.
    fn request_without_typo_rule(&mut self, completion: &Completion) -> Reaction {
        let fix = completion
            .correction
            .as_ref()
            .filter(|correction| typed_after_word(&correction.typed).is_empty())
            .and_then(|correction| self.fix_of(correction, &completion.text));
        self.request_with_known_word(TypoCheck::Off, KnownWord::WithoutRule(fix))
    }

    /// Requests a completion of the text before the caret with `typo_check`, as the `known_word`
    /// step of the requests for typed letters that the dictionary knows.
    fn request_with_known_word(&mut self, typo_check: TypoCheck, known_word: KnownWord) -> Reaction {
        let reaction = self.request_completion(typo_check, None);
        if let Offer::Growing { known_word: step, .. } = &mut self.offer {
            *step = known_word;
        }
        reaction
    }

    /// Grows the ghost text from `text`, the completion of the newest request. When that request
    /// continues typed letters that the dictionary knows in `text` and shows nothing, the fix of
    /// the request with the typo rule shows: the fix that an earlier request kept, else the fix of
    /// a new request with the rule, which this returns. A request with [`TypoCheck::FixOnly`] that
    /// shows nothing for typed letters less likely than its minimum (`typed_log_probability`),
    /// which the dictionary does not know as the start of a word, asks again with the guesses of
    /// the dictionary, as after a stop for a typo.
    fn grow_or_fix_known_word(
        &mut self,
        text: &str,
        typed_log_probability: LogProbability,
    ) -> Option<Reaction> {
        let step = match &mut self.offer {
            Offer::Growing {
                typed,
                typo_check,
                known_word,
                ..
            } if typed.is_empty() => Some((*typo_check, mem::take(known_word))),
            _ => None,
        };
        self.grow(text);
        let continues_without_ghost_text =
            self.offer.shown().is_empty() && text.starts_with(char::is_alphabetic);
        match step.filter(|_| continues_without_ghost_text)? {
            (_, KnownWord::WithoutRule(Some(fix))) => {
                self.offer = Offer::Fix(fix);
                None
            }
            (TypoCheck::Off, KnownWord::First) if self.has_known_word_without_typo_rule() => {
                Some(self.request_with_known_word(self.typo_check_now(), KnownWord::WithRule))
            }
            (TypoCheck::FixOnly(min), _) if typed_log_probability < min => {
                let (dictionary, session) = (self.dictionary.as_mut()?, self.session.as_ref()?);
                if dictionary.knows_typed_start(&session.text_before) {
                    return None;
                }
                match typed_letters_fix(dictionary, &session.text_before) {
                    DictionaryFix::None => None,
                    guesses => Some(self.request_with_fix(TypoCheck::Fix(min), None, guesses)),
                }
            }
            _ => None,
        }
    }

    /// Whether the typo rule is on, and the request for the text before the caret has no typo
    /// rule because a dictionary of the text knows its last word.
    fn has_known_word_without_typo_rule(&mut self) -> bool {
        let typo_check = self.typo_check_now();
        let (Some(dictionary), Some(session)) = (self.dictionary.as_mut(), self.session.as_ref()) else {
            return false;
        };
        typo_check != TypoCheck::Off && dictionary.needs_no_typo_check(&session.text_before)
    }

    /// Whether the `completion` of the newest request, with nothing typed since, stopped for a typo
    /// in typed letters that the dictionary knows as a word or the start of a word, or fixed a
    /// known word or fewer than 5 letters at the caret that start a known word. A request with
    /// [`TypoCheck::FixOnly`] does not stop for a typo.
    fn has_typo_in_known_letters(&mut self, completion: &Completion) -> bool {
        let Offer::Growing {
            typed,
            typo_check,
            known_word,
            ..
        } = &self.offer
        else {
            return false;
        };
        if matches!(known_word, KnownWord::WithRule) {
            return false;
        }
        let Some(min) = typo_check.min_log_probability().filter(|_| typed.is_empty()) else {
            return false;
        };
        let (Some(dictionary), Some(session)) = (self.dictionary.as_mut(), self.session.as_ref()) else {
            return false;
        };
        let text_before = &session.text_before;
        let Some(correction) = &completion.correction else {
            let is_typo_stop =
                !matches!(typo_check, TypoCheck::FixOnly(_)) && completion.typed_log_probability < min;
            return is_typo_stop && dictionary.knows_typed_start(text_before);
        };
        let after_word = typed_after_word(&correction.typed);
        let is_at_caret = after_word.is_empty();
        dictionary.knows_typed_word(text_before.strip_suffix(after_word).unwrap_or(text_before))
            || (is_at_caret && dictionary.knows_short_typed_start(text_before))
    }

    /// Returns the typo check of the newest request and the guesses of the dictionary for the typed
    /// letters ([`typed_letters_fix`]), when the `completion` of that request, with nothing typed
    /// since, stopped for a typo without a fix, and the request had no help of the dictionary.
    fn guesses_after_typo_stop(&mut self, completion: &Completion) -> Option<(TypoCheck, DictionaryFix)> {
        let Offer::Growing {
            typo_check: typo_check @ TypoCheck::Fix(_),
            dictionary_fix: DictionaryFix::None,
            ..
        } = self.offer
        else {
            return None;
        };
        if !self.has_typo_stop(completion) {
            return None;
        }
        let session = self.session.as_ref()?;
        match typed_letters_fix(self.dictionary.as_mut()?, &session.text_before) {
            DictionaryFix::None => None,
            guesses => Some((typo_check, guesses)),
        }
    }

    /// Whether the `completion` of the newest request, with nothing typed since, stopped for a typo
    /// without a fix.
    fn has_typo_stop(&self, completion: &Completion) -> bool {
        let Offer::Growing {
            typed,
            typo_check: TypoCheck::Hide(min) | TypoCheck::Fix(min),
            ..
        } = &self.offer
        else {
            return false;
        };
        typed.is_empty() && completion.correction.is_none() && completion.typed_log_probability < *min
    }

    /// Whether the `completion` of the newest request stopped for a typo without a fix in typed
    /// letters that start a longer word of the screen ([`starts_screen_word`]). Never for a word of
    /// the dictionary: the request without the typo rule came first there, and showed nothing.
    fn has_typo_stop_in_screen_word(&mut self, completion: &Completion) -> bool {
        self.has_typo_stop(completion)
            && !self.has_known_word_without_typo_rule()
            && self
                .session
                .as_ref()
                .is_some_and(|session| starts_screen_word(&session.preface, &session.text_before))
    }

    /// Returns the fix that the `correction` and the added `text` of the newest request give, when
    /// the user typed nothing since the request, the text before the caret ends with the typo and
    /// the suggestion after the fixed letters is not bad. A suggestion with no word, such as a
    /// period, is not bad there, because the fixed word comes before it. The dictionary cuts that
    /// suggestion before a made-up word, and a made-up fixed word gives no fix.
    fn fix_of(&mut self, correction: &Correction, text: &str) -> Option<WordFix> {
        let is_untouched = matches!(&self.offer, Offer::Growing { typed, .. } if typed.is_empty());
        if !is_untouched || self.typo_fix == TypoFix::Off {
            return None;
        }
        let word_bias = self.session_word_bias();
        let session = self.session.as_ref()?;
        let before_typo = session.text_before.strip_suffix(correction.typed.as_str())?;
        let fixed_before = format!("{before_typo}{}", correction.fixed);
        let suggestion = suggestion_after(&fixed_before, text, &session.text_after).unwrap_or_default();
        let has_word = suggestion.chars().any(char::is_alphanumeric);
        let rule = has_word
            .then(|| hiding_rule(&suggestion, &fixed_before, &session.text_after, &session.preface))
            .flatten();
        if rule.is_some() {
            self.hiding_rule = rule;
            return None;
        }
        let written = WrittenWords {
            session,
            word_bias: word_bias.as_ref(),
            history_words: &self.history_words,
        };
        let fixed_text = format!("{}{suggestion}", correction.fixed);
        let known = known_start(self.dictionary.as_mut(), before_typo, &fixed_text, &written);
        word_fix(correction, known)
    }

    /// Handles `text`, the text that the completion of the oldest [`Reaction::Request`] added so
    /// far. Only its complete words show, and only for the newest request, unless that request
    /// continues a fix of the accents of the finished word before the caret. The last words wait
    /// while more words can make them a copy of the frame of the prompt. Returns the reaction when
    /// the ghost text changes, or `None`.
    pub(crate) fn on_partial_completion(&mut self, text: &str) -> Option<Reaction> {
        if self.unanswered_requests != 1 || self.offer.has_accent_fix() {
            return None;
        }
        self.record_partial_completion(text);
        let shown = self.before_frame_copy_start(complete_words(text));
        self.grow(shown).then(|| self.offer.reaction())
    }

    /// Returns `text`, a part of the completion of the newest request, without its last words while
    /// more words can make them a copy of a frame line of the preface of the session. A bad
    /// suggestion keeps all its words, so that it hides.
    fn before_frame_copy_start<'text>(&self, text: &'text str) -> &'text str {
        let (Some(session), Offer::Growing { typed, .. }) = (&self.session, &self.offer) else {
            return text;
        };
        let Some(context) = session.text_before.strip_suffix(typed.as_str()) else {
            return text;
        };
        let is_bad = suggestion_after_typed(
            &session.text_before,
            &session.text_after,
            typed,
            text,
            &session.preface,
        )
        .is_some_and(|rest| rest.is_empty());
        if is_bad {
            return text;
        }
        before_frame_copy_start(context, text, &session.preface)
    }

    /// Records `text`, the text that the completion of the oldest [`Reaction::Request`] added so
    /// far, when that request is the newest and continues no fix of the accents. The ghost text
    /// does not change. While the typed keys continue this text, the request keeps running.
    pub(crate) fn record_partial_completion(&mut self, text: &str) {
        if self.unanswered_requests != 1 || self.offer.has_accent_fix() {
            return;
        }
        if let Offer::Growing { added, .. } = &mut self.offer {
            text.clone_into(added);
        }
    }

    /// Whether the completion of the newest request keeps running after `character`, the last
    /// character before the caret: its added text continues the typed text with `character`, and
    /// the earlier writing gives a new request no phrase and no next words.
    pub(super) fn keeps_completion_after(&self, character: char) -> bool {
        self.is_continued_by(character) && !self.has_writer_words()
    }

    /// Whether the completion of the newest request runs and its added text, as ghost text, starts
    /// with the typed text and then `character`, the last character before the caret. A bad
    /// suggestion does not count.
    fn is_continued_by(&self, character: char) -> bool {
        let (Some(session), Offer::Growing { typed, added, .. }) = (&self.session, &self.offer) else {
            return false;
        };
        let typed = format!("{typed}{character}");
        let Some(context) = session.text_before.strip_suffix(typed.as_str()) else {
            return false;
        };
        suggestion_after(context, added, &session.text_after).is_some_and(|suggestion| {
            suggestion.starts_with(typed.as_str())
                && !is_bad_suggestion(&suggestion, context, &session.text_after, &session.preface)
        })
    }

    /// Makes the ghost text the text of `completion`, from the newest request, after the typed
    /// text, when it has text there, and keeps it in the shown suggestions of the session. A bad
    /// suggestion empties the ghost text, and the dictionary cuts it before a made-up word. Notes
    /// the rule that empties the ghost text. Returns whether the ghost text changed.
    fn grow(&mut self, completion: &str) -> bool {
        let word_bias = self.session_word_bias();
        let (Some(session), Offer::Growing { typed, shown, .. }) = (&mut self.session, &mut self.offer)
        else {
            return false;
        };
        let Some(suggestion) = suggestion_after_typed(
            &session.text_before,
            &session.text_after,
            typed,
            completion,
            &session.preface,
        ) else {
            return false;
        };
        let written = WrittenWords {
            session,
            word_bias: word_bias.as_ref(),
            history_words: &self.history_words,
        };
        let grown = known_start(
            self.dictionary.as_mut(),
            &session.text_before,
            &suggestion,
            &written,
        )
        .to_owned();
        self.hiding_rule = if suggestion.is_empty() {
            hiding_rule_after_typed(
                &session.text_before,
                &session.text_after,
                typed,
                completion,
                &session.preface,
            )
        } else {
            grown.is_empty().then_some(HidingRule::UnknownWord)
        };
        if grown == *shown {
            return false;
        }
        session.shown_suggestions.record(&session.text_before, &grown);
        *shown = grown;
        self.follow_ghost_text();
        true
    }

    /// Returns the rule that hid the suggestion of the completion of the newest request, once.
    pub(crate) fn take_hiding_rule(&mut self) -> Option<HidingRule> {
        self.hiding_rule.take()
    }

    /// Returns why the answer of the last completion shows no ghost text, once. `None` when its
    /// ghost text shows, or a rule hid its suggestion.
    pub(crate) fn take_no_ghost_reason(&mut self) -> Option<NoGhostReason> {
        self.no_ghost_reason.take()
    }

    /// Hides the ghost text, and drops the completion that runs.
    pub(crate) fn dismiss(&mut self) -> Reaction {
        self.offer = Offer::Idle;
        Reaction::Hide
    }

    /// Hides the ghost text, and forgets the shown suggestions that continue the text before the
    /// caret, so that the suggestion that the user rejected does not show again without the model.
    pub(super) fn reject(&mut self) -> Reaction {
        if let Some(session) = self.session.as_mut() {
            session.shown_suggestions.forget_at(&session.text_before);
        }
        self.dismiss()
    }

    /// Rejects the suggestion that shows, and pauses the suggestions in the field until
    /// [`end_field_pause`](Engine::end_field_pause).
    pub(super) fn pause_field(&mut self) -> Reaction {
        self.reject();
        self.is_field_paused = true;
        Reaction::PauseField
    }

    pub(super) fn show(&mut self, suggestion: String) -> Reaction {
        self.offer_source = self.offer_source.next();
        self.offer = Offer::Shown(suggestion.clone());
        Reaction::Show(suggestion)
    }
}
