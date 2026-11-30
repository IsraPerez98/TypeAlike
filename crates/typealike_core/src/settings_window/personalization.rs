//! The Earlier writing pane of the settings window: whether suggestions use the text that the
//! user wrote before, and how much they prefer the words of the user. The earlier writing of each
//! app is on the page of the app in the Apps and websites pane.

use crate::localization::Translations;
use crate::settings::{
    HistoryAccess, HistoryApp, HistoryScope, KeptTexts, PersonalizationSettings, ReplyWords, WordChoice,
};
use crate::settings_window::controls::{MenuText, picker, replace_if_changed};
use crate::settings_window::suggestion_places::app_list_link;
use crate::settings_window::view::{
    Button, ControlId, Message, Note, NoteTone, Page, PageIcon, Picker, Row, RowIcon, Section, SettingsInput,
    Switch,
};

/// Something the user did in the Earlier writing pane, or with the earlier writing of an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonalizationAction {
    /// Turned the main switch on or off.
    SwitchHistory(HistoryAccess),
    /// Picked which texts TypeAlike saves.
    SelectKeptTexts(KeptTexts),
    /// Picked how much suggestions prefer the words of the user.
    SelectWordChoice(WordChoice),
    /// Turned on or off the words of the messages that the user answers.
    SwitchReplyWords(ReplyWords),
    /// Picked which earlier writing the app with this id gives and gets.
    SelectAppScope {
        /// The id of the app.
        app_id: String,
        /// The scope that the menu shows now.
        scope: HistoryScope,
    },
    /// Pressed the button that deletes all the saved text.
    Delete,
}

/// What TypeAlike must do after an action of the Earlier writing pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersonalizationChange {
    /// Nothing changed.
    None,
    /// The settings changed: keep them and use them.
    Settings,
    /// The user turned off the app with this id: keep and use the settings, and delete the saved
    /// text of the app.
    AppOff(String),
    /// The user turned off the words of the messages that the user answers: keep and use the
    /// settings, and delete the saved words.
    ReplyWordsOff,
    /// Delete all the saved text.
    DeleteAll,
}

pub(crate) const HISTORY: &str = "personalization";
const KEPT_TEXTS: &str = "personalization-kept-texts";
const WORD_CHOICE: &str = "personalization-word-choice";
pub(crate) const REPLY_WORDS: &str = "personalization-reply-words";
/// The start of the id of the menu of the earlier writing of an app, before the id of the app.
pub(crate) const APP_PREFIX: &str = "personalization-app:";
/// The button that turns the main switch on.
pub(crate) const TURN_ON_HISTORY: &str = "personalization-turn-on";
pub(crate) const DELETE: &str = "personalization-delete";
const KEPT_TEXTS_CHOICES: [(KeptTexts, &str); 2] = [
    (KeptTexts::AcceptedOnly, "personalization-kept-texts-accepted"),
    (KeptTexts::All, "personalization-kept-texts-all"),
];
const WORD_CHOICE_CHOICES: [(WordChoice, &str); 4] = [
    (WordChoice::Off, "personalization-word-choice-off"),
    (WordChoice::Light, "personalization-word-choice-light"),
    (WordChoice::Medium, "personalization-word-choice-medium"),
    (WordChoice::Strong, "personalization-word-choice-strong"),
];

/// State of the Earlier writing pane: the settings, and whether the delete button waits for its
/// second press.
///
/// ```
/// use typealike_core::settings_window::personalization::{
///     PersonalizationAction, PersonalizationChange, PersonalizationPane,
/// };
/// use typealike_core::settings::PersonalizationSettings;
///
/// let mut pane = PersonalizationPane::new(PersonalizationSettings::default());
///
/// assert_eq!(pane.on_action(PersonalizationAction::Delete), PersonalizationChange::None);
/// assert_eq!(pane.on_action(PersonalizationAction::Delete), PersonalizationChange::DeleteAll);
/// ```
#[derive(Debug)]
pub struct PersonalizationPane {
    settings: PersonalizationSettings,
    is_delete_pending: bool,
}

impl PersonalizationPane {
    /// Creates a pane that shows `settings`.
    #[must_use]
    pub fn new(settings: PersonalizationSettings) -> Self {
        Self {
            settings,
            is_delete_pending: false,
        }
    }

    /// Returns the settings that the pane shows.
    #[must_use]
    pub fn settings(&self) -> &PersonalizationSettings {
        &self.settings
    }

    /// Adds `app`, where the user typed, to the list when the list does not have it. Returns
    /// whether the settings changed.
    pub fn add_app(&mut self, app: &HistoryApp) -> bool {
        self.settings.add(app)
    }

    /// Makes the delete button wait for its first press again. Returns whether it waited for its
    /// second press.
    pub fn cancel_delete(&mut self) -> bool {
        std::mem::take(&mut self.is_delete_pending)
    }

    /// Handles a user action. The first press of the delete button only asks for a second press,
    /// and each other action cancels it.
    pub fn on_action(&mut self, action: PersonalizationAction) -> PersonalizationChange {
        let was_delete_pending = self.cancel_delete();
        match action {
            PersonalizationAction::Delete if was_delete_pending => PersonalizationChange::DeleteAll,
            PersonalizationAction::Delete => {
                self.is_delete_pending = true;
                PersonalizationChange::None
            }
            PersonalizationAction::SwitchHistory(history) => change_to(&mut self.settings.history, history),
            PersonalizationAction::SelectKeptTexts(kept) => change_to(&mut self.settings.kept_texts, kept),
            PersonalizationAction::SelectWordChoice(choice) => {
                change_to(&mut self.settings.word_choice, choice)
            }
            PersonalizationAction::SwitchReplyWords(reply_words) => self.switch_reply_words(reply_words),
            PersonalizationAction::SelectAppScope { app_id, scope } => self.select_app_scope(app_id, scope),
        }
    }

    fn switch_reply_words(&mut self, reply_words: ReplyWords) -> PersonalizationChange {
        match change_to(&mut self.settings.reply_words, reply_words) {
            PersonalizationChange::Settings if reply_words == ReplyWords::Off => {
                PersonalizationChange::ReplyWordsOff
            }
            change => change,
        }
    }

    fn select_app_scope(&mut self, app_id: String, scope: HistoryScope) -> PersonalizationChange {
        let Some(app) = self.settings.apps.iter_mut().find(|app| app.app_id == app_id) else {
            return PersonalizationChange::None;
        };
        if !replace_if_changed(&mut app.scope, scope) {
            return PersonalizationChange::None;
        }
        if scope == HistoryScope::Off {
            PersonalizationChange::AppOff(app_id)
        } else {
            PersonalizationChange::Settings
        }
    }

    /// Returns the action of `input`, when `input` is for a control of the pane.
    #[must_use]
    pub fn action_for(&self, input: &SettingsInput) -> Option<PersonalizationAction> {
        match input {
            SettingsInput::Pressed(id) if id.as_str() == DELETE => Some(PersonalizationAction::Delete),
            SettingsInput::Pressed(id) if id.as_str() == TURN_ON_HISTORY => {
                Some(PersonalizationAction::SwitchHistory(HistoryAccess::On))
            }
            SettingsInput::Picked { id, index } if id.as_str() == KEPT_TEXTS => KEPT_TEXTS_CHOICES
                .get(*index)
                .map(|&(kept, _)| PersonalizationAction::SelectKeptTexts(kept)),
            SettingsInput::Picked { id, index } if id.as_str() == WORD_CHOICE => WORD_CHOICE_CHOICES
                .get(*index)
                .map(|&(choice, _)| PersonalizationAction::SelectWordChoice(choice)),
            SettingsInput::Toggled { id, is_on } if id.as_str() == HISTORY => {
                Some(PersonalizationAction::SwitchHistory(if *is_on {
                    HistoryAccess::On
                } else {
                    HistoryAccess::Off
                }))
            }
            SettingsInput::Toggled { id, is_on } if id.as_str() == REPLY_WORDS => {
                Some(PersonalizationAction::SwitchReplyWords(if *is_on {
                    ReplyWords::On
                } else {
                    ReplyWords::Off
                }))
            }
            SettingsInput::Picked { id, index } => {
                let app_id = id.as_str().strip_prefix(APP_PREFIX)?;
                let &(scope, _) = HistoryScope::CHOICES.get(*index)?;
                Some(PersonalizationAction::SelectAppScope {
                    app_id: app_id.to_owned(),
                    scope,
                })
            }
            _ => None,
        }
    }

    /// Returns the page that the pane shows now, with the texts of `translations`: the settings of
    /// the earlier writing, the link to the list of the apps, and the button that deletes all
    /// earlier writing.
    #[must_use]
    pub fn page(&self, translations: &Translations) -> Page {
        let is_on = self.settings.history == HistoryAccess::On;
        Page {
            title: translations.text("earlier-writing-title"),
            icon: PageIcon::ClockArrow,
            sections: vec![
                self.main_section(is_on, translations),
                app_list_link(translations),
                Section {
                    footer: Some(translations.text("earlier-writing-footer")),
                    ..self.delete_section(translations)
                },
            ],
        }
    }

    fn main_section(&self, is_on: bool, translations: &Translations) -> Section {
        let kept_texts = MenuText {
            id: KEPT_TEXTS,
            icon: RowIcon::FloppyDisk,
            label: "personalization-kept-texts",
            description: "personalization-kept-texts-description",
        };
        let word_choice = MenuText {
            id: WORD_CHOICE,
            icon: RowIcon::Letters,
            label: "personalization-word-choice",
            description: "personalization-word-choice-description",
        };
        let reply_words = is_on.then(|| {
            Row::Switch(Switch {
                id: ControlId::new(REPLY_WORDS),
                icon: RowIcon::ChatBubbles,
                label: translations.text("personalization-reply-words"),
                description: translations.text("personalization-reply-words-description"),
                is_on: self.settings.reply_words == ReplyWords::On,
                note: None,
            })
        });
        let rows = [
            Some(Row::Switch(Switch {
                id: ControlId::new(HISTORY),
                icon: RowIcon::ClockArrow,
                label: translations.text("personalization-history"),
                description: translations.text("personalization-history-description"),
                is_on,
                note: None,
            })),
            Some(Row::Picker(Picker {
                is_enabled: is_on,
                ..picker(
                    kept_texts,
                    &KEPT_TEXTS_CHOICES,
                    self.settings.kept_texts,
                    translations,
                )
            })),
            reply_words,
            Some(Row::Picker(Picker {
                is_enabled: is_on,
                note: (!is_on).then(|| Note {
                    text: translations.text("personalization-word-choice-needs-history"),
                    tone: NoteTone::Plain,
                }),
                ..picker(
                    word_choice,
                    &WORD_CHOICE_CHOICES,
                    if is_on {
                        self.settings.word_choice
                    } else {
                        WordChoice::Off
                    },
                    translations,
                )
            })),
        ];
        Section::new(rows.into_iter().flatten().collect())
    }

    fn delete_section(&self, translations: &Translations) -> Section {
        let label = if self.is_delete_pending {
            "personalization-delete-confirm"
        } else {
            "personalization-delete"
        };
        Section::new(vec![Row::Message(Message {
            text: translations.text("personalization-delete-description"),
            button: Some(Button {
                id: ControlId::new(DELETE),
                label: translations.text(label),
                is_enabled: true,
            }),
        })])
    }
}

fn change_to<Value: PartialEq>(setting: &mut Value, value: Value) -> PersonalizationChange {
    if replace_if_changed(setting, value) {
        PersonalizationChange::Settings
    } else {
        PersonalizationChange::None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{english, history_app, picked, toggled, writing_rule_breaks};

    fn pane_with(history: HistoryAccess, apps: Vec<HistoryApp>) -> PersonalizationPane {
        PersonalizationPane::new(PersonalizationSettings {
            history,
            apps,
            ..PersonalizationSettings::default()
        })
    }

    fn mail_pane(scope: HistoryScope) -> PersonalizationPane {
        pane_with(
            HistoryAccess::On,
            vec![history_app("com.apple.mail", "Mail", scope)],
        )
    }

    fn select_mail_scope(scope: HistoryScope) -> PersonalizationAction {
        PersonalizationAction::SelectAppScope {
            app_id: "com.apple.mail".to_owned(),
            scope,
        }
    }

    fn app_picked(app_id: &str, index: usize) -> SettingsInput {
        SettingsInput::Picked {
            id: ControlId::from(format!("personalization-app:{app_id}")),
            index,
        }
    }

    fn picker_of<'page>(page: &'page Page, id: &str) -> &'page Picker {
        match page.row(id) {
            Some(Row::Picker(picker)) => picker,
            row => panic!("no picker {id}: {row:?}"),
        }
    }

    fn delete_button(page: &Page) -> Option<&Button> {
        page.sections
            .iter()
            .flat_map(|section| &section.rows)
            .find_map(|row| match row {
                Row::Message(Message { button, .. }) => button.as_ref(),
                _ => None,
            })
    }

    #[test]
    fn page_shows_the_main_switch_on_by_default() {
        let pane = PersonalizationPane::new(PersonalizationSettings::default());

        let shown = pane.page(&english());

        assert_eq!(
            shown.row(HISTORY),
            Some(&Row::Switch(Switch {
                id: ControlId::new(HISTORY),
                icon: RowIcon::ClockArrow,
                label: "Use earlier writing".to_owned(),
                description: "TypeAlike saves the text that you write in an encrypted file on this computer. Suggestions then use your words and your style. When you turn this off, the saved text stays until you delete it at the bottom of this page."
                    .to_owned(),
                is_on: true,
                note: None,
            }))
        );
    }

    #[test]
    fn main_switch_off_shows_the_word_choice_off_and_keeps_the_saved_choice() {
        let pane = PersonalizationPane::new(PersonalizationSettings {
            history: HistoryAccess::Off,
            word_choice: WordChoice::Strong,
            ..PersonalizationSettings::default()
        });

        let shown = pane.page(&english());

        assert_eq!(
            (
                picker_of(&shown, WORD_CHOICE).selected,
                pane.settings().word_choice
            ),
            (0, WordChoice::Strong)
        );
    }

    #[test]
    fn menus_show_a_floppy_disk_and_letters() {
        let pane = PersonalizationPane::new(PersonalizationSettings::default());

        let shown = pane.page(&english());

        assert_eq!(
            (
                picker_of(&shown, KEPT_TEXTS).icon,
                picker_of(&shown, WORD_CHOICE).icon,
            ),
            (RowIcon::FloppyDisk, RowIcon::Letters)
        );
    }

    #[test]
    fn main_switch_off_dims_the_menus_and_tells_how_to_use_the_word_choice() {
        let pane = pane_with(HistoryAccess::Off, Vec::new());

        let shown = pane.page(&english());

        assert_eq!(
            (
                picker_of(&shown, KEPT_TEXTS).is_enabled,
                picker_of(&shown, WORD_CHOICE).is_enabled,
                picker_of(&shown, WORD_CHOICE)
                    .note
                    .as_ref()
                    .map(|note| note.text.as_str()),
            ),
            (
                false,
                false,
                Some("To use this setting, turn on “Use earlier writing”.")
            )
        );
    }

    #[test]
    fn main_switch_on_enables_the_menus() {
        let pane = pane_with(HistoryAccess::On, Vec::new());

        let shown = pane.page(&english());

        assert_eq!(
            (
                picker_of(&shown, KEPT_TEXTS).is_enabled,
                picker_of(&shown, WORD_CHOICE).is_enabled,
                picker_of(&shown, WORD_CHOICE).note.as_ref(),
            ),
            (true, true, None)
        );
    }

    #[test]
    fn menus_show_their_entries_and_the_defaults() {
        let pane = pane_with(HistoryAccess::On, Vec::new());

        let shown = pane.page(&english());

        assert_eq!(
            [KEPT_TEXTS, WORD_CHOICE].map(|id| {
                let picker = picker_of(&shown, id);
                (picker.choices.clone(), picker.selected)
            }),
            [
                (
                    vec![
                        "Only text where you used a suggestion".to_owned(),
                        "All text".to_owned()
                    ],
                    1
                ),
                (
                    ["Off", "Light", "Medium", "Strong"].map(str::to_owned).to_vec(),
                    2
                ),
            ]
        );
    }

    #[test]
    fn page_shows_the_settings_the_link_to_the_apps_and_the_delete_button_with_the_footer() {
        let pane = pane_with(HistoryAccess::On, Vec::new());

        let shown = pane.page(&english());

        assert_eq!(
            (
                shown.title.as_str(),
                shown.icon,
                &shown.sections[1],
                shown.sections[2].footer.as_deref()
            ),
            (
                "Earlier writing",
                PageIcon::ClockArrow,
                &app_list_link(&english()),
                Some("TypeAlike does not save the text of password fields.")
            )
        );
    }

    #[test]
    fn page_follows_the_writing_rules() {
        let panes = [HistoryAccess::On, HistoryAccess::Off].map(|history| pane_with(history, Vec::new()));

        let texts: Vec<_> = panes
            .iter()
            .flat_map(|pane| pane.page(&english()).texts())
            .collect();

        assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
    }

    #[test]
    fn button_of_the_page_of_an_app_turns_the_earlier_writing_on() {
        let pane = pane_with(HistoryAccess::Off, Vec::new());

        let action = pane.action_for(&SettingsInput::Pressed(ControlId::new(TURN_ON_HISTORY)));

        assert_eq!(
            action,
            Some(PersonalizationAction::SwitchHistory(HistoryAccess::On))
        );
    }

    #[test]
    fn reply_words_switch_shows_on_by_default_while_the_earlier_writing_is_on() {
        let panes = [HistoryAccess::On, HistoryAccess::Off].map(|history| pane_with(history, Vec::new()));

        let rows = panes.map(|pane| pane.page(&english()).row(REPLY_WORDS).cloned());

        assert_eq!(
            rows,
            [
                Some(Row::Switch(Switch {
                    id: ControlId::new(REPLY_WORDS),
                    icon: RowIcon::ChatBubbles,
                    label: "Learn from the messages that you answer".to_owned(),
                    description: "In a chat or an email, TypeAlike also saves some words of the message that you answer. Suggestions then use your earlier answers to similar messages. When you turn this off, TypeAlike deletes these words."
                        .to_owned(),
                    is_on: true,
                    note: None,
                })),
                None
            ]
        );
    }

    #[test]
    fn turning_off_the_reply_words_asks_to_delete_them() {
        let mut pane = pane_with(HistoryAccess::On, Vec::new());

        let changes = [ReplyWords::Off, ReplyWords::Off, ReplyWords::On]
            .map(|reply_words| pane.on_action(PersonalizationAction::SwitchReplyWords(reply_words)));

        assert_eq!(
            changes,
            [
                PersonalizationChange::ReplyWordsOff,
                PersonalizationChange::None,
                PersonalizationChange::Settings
            ]
        );
    }

    #[test]
    fn controls_give_their_actions() {
        let pane = pane_with(HistoryAccess::On, Vec::new());
        let inputs = [
            toggled(HISTORY, true),
            toggled(HISTORY, false),
            picked(KEPT_TEXTS, 1),
            picked(WORD_CHOICE, 3),
            picked(WORD_CHOICE, 4),
            toggled(REPLY_WORDS, false),
            app_picked("com.apple.mail", 1),
            app_picked("com.apple.mail", 3),
            SettingsInput::Pressed(ControlId::new(DELETE)),
            toggled("screen-text-app:com.apple.mail", false),
        ];

        let actions = inputs.map(|input| pane.action_for(&input));

        assert_eq!(
            actions,
            [
                Some(PersonalizationAction::SwitchHistory(HistoryAccess::On)),
                Some(PersonalizationAction::SwitchHistory(HistoryAccess::Off)),
                Some(PersonalizationAction::SelectKeptTexts(KeptTexts::All)),
                Some(PersonalizationAction::SelectWordChoice(WordChoice::Strong)),
                None,
                Some(PersonalizationAction::SwitchReplyWords(ReplyWords::Off)),
                Some(PersonalizationAction::SelectAppScope {
                    app_id: "com.apple.mail".to_owned(),
                    scope: HistoryScope::ThisApp,
                }),
                None,
                Some(PersonalizationAction::Delete),
                None,
            ]
        );
    }

    #[test]
    fn actions_change_the_settings() {
        let mut pane = pane_with(HistoryAccess::Off, Vec::new());

        let changes = [
            PersonalizationAction::SwitchHistory(HistoryAccess::On),
            PersonalizationAction::SelectKeptTexts(KeptTexts::AcceptedOnly),
            PersonalizationAction::SelectWordChoice(WordChoice::Light),
            PersonalizationAction::SelectWordChoice(WordChoice::Light),
        ]
        .map(|action| pane.on_action(action));

        assert_eq!(
            changes,
            [
                PersonalizationChange::Settings,
                PersonalizationChange::Settings,
                PersonalizationChange::Settings,
                PersonalizationChange::None,
            ]
        );
        assert_eq!(
            pane.settings(),
            &PersonalizationSettings {
                history: HistoryAccess::On,
                kept_texts: KeptTexts::AcceptedOnly,
                apps: Vec::new(),
                word_choice: WordChoice::Light,
                reply_words: ReplyWords::On,
            }
        );
    }

    #[test]
    fn turning_off_an_app_asks_to_delete_its_text() {
        let mut pane = mail_pane(HistoryScope::AllApps);

        let change = pane.on_action(select_mail_scope(HistoryScope::Off));

        assert_eq!(change, PersonalizationChange::AppOff("com.apple.mail".to_owned()));
    }

    #[test]
    fn other_app_scopes_only_change_the_settings() {
        let mut pane = mail_pane(HistoryScope::Off);

        let changes = [HistoryScope::ThisApp, HistoryScope::AllApps]
            .map(|scope| pane.on_action(select_mail_scope(scope)));

        assert_eq!(
            (changes, pane.settings().apps.as_slice()),
            (
                [PersonalizationChange::Settings, PersonalizationChange::Settings],
                [history_app("com.apple.mail", "Mail", HistoryScope::AllApps)].as_slice(),
            )
        );
    }

    #[test]
    fn selecting_the_scope_that_the_app_has_changes_nothing() {
        let mut pane = mail_pane(HistoryScope::Off);

        let change = pane.on_action(select_mail_scope(HistoryScope::Off));

        assert_eq!(change, PersonalizationChange::None);
    }

    #[test]
    fn unknown_app_changes_nothing() {
        let mut pane = pane_with(HistoryAccess::On, Vec::new());

        let change = pane.on_action(PersonalizationAction::SelectAppScope {
            app_id: "unknown.exe".to_owned(),
            scope: HistoryScope::Off,
        });

        assert_eq!(change, PersonalizationChange::None);
    }

    #[test]
    fn first_press_of_the_delete_button_asks_for_a_second_press() {
        let mut pane = pane_with(HistoryAccess::On, Vec::new());

        let change = pane.on_action(PersonalizationAction::Delete);

        assert_eq!(change, PersonalizationChange::None);
        assert_eq!(
            delete_button(&pane.page(&english())),
            Some(&Button {
                id: ControlId::new(DELETE),
                label: "Press again to delete".to_owned(),
                is_enabled: true,
            })
        );
    }

    #[test]
    fn delete_button_tells_what_it_deletes() {
        let pane = pane_with(HistoryAccess::Off, Vec::new());

        let shown = pane.page(&english());

        assert_eq!(
            shown.sections[2].rows,
            [Row::Message(Message {
                text: "TypeAlike deletes all the text that it saved. You cannot undo this.".to_owned(),
                button: Some(Button {
                    id: ControlId::new(DELETE),
                    label: "Delete all earlier writing".to_owned(),
                    is_enabled: true,
                }),
            })]
        );
    }

    #[test]
    fn other_action_makes_the_delete_button_wait_for_its_first_press() {
        let mut pane = pane_with(HistoryAccess::On, Vec::new());
        pane.on_action(PersonalizationAction::Delete);
        pane.on_action(PersonalizationAction::SelectWordChoice(WordChoice::Light));

        let change = pane.on_action(PersonalizationAction::Delete);

        assert_eq!(change, PersonalizationChange::None);
    }

    #[test]
    fn cancel_tells_that_the_delete_button_waited_for_its_second_press() {
        let mut pane = pane_with(HistoryAccess::On, Vec::new());
        pane.on_action(PersonalizationAction::Delete);

        let was_pending = pane.cancel_delete();

        assert!(was_pending);
    }

    #[test]
    fn cancel_makes_the_delete_button_wait_for_its_first_press() {
        let mut pane = pane_with(HistoryAccess::On, Vec::new());
        pane.on_action(PersonalizationAction::Delete);
        pane.cancel_delete();

        let change = pane.on_action(PersonalizationAction::Delete);

        assert_eq!(change, PersonalizationChange::None);
    }
}
