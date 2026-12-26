//! The Copied and screen text pane of the settings window: whether suggestions can use the text
//! near the text field on the screen. The switch of each app is on the page of the app in the Apps
//! and websites pane.

use crate::desktop::OcrAvailability;
use crate::localization::Translations;
use crate::settings::{
    HistoryAccess, PreviousAppText, RecentTerminalText, ScreenTextAccess, ScreenTextApp, ScreenTextSettings,
};
use crate::settings_window::controls::replace_if_changed;
use crate::settings_window::suggestion_places::app_list_link;
use crate::settings_window::view::{
    Button, ControlId, Message, Page, PageIcon, Row, RowIcon, Section, SettingsInput, Switch,
};

/// Something the user did in the Copied and screen text pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScreenTextAction {
    /// Turned the main switch on or off.
    SwitchScreenText(ScreenTextAccess),
    /// Turned the switch of the app with this id on or off.
    SwitchApp {
        /// The id of the app.
        app_id: String,
        /// Whether the switch is on now.
        is_on: bool,
    },
    /// Turned on or off the screen text of the recent apps.
    SwitchPreviousApp(PreviousAppText),
    /// Turned on or off the screen text of the terminals among the recent apps.
    SwitchRecentTerminals(RecentTerminalText),
    /// Asked for the permission that the OCR needs.
    AskForOcrPermission,
}

pub(crate) const SCREEN_TEXT: &str = "screen-text";
pub(crate) const PREVIOUS_APP: &str = "screen-text-previous-app";
const RECENT_TERMINALS: &str = "screen-text-recent-terminals";
/// The start of the id of the switch of an app, before the id of the app.
pub(crate) const APP_SWITCH_PREFIX: &str = "screen-text-app:";
/// The button that turns the main switch on.
pub(crate) const TURN_ON_SCREEN_TEXT: &str = "screen-text-turn-on";
const OCR_PERMISSION: &str = "screen-text-ocr-permission";

/// State of the Copied and screen text pane: the main switch and the switch of each app.
///
/// ```
/// use typealike_core::settings_window::screen_text::{ScreenTextAction, ScreenTextPane};
/// use typealike_core::settings::{ScreenTextAccess, ScreenTextSettings};
///
/// let mut pane = ScreenTextPane::new(ScreenTextSettings::default());
///
/// let is_changed = pane.on_action(ScreenTextAction::SwitchScreenText(ScreenTextAccess::Denied));
///
/// assert!(is_changed);
/// assert_eq!(pane.settings().access, ScreenTextAccess::Denied);
/// ```
#[derive(Debug)]
pub struct ScreenTextPane {
    settings: ScreenTextSettings,
}

impl ScreenTextPane {
    /// Creates a pane that shows `settings`.
    #[must_use]
    pub fn new(settings: ScreenTextSettings) -> Self {
        Self { settings }
    }

    /// Returns the settings that the pane shows.
    #[must_use]
    pub fn settings(&self) -> &ScreenTextSettings {
        &self.settings
    }

    /// Adds `app`, where the user typed, to the list when the list does not have it. Returns
    /// whether the settings changed.
    pub fn add_app(&mut self, app: &ScreenTextApp) -> bool {
        self.settings.add(app)
    }

    /// Handles a user action. Returns whether the settings changed.
    pub fn on_action(&mut self, action: ScreenTextAction) -> bool {
        match action {
            ScreenTextAction::SwitchScreenText(access) => {
                replace_if_changed(&mut self.settings.access, access)
            }
            ScreenTextAction::SwitchPreviousApp(previous_app) => {
                replace_if_changed(&mut self.settings.previous_app, previous_app)
            }
            ScreenTextAction::SwitchRecentTerminals(recent_terminals) => {
                replace_if_changed(&mut self.settings.recent_terminals, recent_terminals)
            }
            ScreenTextAction::SwitchApp { app_id, is_on } => {
                let Some(app) = self.settings.apps.iter_mut().find(|app| app.app_id == app_id) else {
                    return false;
                };
                replace_if_changed(&mut app.is_on, is_on)
            }
            ScreenTextAction::AskForOcrPermission => false,
        }
    }

    /// Returns the action of `input`, when `input` is for a control of the pane.
    #[must_use]
    pub fn action_for(&self, input: &SettingsInput) -> Option<ScreenTextAction> {
        match input {
            SettingsInput::Pressed(id) if id.as_str() == OCR_PERMISSION => {
                Some(ScreenTextAction::AskForOcrPermission)
            }
            SettingsInput::Pressed(id) if id.as_str() == TURN_ON_SCREEN_TEXT => {
                Some(ScreenTextAction::SwitchScreenText(ScreenTextAccess::Allowed))
            }
            SettingsInput::Toggled { id, is_on } if id.as_str() == SCREEN_TEXT => {
                Some(ScreenTextAction::SwitchScreenText(if *is_on {
                    ScreenTextAccess::Allowed
                } else {
                    ScreenTextAccess::Denied
                }))
            }
            SettingsInput::Toggled { id, is_on } if id.as_str() == PREVIOUS_APP => {
                Some(ScreenTextAction::SwitchPreviousApp(if *is_on {
                    PreviousAppText::On
                } else {
                    PreviousAppText::Off
                }))
            }
            SettingsInput::Toggled { id, is_on } if id.as_str() == RECENT_TERMINALS => {
                Some(ScreenTextAction::SwitchRecentTerminals(if *is_on {
                    RecentTerminalText::On
                } else {
                    RecentTerminalText::Off
                }))
            }
            SettingsInput::Toggled { id, is_on } => {
                let app_id = id.as_str().strip_prefix(APP_SWITCH_PREFIX)?;
                Some(ScreenTextAction::SwitchApp {
                    app_id: app_id.to_owned(),
                    is_on: *is_on,
                })
            }
            _ => None,
        }
    }

    /// Returns the page that the pane shows now, with the texts of `translations`: the main
    /// switch, the switch of the recent apps while the main switch and `history` are on, the switch
    /// of the terminals while that switch is on, a note that tells how to give the permission when
    /// `ocr` needs it, and the link to the list of the apps.
    #[must_use]
    pub fn page(&self, ocr: OcrAvailability, history: HistoryAccess, translations: &Translations) -> Page {
        let is_allowed = self.settings.access == ScreenTextAccess::Allowed;
        let needs_permission = is_allowed && ocr == OcrAvailability::NotPermitted;
        let permission_note = needs_permission.then(|| {
            Section::new(vec![Row::Message(Message {
                text: translations.text("screen-text-permission"),
                button: Some(Button {
                    id: ControlId::new(OCR_PERMISSION),
                    label: translations.text("screen-text-open-system-settings"),
                    is_enabled: true,
                }),
            })])
        });
        let link = Section {
            footer: Some(translations.text("screen-text-footer")),
            ..app_list_link(translations)
        };
        let mut switches = screen_text_rows(&self.settings, history, translations);
        if self.settings.uses_previous_app() && history == HistoryAccess::On {
            switches.push(self.recent_terminals_row(translations));
        }
        Page {
            title: translations.text("screen-text-title"),
            icon: PageIcon::TextViewfinder,
            sections: [Some(Section::new(switches)), permission_note, Some(link)]
                .into_iter()
                .flatten()
                .collect(),
        }
    }

    fn recent_terminals_row(&self, translations: &Translations) -> Row {
        Row::Switch(Switch {
            id: ControlId::new(RECENT_TERMINALS),
            icon: RowIcon::CommandPrompt,
            label: translations.text("screen-text-recent-terminals"),
            description: translations.text("screen-text-recent-terminals-description"),
            is_on: self.settings.recent_terminals == RecentTerminalText::On,
            note: None,
        })
    }
}

/// Returns the switch of the screen text and, while it and `history` are on, the switch of the
/// screen text of the recent apps below it, with the texts of `translations`, for the pane and the
/// setup. The screen of the previous app goes only between apps that share their earlier writing,
/// so its switch does nothing while the earlier writing is off.
pub(crate) fn screen_text_rows(
    settings: &ScreenTextSettings,
    history: HistoryAccess,
    translations: &Translations,
) -> Vec<Row> {
    let is_allowed = settings.access == ScreenTextAccess::Allowed;
    let main_switch = Row::Switch(Switch {
        id: ControlId::new(SCREEN_TEXT),
        icon: RowIcon::Monitor,
        label: translations.text("screen-text-switch"),
        description: translations.text("screen-text-switch-description"),
        is_on: is_allowed,
        note: None,
    });
    let previous_app = (is_allowed && history == HistoryAccess::On).then(|| {
        Row::Switch(Switch {
            id: ControlId::new(PREVIOUS_APP),
            icon: RowIcon::TwoWindows,
            label: translations.text("screen-text-previous-app"),
            description: translations.text("screen-text-previous-app-description"),
            is_on: settings.previous_app == PreviousAppText::On,
            note: None,
        })
    });
    [Some(main_switch), previous_app].into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{english, screen_text_app, toggled, writing_rule_breaks};

    fn pane_with(access: ScreenTextAccess, apps: Vec<ScreenTextApp>) -> ScreenTextPane {
        ScreenTextPane::new(ScreenTextSettings {
            access,
            apps,
            ..ScreenTextSettings::default()
        })
    }

    #[test]
    fn page_shows_the_main_switch_and_the_link_to_the_apps_with_the_footer() {
        let pane = pane_with(
            ScreenTextAccess::Allowed,
            vec![screen_text_app("com.apple.mail", "Mail", false)],
        );

        let shown = pane.page(OcrAvailability::Ready, HistoryAccess::On, &english());

        assert_eq!(
            shown,
            Page {
                title: "Copied and screen text".to_owned(),
                icon: PageIcon::TextViewfinder,
                sections: vec![
                    Section::new(vec![
                        Row::Switch(Switch {
                            id: ControlId::new(SCREEN_TEXT),
                            icon: RowIcon::Monitor,
                            label: "Use screen text".to_owned(),
                            description: "Suggestions can use the text near the field where you type, such as the last messages of a chat. With your earlier writing, TypeAlike also saves some words of the messages that you answer.".to_owned(),
                            is_on: true,
                            note: None,
                        }),
                        Row::Switch(Switch {
                            id: ControlId::new(PREVIOUS_APP),
                            icon: RowIcon::TwoWindows,
                            label: "Use screen text from recent apps".to_owned(),
                            description: "Suggestions can use the text of the apps that you used in the last few minutes. This works between apps with earlier writing set to “All apps”. TypeAlike does not save this screen text, and never reads password managers, private windows or sign-in windows.".to_owned(),
                            is_on: true,
                            note: None,
                        }),
                        Row::Switch(Switch {
                            id: ControlId::new(RECENT_TERMINALS),
                            icon: RowIcon::CommandPrompt,
                            label: "Use terminal text in other apps".to_owned(),
                            description: "Suggestions in other apps can use the text that a terminal showed in the last few minutes, such as test results. This includes the terminal of a code editor, and terminal apps with earlier writing off. A terminal can show passwords and secret keys, and suggestions can then contain them.".to_owned(),
                            is_on: false,
                            note: None,
                        }),
                    ]),
                    Section {
                        footer: Some(
                            "TypeAlike reads the copied text and the screen text only on this computer."
                                .to_owned()
                        ),
                        ..app_list_link(&english())
                    },
                ],
            }
        );
    }

    #[test]
    fn previous_app_switch_hides_while_the_screen_text_is_off() {
        let pane = pane_with(ScreenTextAccess::Denied, Vec::new());

        let shown = pane.page(OcrAvailability::Ready, HistoryAccess::On, &english());

        assert_eq!(shown.row(PREVIOUS_APP), None);
    }

    #[test]
    fn previous_app_switch_hides_while_earlier_writing_is_off() {
        let pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let shown = pane.page(OcrAvailability::Ready, HistoryAccess::Off, &english());

        assert_eq!(shown.row(PREVIOUS_APP), None);
    }

    #[test]
    fn terminal_switch_shows_only_while_the_switch_of_the_recent_apps_does_something() {
        let cases = [
            (
                ScreenTextAccess::Allowed,
                PreviousAppText::On,
                HistoryAccess::On,
                true,
            ),
            (
                ScreenTextAccess::Allowed,
                PreviousAppText::Off,
                HistoryAccess::On,
                false,
            ),
            (
                ScreenTextAccess::Allowed,
                PreviousAppText::On,
                HistoryAccess::Off,
                false,
            ),
            (
                ScreenTextAccess::Denied,
                PreviousAppText::On,
                HistoryAccess::On,
                false,
            ),
        ];

        let shown = cases.map(|(access, previous_app, history, _)| {
            let pane = ScreenTextPane::new(ScreenTextSettings {
                access,
                previous_app,
                ..ScreenTextSettings::default()
            });
            pane.page(OcrAvailability::Ready, history, &english())
                .row(RECENT_TERMINALS)
                .is_some()
        });

        assert_eq!(shown, cases.map(|(.., is_shown)| is_shown));
    }

    #[test]
    fn terminal_switch_is_off_until_the_user_turns_it_on() {
        let mut pane = pane_with(ScreenTextAccess::Allowed, Vec::new());
        let is_on = |pane: &ScreenTextPane| {
            let shown = pane.page(OcrAvailability::Ready, HistoryAccess::On, &english());
            matches!(
                shown.row(RECENT_TERMINALS),
                Some(Row::Switch(Switch { is_on: true, .. }))
            )
        };
        let is_on_at_first = is_on(&pane);

        let is_changed = pane
            .action_for(&toggled(RECENT_TERMINALS, true))
            .is_some_and(|action| pane.on_action(action));

        assert_eq!((is_on_at_first, is_changed, is_on(&pane)), (false, true, true));
    }

    #[test]
    fn previous_app_switch_shows_its_saved_value() {
        let pane = ScreenTextPane::new(ScreenTextSettings {
            previous_app: PreviousAppText::Off,
            ..ScreenTextSettings::default()
        });

        let shown = pane.page(OcrAvailability::Ready, HistoryAccess::On, &english());

        assert!(matches!(
            shown.row(PREVIOUS_APP),
            Some(Row::Switch(Switch { is_on: false, .. }))
        ));
    }

    #[test]
    fn previous_app_switch_keeps_its_value_while_the_screen_text_is_off() {
        let mut pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        pane.on_action(ScreenTextAction::SwitchScreenText(ScreenTextAccess::Denied));

        assert_eq!(pane.settings().previous_app, PreviousAppText::On);
    }

    #[test]
    fn page_follows_the_writing_rules() {
        let pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let texts = pane
            .page(OcrAvailability::NotPermitted, HistoryAccess::On, &english())
            .texts();

        assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
    }

    #[test]
    fn button_of_the_page_of_an_app_turns_screen_text_on() {
        let pane = pane_with(ScreenTextAccess::Denied, Vec::new());

        let action = pane.action_for(&SettingsInput::Pressed(ControlId::new(TURN_ON_SCREEN_TEXT)));

        assert_eq!(
            action,
            Some(ScreenTextAction::SwitchScreenText(ScreenTextAccess::Allowed))
        );
    }

    fn permission_notes(page: &Page) -> Vec<&Message> {
        page.sections
            .iter()
            .flat_map(|section| &section.rows)
            .filter_map(|row| match row {
                Row::Message(message) if message.button.is_some() => Some(message),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn page_tells_how_to_give_the_ocr_permission() {
        let pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let shown = pane.page(OcrAvailability::NotPermitted, HistoryAccess::On, &english());

        assert_eq!(
            permission_notes(&shown),
            [&Message {
                text: "Some apps do not give their text to TypeAlike. To read their text from an image of the window, TypeAlike needs the Screen & System Audio Recording permission."
                    .to_owned(),
                button: Some(Button {
                    id: ControlId::new(OCR_PERMISSION),
                    label: "Open System Settings".to_owned(),
                    is_enabled: true,
                }),
            }]
        );
    }

    #[test]
    fn page_has_no_permission_note_when_the_note_cannot_help() {
        let ready = pane_with(ScreenTextAccess::Allowed, Vec::new());
        let off = pane_with(ScreenTextAccess::Denied, Vec::new());

        let pages = [
            ready.page(OcrAvailability::Ready, HistoryAccess::On, &english()),
            ready.page(OcrAvailability::Unsupported, HistoryAccess::On, &english()),
            off.page(OcrAvailability::NotPermitted, HistoryAccess::On, &english()),
        ];

        assert!(pages.iter().all(|page| permission_notes(page).is_empty()));
    }

    #[test]
    fn permission_button_asks_for_the_ocr_permission() {
        let pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let action = pane.action_for(&SettingsInput::Pressed(ControlId::new(OCR_PERMISSION)));

        assert_eq!(action, Some(ScreenTextAction::AskForOcrPermission));
    }

    #[test]
    fn asking_for_the_ocr_permission_changes_no_setting() {
        let mut pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let is_changed = pane.on_action(ScreenTextAction::AskForOcrPermission);

        assert!(!is_changed);
    }

    #[test]
    fn switches_give_their_actions() {
        let pane = pane_with(ScreenTextAccess::Allowed, Vec::new());
        let inputs = [
            toggled(SCREEN_TEXT, true),
            toggled(SCREEN_TEXT, false),
            toggled("screen-text-app:com.apple.mail", false),
            toggled(PREVIOUS_APP, false),
            toggled("clipboard", true),
        ];

        let actions = inputs.map(|input| pane.action_for(&input));

        assert_eq!(
            actions,
            [
                Some(ScreenTextAction::SwitchScreenText(ScreenTextAccess::Allowed)),
                Some(ScreenTextAction::SwitchScreenText(ScreenTextAccess::Denied)),
                Some(ScreenTextAction::SwitchApp {
                    app_id: "com.apple.mail".to_owned(),
                    is_on: false,
                }),
                Some(ScreenTextAction::SwitchPreviousApp(PreviousAppText::Off)),
                None,
            ]
        );
    }

    #[test]
    fn app_switch_changes_its_app() {
        let mut pane = pane_with(
            ScreenTextAccess::Allowed,
            vec![
                screen_text_app("com.apple.mail", "Mail", true),
                screen_text_app("slack.exe", "Slack", true),
            ],
        );

        let is_changed = pane.on_action(ScreenTextAction::SwitchApp {
            app_id: "slack.exe".to_owned(),
            is_on: false,
        });

        assert_eq!(
            (is_changed, &pane.settings().apps),
            (
                true,
                &vec![
                    screen_text_app("com.apple.mail", "Mail", true),
                    screen_text_app("slack.exe", "Slack", false)
                ]
            )
        );
    }

    #[test]
    fn action_that_changes_nothing_reports_no_change() {
        let mut pane = pane_with(
            ScreenTextAccess::Allowed,
            vec![screen_text_app("com.apple.mail", "Mail", true)],
        );
        let actions = [
            ScreenTextAction::SwitchScreenText(ScreenTextAccess::Allowed),
            ScreenTextAction::SwitchApp {
                app_id: "com.apple.mail".to_owned(),
                is_on: true,
            },
            ScreenTextAction::SwitchApp {
                app_id: "unknown.exe".to_owned(),
                is_on: false,
            },
            ScreenTextAction::SwitchPreviousApp(PreviousAppText::On),
        ];

        let changes = actions.map(|action| pane.on_action(action));

        assert_eq!(changes, [false; 4]);
    }

    #[test]
    fn typed_app_is_added_once() {
        let mut pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let changes = [
            pane.add_app(&screen_text_app("slack.exe", "Slack", true)),
            pane.add_app(&screen_text_app("slack.exe", "Slack", true)),
        ];

        assert_eq!(changes, [true, false]);
    }
}
