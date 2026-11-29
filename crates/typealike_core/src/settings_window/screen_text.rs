//! The Copied and screen text pane of the settings window: where suggestions can use the text near the text
//! field on the screen.

use crate::desktop::OcrAvailability;
use crate::localization::Translations;
use crate::settings::{ScreenTextAccess, ScreenTextApp, ScreenTextSettings, SuggestionPlaces};
use crate::settings_window::controls::{SUGGESTED_APPS_FOOTER, app_list_section, replace_if_changed};
use crate::settings_window::view::{
    AppSwitch, Button, ControlId, Message, Page, PageIcon, Row, RowIcon, Section, SettingsInput, Switch,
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
    /// Asked for the permission that the OCR needs.
    AskForOcrPermission,
}

pub(crate) const SCREEN_TEXT: &str = "screen-text";
const APP_SWITCH_PREFIX: &str = "screen-text-app:";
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
            SettingsInput::Toggled { id, is_on } if id.as_str() == SCREEN_TEXT => {
                Some(ScreenTextAction::SwitchScreenText(if *is_on {
                    ScreenTextAccess::Allowed
                } else {
                    ScreenTextAccess::Denied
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

    /// Returns the page that the pane shows now, with the texts of `translations`. It has a note
    /// that tells how to give the permission when `ocr` needs it. The switch of an app is dimmed while
    /// `suggestion_places` turns its suggestions off.
    #[must_use]
    pub fn page(
        &self,
        ocr: OcrAvailability,
        suggestion_places: &SuggestionPlaces,
        translations: &Translations,
    ) -> Page {
        let is_allowed = self.settings.access == ScreenTextAccess::Allowed;
        let main_switch = Row::Switch(Switch {
            id: ControlId::new(SCREEN_TEXT),
            icon: RowIcon::Monitor,
            label: translations.text("screen-text-switch"),
            description: translations.text("screen-text-switch-description"),
            is_on: is_allowed,
            note: None,
        });
        let main_section = Section::new(vec![main_switch]);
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
        let app_list = app_list_section(
            self.app_rows(is_allowed, suggestion_places),
            SUGGESTED_APPS_FOOTER,
            translations,
        );
        Page {
            title: translations.text("screen-text-title"),
            icon: PageIcon::TextViewfinder,
            summary: translations.text("screen-text-summary"),
            search: None,
            sections: [Some(main_section), permission_note, Some(app_list)]
                .into_iter()
                .flatten()
                .collect(),
        }
    }

    /// The switch of each app, dimmed while the main switch is off or `suggestion_places` turns
    /// the suggestions of the app off.
    fn app_rows(&self, is_allowed: bool, suggestion_places: &SuggestionPlaces) -> Vec<Row> {
        self.settings
            .apps
            .iter()
            .map(|app| {
                Row::AppSwitch(AppSwitch {
                    id: ControlId::from(format!("{APP_SWITCH_PREFIX}{}", app.app_id)),
                    app_id: app.app_id.clone(),
                    app_path: app.app_path.clone(),
                    app_name: app.app_name.clone(),
                    is_on: app.is_on,
                    is_enabled: is_allowed && suggestion_places.allows(Some(&app.app_id), None),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{english, screen_text_app, suggestion_app, toggled};

    fn pane_with(access: ScreenTextAccess, apps: Vec<ScreenTextApp>) -> ScreenTextPane {
        ScreenTextPane::new(ScreenTextSettings { access, apps })
    }

    fn app_switches(page: &Page) -> Vec<&AppSwitch> {
        page.sections
            .iter()
            .flat_map(|section| &section.rows)
            .filter_map(|row| match row {
                Row::AppSwitch(switch) => Some(switch),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn page_shows_the_main_switch_and_a_switch_for_each_app() {
        let pane = pane_with(
            ScreenTextAccess::Allowed,
            vec![screen_text_app("com.apple.mail", "Mail", false)],
        );

        let shown = pane.page(OcrAvailability::Ready, &SuggestionPlaces::default(), &english());

        assert_eq!(
            (shown.row(SCREEN_TEXT), app_switches(&shown)),
            (
                Some(&Row::Switch(Switch {
                    id: ControlId::new(SCREEN_TEXT),
                    icon: RowIcon::Monitor,
                    label: "Use screen text".to_owned(),
                    description:
                        "TypeAlike reads the screen text in each app whose switch is on in the list below."
                            .to_owned(),
                    is_on: true,
                    note: None,
                })),
                vec![&AppSwitch {
                    id: ControlId::from("screen-text-app:com.apple.mail".to_owned()),
                    app_id: "com.apple.mail".to_owned(),
                    app_path: None,
                    app_name: "Mail".to_owned(),
                    is_on: false,
                    is_enabled: true,
                }]
            )
        );
    }

    #[test]
    fn main_switch_off_dims_the_app_switches_and_keeps_their_values() {
        let pane = pane_with(
            ScreenTextAccess::Denied,
            vec![screen_text_app("com.apple.mail", "Mail", true)],
        );

        let shown = pane.page(OcrAvailability::Ready, &SuggestionPlaces::default(), &english());

        assert_eq!(
            app_switches(&shown)
                .iter()
                .map(|switch| (switch.is_on, switch.is_enabled))
                .collect::<Vec<_>>(),
            [(true, false)]
        );
    }

    #[test]
    fn switch_of_an_app_with_suggestions_off_is_dimmed() {
        let pane = pane_with(
            ScreenTextAccess::Allowed,
            vec![
                screen_text_app("com.apple.mail", "Mail", true),
                screen_text_app("slack.exe", "Slack", true),
            ],
        );
        let places = SuggestionPlaces {
            apps: vec![suggestion_app("com.apple.mail", "Mail", false)],
            ..SuggestionPlaces::default()
        };

        let shown = pane.page(OcrAvailability::Ready, &places, &english());

        assert_eq!(
            app_switches(&shown)
                .iter()
                .map(|switch| (switch.app_id.as_str(), switch.is_on, switch.is_enabled))
                .collect::<Vec<_>>(),
            [("com.apple.mail", true, false), ("slack.exe", true, true)]
        );
    }

    #[test]
    fn empty_list_says_that_it_has_no_apps() {
        let pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let shown = pane.page(OcrAvailability::Ready, &SuggestionPlaces::default(), &english());

        assert_eq!(
            shown.sections[1].rows,
            [Row::Message(Message {
                text: "No suggestion showed in an app yet.".to_owned(),
                button: None,
            })]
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

        let shown = pane.page(
            OcrAvailability::NotPermitted,
            &SuggestionPlaces::default(),
            &english(),
        );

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
            ready.page(OcrAvailability::Ready, &SuggestionPlaces::default(), &english()),
            ready.page(
                OcrAvailability::Unsupported,
                &SuggestionPlaces::default(),
                &english(),
            ),
            off.page(
                OcrAvailability::NotPermitted,
                &SuggestionPlaces::default(),
                &english(),
            ),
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
        ];

        let changes = actions.map(|action| pane.on_action(action));

        assert_eq!(changes, [false; 3]);
    }

    #[test]
    fn typed_app_is_added_one_time() {
        let mut pane = pane_with(ScreenTextAccess::Allowed, Vec::new());

        let changes = [
            pane.add_app(&screen_text_app("slack.exe", "Slack", true)),
            pane.add_app(&screen_text_app("slack.exe", "Slack", true)),
        ];

        assert_eq!(changes, [true, false]);
    }
}
