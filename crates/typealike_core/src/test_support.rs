//! The requests, completions, builders and lookups that the tests of several modules share.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::app::{BadgeView, Status};
use crate::desktop::{ReadArea, ScreenSource, Timestamp, TreeRead};
use crate::history::HistoryEntry;
use crate::hub::ModelFile;
use crate::inference::{
    Completion, DictionaryGuesses, InferenceError, InferenceRequest, LogProbability, NextWordBias, Prompt,
    SentenceEnd, TokenCount, TypoCheck,
};
use crate::localization::{Translations, UiLanguage};
use crate::prompt::framed_prompt;
use crate::settings::{HistoryApp, HistoryScope, ScreenTextApp, Settings, SuggestionApp, SuggestionSite};
use crate::settings_window::view::{ControlId, Page, Row, SettingsInput};
use crate::spelling::SpellChecker;
use crate::suggestion_log::MaskedChars;

mod writing_rules;

pub(crate) use writing_rules::{UiText, writing_rule_breaks};

/// The texts of the UI in English, the language of the source texts.
/// A read of the accessibility tree that keeps the whole window.
pub(crate) const WINDOW_TREE_READ: ScreenSource = ScreenSource::Accessibility(TreeRead {
    area: ReadArea::Window,
});

pub(crate) fn english() -> Translations {
    Translations::new(UiLanguage::English)
}

pub(crate) fn active_badge() -> BadgeView {
    BadgeView {
        status: Status::Active,
        label: "TypeAlike".to_owned(),
        frame: None,
    }
}

pub(crate) fn paused_badge() -> BadgeView {
    BadgeView {
        status: Status::Paused,
        label: "TypeAlike (paused)".to_owned(),
        frame: None,
    }
}

pub(crate) fn off_badge() -> BadgeView {
    BadgeView {
        status: Status::Paused,
        label: "TypeAlike (off here)".to_owned(),
        frame: None,
    }
}

/// The request of a completion without word bias, which a test changes where its settings differ
/// from the default settings.
pub(crate) struct ExpectedRequest {
    pub(crate) prompt: Prompt,
    pub(crate) max_tokens: TokenCount,
    pub(crate) min_log_probability: Option<LogProbability>,
    pub(crate) typo_check: TypoCheck,
    pub(crate) finished_word_fix: Option<LogProbability>,
    pub(crate) sentence_end: SentenceEnd,
    pub(crate) dictionary_guesses: DictionaryGuesses,
}

impl ExpectedRequest {
    /// The request that the default settings give for `text_before` after the frame and `lines`.
    pub(crate) fn framed(lines: &[&str], text_before: &str) -> Self {
        let settings = Settings::default();
        Self {
            prompt: framed_prompt(lines, text_before),
            max_tokens: settings.suggestion_length_in_use().max_tokens(),
            min_log_probability: Some(settings.suggestion_length_in_use().tail_cut()),
            typo_check: settings.typo_check(),
            finished_word_fix: None,
            sentence_end: settings.sentence_end,
            dictionary_guesses: DictionaryGuesses::default(),
        }
    }
}

impl From<ExpectedRequest> for InferenceRequest {
    fn from(expected: ExpectedRequest) -> Self {
        Self::Complete {
            prompt: expected.prompt,
            max_tokens: expected.max_tokens,
            word_bias: None,
            next_word_bias: NextWordBias::default(),
            min_log_probability: expected.min_log_probability,
            typo_check: expected.typo_check,
            finished_word_fix: expected.finished_word_fix,
            sentence_end: expected.sentence_end,
            line_after: String::new(),
            dictionary_guesses: expected.dictionary_guesses,
            masked_chars: MaskedChars::default(),
        }
    }
}

/// The request for a suggestion with the default settings, after the `lines` of the preface and
/// `text_before`.
pub(crate) fn suggestion_request(lines: &[&str], text_before: &str) -> InferenceRequest {
    ExpectedRequest::framed(lines, text_before).into()
}

/// The request for a suggestion with the default settings, after the `lines` of the preface and
/// `text_before`, which also checks the finished word before its last typed space for a typo.
pub(crate) fn word_checking_request(lines: &[&str], text_before: &str) -> InferenceRequest {
    ExpectedRequest {
        finished_word_fix: Settings::default().typo_check().min_log_probability(),
        ..ExpectedRequest::framed(lines, text_before)
    }
    .into()
}

/// The request for a suggestion after `text_before` without the typo rule, as with a dictionary
/// when its last word has fewer than 3 characters or the dictionary knows it.
pub(crate) fn request_without_typo_rule(lines: &[&str], text_before: &str) -> InferenceRequest {
    ExpectedRequest {
        typo_check: TypoCheck::Off,
        finished_word_fix: None,
        ..ExpectedRequest::framed(lines, text_before)
    }
    .into()
}

/// The request that only decodes the prompt with the `lines` of the preface and `text_before`.
pub(crate) fn preparation_request(lines: &[&str], text_before: &str) -> InferenceRequest {
    InferenceRequest::Complete {
        prompt: framed_prompt(lines, text_before),
        max_tokens: TokenCount(0),
        word_bias: None,
        next_word_bias: NextWordBias::default(),
        min_log_probability: None,
        typo_check: TypoCheck::Off,
        finished_word_fix: None,
        sentence_end: SentenceEnd::Continue,
        line_after: String::new(),
        dictionary_guesses: DictionaryGuesses::default(),
        masked_chars: MaskedChars::default(),
    }
}

/// `request` with the last `chars` characters of its prompt masked in the suggestion log.
pub(crate) fn with_masked_chars(mut request: InferenceRequest, chars: usize) -> InferenceRequest {
    if let InferenceRequest::Complete { masked_chars, .. } = &mut request {
        *masked_chars = MaskedChars(chars);
    }
    request
}

#[expect(clippy::unnecessary_wraps, reason = "a completion answers with a Result")]
pub(crate) fn completion(text: &str) -> Result<Completion, InferenceError> {
    Ok(Completion {
        text: text.to_owned(),
        tokens: TokenCount(1),
        duration: Duration::ZERO,
        word_log_probabilities: Vec::new(),
        typed_log_probability: LogProbability::default(),
        correction: None,
    })
}

pub(crate) const MAIL_APP: &str = "com.apple.mail";

pub(crate) fn mail_entry(text: &str) -> HistoryEntry {
    HistoryEntry {
        text: text.to_owned(),
        app_id: MAIL_APP.to_owned(),
        domain: None,
        written_at: None,
        reply_to: Vec::new(),
        typing_context: None,
    }
}

/// Returns `entry` written at noon of the UTC day `day`.
pub(crate) fn on_day(entry: HistoryEntry, day: u64) -> HistoryEntry {
    HistoryEntry {
        written_at: Some(Timestamp(day * 86_400 + 43_200)),
        ..entry
    }
}

/// Returns the moment at `hour` of the UTC day `day`.
pub(crate) fn at_hour(day: u64, hour: u64) -> Timestamp {
    Timestamp(day * 86_400 + hour * 3600)
}

/// Returns `entries`, each written on a day of its own, in their order.
pub(crate) fn on_own_days(entries: impl IntoIterator<Item = HistoryEntry>) -> Vec<HistoryEntry> {
    entries
        .into_iter()
        .zip(1..)
        .map(|(entry, day)| on_day(entry, day))
        .collect()
}

pub(crate) fn mail_app(is_on: bool) -> ScreenTextApp {
    screen_text_app(MAIL_APP, "Mail", is_on)
}

pub(crate) fn mail_history_app(scope: HistoryScope) -> HistoryApp {
    history_app(MAIL_APP, "Mail", scope)
}

impl Page {
    /// The row whose control is `id`.
    pub(crate) fn row(&self, id: &str) -> Option<&Row> {
        self.sections
            .iter()
            .flat_map(|section| &section.rows)
            .find(|row| row.id().is_some_and(|row_id| row_id.as_str() == id))
    }
}

pub(crate) fn toggled(id: &str, is_on: bool) -> SettingsInput {
    SettingsInput::Toggled {
        id: ControlId::from(id.to_owned()),
        is_on,
    }
}

pub(crate) fn picked(id: &'static str, index: usize) -> SettingsInput {
    SettingsInput::Picked {
        id: ControlId::new(id),
        index,
    }
}

pub(crate) fn model_file(name: &str) -> ModelFile {
    ModelFile {
        repo: "owner/repo".to_owned(),
        name: name.to_owned(),
    }
}

pub(crate) fn screen_text_app(app_id: &str, app_name: &str, is_on: bool) -> ScreenTextApp {
    ScreenTextApp {
        app_id: app_id.to_owned(),
        app_name: app_name.to_owned(),
        app_path: None,
        is_on,
    }
}

pub(crate) fn history_app(app_id: &str, app_name: &str, scope: HistoryScope) -> HistoryApp {
    HistoryApp {
        app_id: app_id.to_owned(),
        app_name: app_name.to_owned(),
        app_path: None,
        scope,
    }
}

pub(crate) fn suggestion_app(app_id: &str, app_name: &str, is_on: bool) -> SuggestionApp {
    SuggestionApp {
        app_id: app_id.to_owned(),
        app_name: app_name.to_owned(),
        app_path: None,
        is_on,
    }
}

pub(crate) fn suggestion_site(host: &str, is_on: bool) -> SuggestionSite {
    SuggestionSite {
        host: host.to_owned(),
        is_on,
    }
}

/// A dictionary that knows each word but the `unknown` ones, and each start of a word but the
/// `unknown_starts`. It offers the `guesses` of a word in place of it. It counts the words and the
/// starts that it checks, the starts alone, and the words that it gives guesses for.
#[derive(Debug, Default)]
pub(crate) struct FakeSpellChecker {
    pub(crate) unknown: Vec<&'static str>,
    pub(crate) unknown_starts: Vec<&'static str>,
    pub(crate) guesses: Vec<(&'static str, Vec<&'static str>)>,
    pub(crate) checked_words: Rc<Cell<usize>>,
    pub(crate) checked_starts: Rc<Cell<usize>>,
    pub(crate) guessed_words: Rc<Cell<usize>>,
}

impl FakeSpellChecker {
    pub(crate) fn without(unknown: &[&'static str]) -> Self {
        Self {
            unknown: unknown.to_vec(),
            ..Self::default()
        }
    }
}

impl SpellChecker for FakeSpellChecker {
    fn is_known_word(&self, word: &str) -> bool {
        self.checked_words.set(self.checked_words.get() + 1);
        !self.unknown.contains(&word)
    }

    fn is_word_start(&self, letters: &str) -> bool {
        self.checked_words.set(self.checked_words.get() + 1);
        self.checked_starts.set(self.checked_starts.get() + 1);
        !self.unknown_starts.contains(&letters)
    }

    fn guesses(&self, word: &str) -> Vec<String> {
        self.guessed_words.set(self.guessed_words.get() + 1);
        self.guesses
            .iter()
            .filter(|(guessed, _)| *guessed == word)
            .flat_map(|(_, guesses)| guesses.iter().map(|&guess| guess.to_owned()))
            .collect()
    }
}
