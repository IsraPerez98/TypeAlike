//! Gives the fake desktop and the helpers that several groups of engine tests share.

use std::cell::Cell;
use std::time::Duration;

use crate::desktop::{CopiedText, Desktop, Field, FieldText, Surroundings, Timestamp};
use crate::engine::{AfterAccept, Engine, Reaction};
use crate::history::HistoryEntry;
use crate::key::{Key, Press};
use crate::settings::{HistoryAccess, HistoryApp, PersonalizationSettings, Settings, TextLimits, WordChoice};
use crate::test_support::{ExpectedRequest, MAIL_APP, completion, word_checking_request};

#[derive(Default)]
pub(super) struct FakeDesktop {
    pub(super) surroundings: Surroundings,
    pub(super) copied: Option<CopiedText>,
    pub(super) surroundings_reads: Cell<usize>,
    pub(super) clipboard_reads: Cell<usize>,
    pub(super) is_ghost_hidden: bool,
    pub(super) now: Option<Timestamp>,
}

impl FakeDesktop {
    pub(super) fn with_field_text(before_caret: &str) -> Self {
        Self::with_text_around(before_caret, "")
    }

    pub(super) fn with_text_around(before_caret: &str, after_caret: &str) -> Self {
        Self {
            surroundings: Surroundings {
                field_text: Some(FieldText {
                    before_caret: before_caret.to_owned(),
                    after_caret: after_caret.to_owned(),
                }),
                ..Surroundings::default()
            },
            ..Self::default()
        }
    }

    pub(super) fn in_app(mut self, app_id: &str) -> Self {
        self.surroundings.app_id = Some(app_id.to_owned());
        self
    }

    pub(super) fn with_field_name(mut self, field_name: &str) -> Self {
        self.surroundings.field_labels.name = Some(field_name.to_owned());
        self
    }

    pub(super) fn in_search_field(mut self) -> Self {
        self.surroundings.is_search_field = true;
        self
    }

    pub(super) fn at(mut self, now: Timestamp) -> Self {
        self.now = Some(now);
        self
    }

    pub(super) fn with_copy(mut self, text: &str, age: Option<Duration>) -> Self {
        self.copied = Some(CopiedText {
            text: text.to_owned(),
            age,
        });
        self
    }
}

impl Desktop for FakeDesktop {
    fn field(&self) -> Field {
        Field::Open
    }

    fn surroundings(&self) -> Surroundings {
        self.surroundings_reads.set(self.surroundings_reads.get() + 1);
        self.surroundings.clone()
    }

    fn copied_text(&self) -> Option<CopiedText> {
        self.clipboard_reads.set(self.clipboard_reads.get() + 1);
        self.copied.clone()
    }

    fn now(&self) -> Option<Timestamp> {
        self.now
    }

    fn is_ghost_shown(&self) -> bool {
        !self.is_ghost_hidden
    }
}

/// Presses `key`. When the key asks for the turn after it, the engine gets that turn, as on the
/// platform, and this returns the reaction of the turn.
pub(super) fn press(engine: &mut Engine, key: Key) -> Reaction {
    match engine.on_key(key, Press::First, &FakeDesktop::default()) {
        Reaction::RequestAfterKey => engine.on_guess_turn().map_or(Reaction::Hide, Reaction::Request),
        reaction => reaction,
    }
}

/// Returns the limits of the text before the caret with the default settings, on the CPU.
pub(super) fn cpu_text_limits() -> TextLimits {
    Settings::default().text_limits()
}

pub(super) fn engine_with(settings: &Settings) -> Engine {
    let mut engine = Engine::default();
    engine.use_settings(settings);
    engine
}

pub(super) fn engine_with_history(settings: &Settings, entries: Vec<HistoryEntry>) -> Engine {
    let mut engine = engine_with(settings);
    engine.use_history(entries);
    engine
}

impl From<ExpectedRequest> for Reaction {
    fn from(expected: ExpectedRequest) -> Self {
        Self::Request(expected.into())
    }
}

pub(super) fn request_with(lines: &[&str], text_before: &str) -> Reaction {
    ExpectedRequest::framed(lines, text_before).into()
}

pub(super) fn request(text_before: &str) -> Reaction {
    request_with(&[], text_before)
}

/// The request for a suggestion after `text_before` that also checks the finished word before its
/// last typed space for a typo.
pub(super) fn word_checking_request_for(text_before: &str) -> Reaction {
    Reaction::Request(word_checking_request(&[], text_before))
}

pub(super) fn show(text: &str) -> Reaction {
    Reaction::Show(text.to_owned())
}

pub(super) fn accept(text: &str, rest: &str) -> Reaction {
    Reaction::Accept {
        text: text.to_owned(),
        then: AfterAccept::Rest(rest.to_owned()),
    }
}

pub(super) fn type_text(engine: &mut Engine, text: &str) -> Reaction {
    text.chars()
        .map(|character| press(engine, Key::Char(character)))
        .last()
        .expect("text is not empty")
}

pub(super) fn engine_waiting_for(context: &str) -> Engine {
    engine_waiting_with(&Settings::default(), context)
}

/// Returns an engine with `settings` that typed `context` and waits for the completion of its
/// newest request, with no other request open.
pub(super) fn engine_waiting_with(settings: &Settings, context: &str) -> Engine {
    let mut engine = engine_with(settings);
    type_waiting(&mut engine, context);
    engine
}

/// Types `context` in `engine`, and answers the request of each key before the next key with an
/// empty completion, so that the engine waits for the completion of its newest request.
pub(super) fn type_waiting(engine: &mut Engine, context: &str) {
    for character in context.chars() {
        engine.on_completion(completion(""));
        press(engine, Key::Char(character));
    }
}

pub(super) fn engine_showing(context: &str, suggestion: &str) -> Engine {
    let mut engine = engine_waiting_for(context);
    engine.on_completion(completion(suggestion));
    engine
}

pub(super) fn history_settings(history: HistoryAccess, apps: Vec<HistoryApp>) -> Settings {
    Settings {
        personalization: PersonalizationSettings {
            history,
            apps,
            word_choice: WordChoice::Off,
            ..PersonalizationSettings::default()
        },
        ..Settings::default()
    }
}

/// A field of the mail app that the platform cannot read.
pub(super) fn mail_field() -> FakeDesktop {
    FakeDesktop::default().in_app(MAIL_APP)
}

pub(super) const GREETING: &str = "Hi Ana,\n\n";
pub(super) const TYPED_TEXT: &str = "The report is ready, and the numbers look goo";

/// What the user does with the suggestion at the end of a typed text.
#[derive(Clone, Copy)]
pub(super) enum Suggestion {
    Accepted,
    Ignored,
}

/// Types `typed` in `desktop`, and answers each request with an empty completion.
pub(super) fn type_text_in(engine: &mut Engine, desktop: &FakeDesktop, typed: &str) {
    for character in typed.chars() {
        if let Reaction::Request(_) = engine.on_key(Key::Char(character), Press::First, desktop) {
            engine.on_completion(completion(""));
        }
    }
}

/// Types `typed` and the key `d` in `desktop`, accepts the suggestion when `suggestion` is
/// [`Suggestion::Accepted`] and ends the session with a click. Returns the history to save.
pub(super) fn finish_typing_text(
    engine: &mut Engine,
    desktop: &FakeDesktop,
    typed: &str,
    suggestion: Suggestion,
) -> Option<Vec<HistoryEntry>> {
    type_text_in(engine, desktop, typed);
    engine.on_key(Key::Char('d'), Press::First, desktop);
    engine.on_completion(completion(". Best, Tom"));
    if matches!(suggestion, Suggestion::Accepted) {
        engine.on_key(Key::Tab, Press::First, desktop);
    }
    engine.reset();
    engine.history_to_save().map(<[HistoryEntry]>::to_vec)
}

pub(super) fn finish_typing(
    engine: &mut Engine,
    desktop: &FakeDesktop,
    suggestion: Suggestion,
) -> Option<Vec<HistoryEntry>> {
    finish_typing_text(engine, desktop, TYPED_TEXT, suggestion)
}
