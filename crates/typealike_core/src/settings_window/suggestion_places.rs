//! The Apps and websites pane of the settings window: the apps and the websites where suggestions
//! show, the rule for private windows, and the page of each app with its settings.

use std::iter;

use crate::localization::{MessageArgument, Translations};
use crate::settings::{
    HistoryAccess, HistoryScope, PersonalizationSettings, PrivateWindowRule, ScreenTextAccess,
    ScreenTextSettings, SuggestionApp, SuggestionPlaces,
};
use crate::settings_window::controls::{
    SUGGESTED_APPS_FOOTER, app_list_section, choice_index, choice_titles, list_section, replace_if_changed,
};
use crate::settings_window::personalization::{APP_PREFIX as HISTORY_APP_PREFIX, TURN_ON_HISTORY};
use crate::settings_window::screen_text::{APP_SWITCH_PREFIX as SCREEN_TEXT_APP_PREFIX, TURN_ON_SCREEN_TEXT};
use crate::settings_window::view::{
    AppPicker, AppSwitch, Button, ControlId, Message, Page, PageIcon, Row, RowIcon, Section, SettingsInput,
    SiteSwitch, Switch,
};

/// Something the user did in the Apps and websites pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SuggestionPlacesAction {
    /// Turned the switch of the app with this id on or off.
    SwitchApp {
        /// The id of the app.
        app_id: String,
        /// Whether the switch is on now.
        is_on: bool,
    },
    /// Turned the switch of the website with this host on or off.
    SwitchSite {
        /// The host of the website.
        host: String,
        /// Whether the switch is on now.
        is_on: bool,
    },
    /// Turned on or off the switch that stops suggestions in private windows.
    SwitchPrivateWindows(PrivateWindowRule),
    /// Opened the page of the app with this id.
    OpenApp(String),
    /// Went back from the page of an app to the list of the apps.
    BackToApps,
    /// Pressed the link on another page that shows the list of the apps.
    ShowAppList,
}

const APP_SWITCH_PREFIX: &str = "suggestions-app:";
const SITE_SWITCH_PREFIX: &str = "suggestions-site:";
const OPEN_APP_PREFIX: &str = "suggestions-app-open:";
const BACK_TO_APPS: &str = "app-page-back";
const APP_LIST_LINK: &str = "app-list-link";
pub(crate) const PRIVATE_WINDOWS: &str = "private-windows";

/// State of the Apps and websites pane: the switch of each app and of each website, and the app
/// whose page shows.
///
/// ```
/// use typealike_core::settings::SuggestionPlaces;
/// use typealike_core::settings_window::suggestion_places::{
///     SuggestionPlacesAction, SuggestionPlacesPane,
/// };
///
/// let mut pane = SuggestionPlacesPane::new(SuggestionPlaces::default());
/// pane.add_site("bank.example");
///
/// let is_changed = pane.on_action(SuggestionPlacesAction::SwitchSite {
///     host: "bank.example".to_owned(),
///     is_on: false,
/// });
///
/// assert!(is_changed);
/// assert!(!pane.settings().allows(None, Some("bank.example")));
/// ```
#[derive(Debug)]
pub struct SuggestionPlacesPane {
    settings: SuggestionPlaces,
    shown_app: Option<String>,
}

impl SuggestionPlacesPane {
    /// Creates a pane that shows `settings` in the list of the apps.
    #[must_use]
    pub fn new(settings: SuggestionPlaces) -> Self {
        Self {
            settings,
            shown_app: None,
        }
    }

    /// Returns the settings that the pane shows.
    #[must_use]
    pub fn settings(&self) -> &SuggestionPlaces {
        &self.settings
    }

    /// Adds `app`, where the user typed, to the list when the list does not have it. Returns
    /// whether the settings changed.
    pub fn add_app(&mut self, app: &SuggestionApp) -> bool {
        self.settings.add_app(app)
    }

    /// Adds the website `host`, where the user typed, to the list when the list does not have it.
    /// Returns whether the settings changed.
    pub fn add_site(&mut self, host: &str) -> bool {
        self.settings.add_site(host)
    }

    /// Handles a user action. Returns whether the settings changed.
    pub fn on_action(&mut self, action: SuggestionPlacesAction) -> bool {
        let switch = match action {
            SuggestionPlacesAction::SwitchPrivateWindows(rule) => {
                return replace_if_changed(&mut self.settings.private_windows, rule);
            }
            SuggestionPlacesAction::OpenApp(app_id) => {
                self.shown_app = Some(app_id);
                return false;
            }
            SuggestionPlacesAction::BackToApps | SuggestionPlacesAction::ShowAppList => {
                self.shown_app = None;
                return false;
            }
            SuggestionPlacesAction::SwitchApp { app_id, is_on } => self
                .settings
                .apps
                .iter_mut()
                .find(|app| app.app_id == app_id)
                .map(|app| (&mut app.is_on, is_on)),
            SuggestionPlacesAction::SwitchSite { host, is_on } => self
                .settings
                .sites
                .iter_mut()
                .find(|site| site.host == host)
                .map(|site| (&mut site.is_on, is_on)),
        };
        switch.is_some_and(|(slot, is_on)| replace_if_changed(slot, is_on))
    }

    /// Returns the action of `input`, when `input` is for a control of the pane, or for the link
    /// to the list of the apps on another page.
    #[must_use]
    pub fn action_for(&self, input: &SettingsInput) -> Option<SuggestionPlacesAction> {
        match input {
            SettingsInput::Toggled { id, is_on } => switch_action(id.as_str(), *is_on),
            SettingsInput::Pressed(id) => match id.as_str() {
                BACK_TO_APPS => Some(SuggestionPlacesAction::BackToApps),
                APP_LIST_LINK => Some(SuggestionPlacesAction::ShowAppList),
                id => id
                    .strip_prefix(OPEN_APP_PREFIX)
                    .map(|app_id| SuggestionPlacesAction::OpenApp(app_id.to_owned())),
            },
            _ => None,
        }
    }

    /// Returns the page that the pane shows now, with the texts of `translations`: the switch of
    /// private windows, the list of the apps and the list of the websites, or the page of the app
    /// that the user opened. The page of an app shows the `screen_text` and the `personalization`
    /// settings of the app.
    #[must_use]
    pub fn page(
        &self,
        screen_text: &ScreenTextSettings,
        personalization: &PersonalizationSettings,
        translations: &Translations,
    ) -> Page {
        let shown_app = self
            .shown_app
            .as_ref()
            .and_then(|app_id| self.settings.apps.iter().find(|app| app.app_id == *app_id));
        let sections = match shown_app {
            Some(app) => vec![app_page(app, screen_text, personalization, translations)],
            None => self.list_sections(translations),
        };
        Page {
            title: translations.text("suggestion-places-title"),
            icon: PageIcon::AppGrid,
            sections,
        }
    }

    fn list_sections(&self, translations: &Translations) -> Vec<Section> {
        let sites = list_section(
            translations.text("suggestion-places-websites"),
            translations.text("suggestion-places-no-websites"),
            self.site_rows(translations),
            translations.text("suggestion-places-websites-footer"),
        );
        let private_windows = Switch {
            id: ControlId::new(PRIVATE_WINDOWS),
            icon: RowIcon::Lock,
            label: translations.text("suggestion-places-private-windows"),
            description: translations.text("suggestion-places-private-windows-description"),
            is_on: self.settings.private_windows == PrivateWindowRule::StopSuggestions,
            note: None,
        };
        vec![
            Section::new(vec![Row::Switch(private_windows)]),
            app_list_section(self.app_rows(translations), SUGGESTED_APPS_FOOTER, translations),
            sites,
        ]
    }

    fn app_rows(&self, translations: &Translations) -> Vec<Row> {
        self.settings
            .apps
            .iter()
            .map(|app| {
                let name = [("app", MessageArgument::Text(&app.app_name))];
                Row::AppSwitch(AppSwitch {
                    label: app.app_name.clone(),
                    open: Some(Button {
                        id: ControlId::from(format!("{OPEN_APP_PREFIX}{}", app.app_id)),
                        label: translations.text_with("app-list-open", &name),
                        is_enabled: true,
                    }),
                    ..suggestion_switch(app, translations)
                })
            })
            .collect()
    }

    fn site_rows(&self, translations: &Translations) -> Vec<Row> {
        self.settings
            .sites
            .iter()
            .map(|site| {
                Row::SiteSwitch(SiteSwitch {
                    id: ControlId::from(format!("{SITE_SWITCH_PREFIX}{}", site.host)),
                    host: site.host.clone(),
                    switch_name: translations.text_with(
                        "badge-site-suggestions",
                        &[("host", MessageArgument::Text(&site.host))],
                    ),
                    is_on: site.is_on,
                })
            })
            .collect()
    }
}

/// Returns the section of the link that shows the list of the apps, for the pages of the settings
/// that each app can change.
#[must_use]
pub(crate) fn app_list_link(translations: &Translations) -> Section {
    Section::new(vec![Row::Link(Button {
        id: ControlId::new(APP_LIST_LINK),
        label: translations.text("app-list-link"),
        is_enabled: true,
    })])
}

fn switch_action(id: &str, is_on: bool) -> Option<SuggestionPlacesAction> {
    if id == PRIVATE_WINDOWS {
        return Some(SuggestionPlacesAction::SwitchPrivateWindows(if is_on {
            PrivateWindowRule::StopSuggestions
        } else {
            PrivateWindowRule::KeepSuggestions
        }));
    }
    if let Some(app_id) = id.strip_prefix(APP_SWITCH_PREFIX) {
        return Some(SuggestionPlacesAction::SwitchApp {
            app_id: app_id.to_owned(),
            is_on,
        });
    }
    id.strip_prefix(SITE_SWITCH_PREFIX)
        .map(|host| SuggestionPlacesAction::SwitchSite {
            host: host.to_owned(),
            is_on,
        })
}

/// The switch that shows suggestions in `app`, with the text of the badge menu.
fn suggestion_switch(app: &SuggestionApp, translations: &Translations) -> AppSwitch {
    let label = app_text("badge-app-suggestions", app, translations);
    AppSwitch {
        id: ControlId::from(format!("{APP_SWITCH_PREFIX}{}", app.app_id)),
        app_id: app.app_id.clone(),
        app_path: app.app_path.clone(),
        label: label.clone(),
        switch_name: label,
        is_on: app.is_on,
        is_enabled: true,
        open: None,
    }
}

/// The page of `app`: its rows with the texts and the settings of the badge menu, below a heading
/// with the name of the app and a button back to the list. Each row other than the suggestion
/// switch shows only when the list of its pane has the app, and is dimmed while suggestions are
/// off in the app or its main switch is off. A main switch that is off adds a message with a
/// button that turns it on.
fn app_page(
    app: &SuggestionApp,
    screen_text: &ScreenTextSettings,
    personalization: &PersonalizationSettings,
    translations: &Translations,
) -> Section {
    let rows = iter::once(Row::AppSwitch(suggestion_switch(app, translations)))
        .chain(screen_text_rows(app, screen_text, translations))
        .chain(earlier_writing_rows(app, personalization, translations))
        .collect();
    Section {
        heading: Some(app.app_name.clone()),
        back: Some(Button {
            id: ControlId::new(BACK_TO_APPS),
            label: translations.text("app-page-back"),
            is_enabled: true,
        }),
        rows,
        footer: Some(translations.text("app-page-footer")),
    }
}

fn screen_text_rows(
    app: &SuggestionApp,
    settings: &ScreenTextSettings,
    translations: &Translations,
) -> Vec<Row> {
    let Some(screen_app) = settings.apps.iter().find(|each| each.app_id == app.app_id) else {
        return Vec::new();
    };
    let is_allowed = settings.access == ScreenTextAccess::Allowed;
    let label = app_text("badge-app-screen-text", app, translations);
    let switch = Row::AppSwitch(AppSwitch {
        id: ControlId::from(format!("{SCREEN_TEXT_APP_PREFIX}{}", app.app_id)),
        app_id: app.app_id.clone(),
        app_path: app.app_path.clone(),
        label: label.clone(),
        switch_name: label,
        is_on: screen_app.is_on,
        is_enabled: app.is_on && is_allowed,
        open: None,
    });
    let off_message = (!is_allowed).then(|| {
        turn_on_message(
            ("app-page-screen-text-off", "app-page-turn-on-screen-text"),
            TURN_ON_SCREEN_TEXT,
            translations,
        )
    });
    iter::once(switch).chain(off_message).collect()
}

fn earlier_writing_rows(
    app: &SuggestionApp,
    settings: &PersonalizationSettings,
    translations: &Translations,
) -> Vec<Row> {
    let Some(history_app) = settings.apps.iter().find(|each| each.app_id == app.app_id) else {
        return Vec::new();
    };
    let is_on = settings.history == HistoryAccess::On;
    let picker = Row::AppPicker(AppPicker {
        id: ControlId::from(format!("{HISTORY_APP_PREFIX}{}", app.app_id)),
        app_id: app.app_id.clone(),
        app_path: app.app_path.clone(),
        label: app_text("badge-app-earlier-writing", app, translations),
        choices: choice_titles(&HistoryScope::CHOICES, translations),
        selected: choice_index(&HistoryScope::CHOICES, history_app.scope),
        is_enabled: app.is_on && is_on,
    });
    let off_message = (!is_on).then(|| {
        turn_on_message(
            ("app-page-earlier-writing-off", "app-page-turn-on-earlier-writing"),
            TURN_ON_HISTORY,
            translations,
        )
    });
    iter::once(picker).chain(off_message).collect()
}

/// A message that a main switch is off, with the `(text, button)` messages and a button `id` that
/// turns it on.
fn turn_on_message((text, button): (&str, &str), id: &'static str, translations: &Translations) -> Row {
    Row::Message(Message {
        text: translations.text(text),
        button: Some(Button {
            id: ControlId::new(id),
            label: translations.text(button),
            is_enabled: true,
        }),
    })
}

fn app_text(message: &str, app: &SuggestionApp, translations: &Translations) -> String {
    translations.text_with(message, &[("app", MessageArgument::Text(&app.app_name))])
}

#[cfg(test)]
mod tests;
