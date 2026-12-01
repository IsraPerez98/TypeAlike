//! The practice of Tab on the welcome step: a field with a start text and a suggestion after it,
//! where the user presses Tab to type the suggestion word by word. Other keys type as in any app.
//! It runs without a model, because core knows the one suggestion of each language.

use std::fmt;

use crate::engine::split_next_part;
use crate::key::{Key, Press};
use crate::localization::{MessageArgument, Translations};
use crate::settings_window::view::{Button, ControlId};
use crate::setup::button;

pub(super) const PRACTICE: &str = "setup-practice";
pub(super) const PRACTICE_AGAIN: &str = "setup-practice-again";
/// The most characters that the user can add after the start text, so that the field keeps its
/// three lines.
const MAX_ADDED_CHARS: usize = 30;

/// The practice of Tab on the welcome step, as its field shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Practice {
    /// The field. Each key in it gives
    /// [`SettingsInput::KeyPressed`](crate::settings_window::view::SettingsInput::KeyPressed).
    pub id: ControlId,
    /// The name of the field for screen readers.
    pub label: String,
    /// The text in the field: the start text, then the text that the user added.
    pub text: String,
    /// The suggestion in gray after the text, with the space before its first word, or `None`
    /// while no suggestion shows.
    pub suggestion: Option<String>,
    /// Whether Tab goes to the field, exactly while a suggestion shows. Else Tab moves the focus.
    pub takes_tab: bool,
    /// The name of the key that types the next word of the suggestion, on a key cap.
    pub key: String,
    /// How far the user got.
    pub phase: PracticePhase,
    /// The line below the field that tells what to do next, or the result.
    pub hint: String,
    /// What a screen reader says when the practice changes: the suggestion while it shows, else
    /// the hint.
    pub announcement: String,
    /// The button that starts the practice again, only after the user finished it.
    pub try_again: Option<Button>,
}

/// How far the user got in the practice of Tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PracticePhase {
    /// The user added nothing to the start text yet.
    Start,
    /// The user typed a part of the suggestion, and the rest of it shows.
    Partway,
    /// The user typed a letter that is not in the suggestion, so no suggestion shows.
    Off,
    /// The user typed the whole suggestion.
    Done,
}

/// The state of the practice of Tab: the text that the user added after the start text.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct TabPractice {
    added: String,
}

impl fmt::Debug for TabPractice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TabPractice")
            .field("added_chars", &self.added.chars().count())
            .finish()
    }
}

impl TabPractice {
    /// Handles a `press` of `key` in the field, with the suggestion of the language of
    /// `translations`. Tab types the next word of the suggestion while it shows, but a held Tab
    /// types nothing. A letter types itself, up to a limit, and Backspace deletes the last added
    /// character. After the whole suggestion, keys change nothing.
    pub(crate) fn on_key(&mut self, key: Key, press: Press, translations: &Translations) {
        let suggestion = suggestion(translations);
        let rest = suggestion.strip_prefix(self.added.as_str());
        match (rest, key, press) {
            (Some(""), ..) => {}
            (Some(rest), Key::Tab, Press::First) => self.added.push_str(split_next_part(rest).0),
            (_, Key::Char(character), _) if self.can_add(character) => self.added.push(character),
            (_, Key::Backspace, _) => {
                self.added.pop();
            }
            _ => {}
        }
    }

    fn can_add(&self, character: char) -> bool {
        !character.is_control() && self.added.chars().count() < MAX_ADDED_CHARS
    }

    /// Starts the practice again at its start text.
    pub(crate) fn restart(&mut self) {
        self.added.clear();
    }

    /// The practice as its field shows it, in the language of `translations`.
    pub(crate) fn view(&self, translations: &Translations) -> Practice {
        let suggestion = suggestion(translations);
        let rest = suggestion.strip_prefix(self.added.as_str());
        let phase = match rest {
            Some("") => PracticePhase::Done,
            Some(_) if self.added.is_empty() => PracticePhase::Start,
            Some(_) => PracticePhase::Partway,
            None => PracticePhase::Off,
        };
        let shown = rest.filter(|rest| !rest.is_empty());
        let hint = translations.text(match phase {
            PracticePhase::Start => "setup-practice-hint-start",
            PracticePhase::Partway => "setup-practice-hint-partway",
            PracticePhase::Off => "setup-practice-hint-off",
            PracticePhase::Done => "setup-practice-hint-done",
        });
        let announcement = shown.map_or_else(
            || hint.clone(),
            |rest| {
                translations.text_with(
                    "setup-practice-spoken",
                    &[("suggestion", MessageArgument::Text(rest.trim_start()))],
                )
            },
        );
        Practice {
            id: ControlId::new(PRACTICE),
            label: translations.text("setup-practice-label"),
            text: format!("{}{}", translations.text("setup-practice-start"), self.added),
            suggestion: shown.map(str::to_owned),
            takes_tab: shown.is_some(),
            key: translations.text("setup-practice-key"),
            phase,
            hint,
            announcement,
            try_again: (phase == PracticePhase::Done)
                .then(|| button(PRACTICE_AGAIN, "setup-practice-again", true, translations)),
        }
    }
}

/// The suggestion of the practice in the language of `translations`, with the space before its
/// first word.
fn suggestion(translations: &Translations) -> String {
    format!(" {}", translations.text("setup-practice-suggestion"))
}
