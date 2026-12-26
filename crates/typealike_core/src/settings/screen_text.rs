//! The settings of the Copied and screen text pane: where TypeAlike reads the text near the text field.

use crate::desktop::Surroundings;
use crate::settings::known_apps::{insert_in_name_order, is_password_manager};

/// Whether suggestions may use the text near the text field on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenTextAccess {
    /// TypeAlike reads the screen text in each app that is on in the list of the Copied and screen text pane.
    #[default]
    Allowed,
    /// TypeAlike reads no screen text.
    Denied,
}

/// Whether suggestions may also use the screen text of the app that the user used just before the
/// app where they type now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviousAppText {
    /// Suggestions use only the screen text of the app where the user types.
    Off,
    /// For a few minutes after the user goes to another app, suggestions also use the text in the
    /// window of the app before it.
    #[default]
    On,
}

/// Whether the screen text of a terminal counts as the text of a recent app. A terminal can show
/// passwords and keys, so the user must turn it on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecentTerminalText {
    /// A terminal gives its screen text to other apps only when its earlier writing is shared with
    /// all apps. A terminal inside another app gives none.
    #[default]
    Off,
    /// Each terminal gives its screen text to other apps, also a terminal inside another app.
    On,
}

/// An app of the Copied and screen text pane, and whether TypeAlike reads the screen text in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenTextApp {
    /// The id of the app, as [`Surroundings::app_id`] gives it.
    pub app_id: String,
    /// The name of the app, as the user knows it.
    pub app_name: String,
    /// The full path of the program of the app, as [`Surroundings::app_path`] gives it.
    pub app_path: Option<String>,
    /// Whether TypeAlike reads the screen text in the app.
    pub is_on: bool,
}

impl ScreenTextApp {
    /// The entry of the app of `surroundings`, which is on unless the app is a password manager.
    /// `None` when the app has no id.
    pub(crate) fn of(surroundings: &Surroundings) -> Option<Self> {
        let app_id = surroundings.app_id.clone()?;
        Some(Self {
            app_name: surroundings.app_name.clone().unwrap_or_else(|| app_id.clone()),
            app_path: surroundings.app_path.clone(),
            is_on: !is_password_manager(&app_id),
            app_id,
        })
    }
}

/// Where TypeAlike reads the text near the text field on the screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScreenTextSettings {
    /// The main switch: whether TypeAlike reads screen text in any app.
    pub access: ScreenTextAccess,
    /// The apps where the user typed, in alphabetical order of their names.
    pub apps: Vec<ScreenTextApp>,
    /// Whether suggestions also use the screen text of the recent apps. It counts only while
    /// [`access`](Self::access) allows the screen text ([`uses_previous_app`](Self::uses_previous_app)).
    pub previous_app: PreviousAppText,
    /// Whether the recent apps include each terminal. It counts only while the screen text of the
    /// recent apps is on ([`uses_recent_terminals`](Self::uses_recent_terminals)).
    pub recent_terminals: RecentTerminalText,
}

impl ScreenTextSettings {
    /// Whether TypeAlike reads the screen text in the app with `app_id`. An app that is not in the
    /// list yet is on, unless it is a password manager.
    ///
    /// ```
    /// use typealike_core::settings::ScreenTextSettings;
    ///
    /// let settings = ScreenTextSettings::default();
    ///
    /// assert!(settings.allows("com.apple.mail"));
    /// assert!(!settings.allows("com.1password.1password"));
    /// ```
    #[must_use]
    pub fn allows(&self, app_id: &str) -> bool {
        let entry = self.apps.iter().find(|app| app.app_id == app_id);
        self.access == ScreenTextAccess::Allowed
            && entry.map_or_else(|| !is_password_manager(app_id), |app| app.is_on)
    }

    /// Whether suggestions also use the screen text of the recent apps: the main switch and the
    /// switch of the recent apps are on. While the main switch is off, the switch of the previous
    /// app counts as off and keeps its value.
    ///
    /// ```
    /// use typealike_core::settings::{PreviousAppText, ScreenTextAccess, ScreenTextSettings};
    ///
    /// let off = ScreenTextSettings { access: ScreenTextAccess::Denied, ..ScreenTextSettings::default() };
    ///
    /// assert!(ScreenTextSettings::default().uses_previous_app());
    /// assert!(!off.uses_previous_app());
    /// assert_eq!(off.previous_app, PreviousAppText::On);
    /// ```
    #[must_use]
    pub fn uses_previous_app(&self) -> bool {
        self.access == ScreenTextAccess::Allowed && self.previous_app == PreviousAppText::On
    }

    /// Whether suggestions in another app may use the screen text of the app with `app_id`: the
    /// screen text of the recent apps is on, the app is on in the list, and it is not a password
    /// manager, also when the user turned it on in the list.
    ///
    /// ```
    /// use typealike_core::settings::{PreviousAppText, ScreenTextApp, ScreenTextSettings};
    ///
    /// let password_manager = ScreenTextApp {
    ///     app_id: "com.1password.1password".to_owned(),
    ///     app_name: "1Password".to_owned(),
    ///     app_path: None,
    ///     is_on: true,
    /// };
    /// let settings = ScreenTextSettings { apps: vec![password_manager], ..ScreenTextSettings::default() };
    /// let off = ScreenTextSettings { previous_app: PreviousAppText::Off, ..ScreenTextSettings::default() };
    ///
    /// assert!(settings.allows_previous_app("com.apple.Numbers"));
    /// assert!(!settings.allows_previous_app("com.1password.1password"));
    /// assert!(!off.allows_previous_app("com.apple.Numbers"));
    /// ```
    #[must_use]
    pub fn allows_previous_app(&self, app_id: &str) -> bool {
        self.uses_previous_app() && self.allows(app_id) && !is_password_manager(app_id)
    }

    /// Whether each terminal gives its screen text to other apps: the screen text of the recent apps
    /// and the switch of the terminals are on.
    ///
    /// ```
    /// use typealike_core::settings::{PreviousAppText, RecentTerminalText, ScreenTextSettings};
    ///
    /// let on = ScreenTextSettings { recent_terminals: RecentTerminalText::On, ..ScreenTextSettings::default() };
    /// let no_recent_apps = ScreenTextSettings { previous_app: PreviousAppText::Off, ..on.clone() };
    ///
    /// assert!(on.uses_recent_terminals());
    /// assert!(!no_recent_apps.uses_recent_terminals());
    /// assert!(!ScreenTextSettings::default().uses_recent_terminals());
    /// ```
    #[must_use]
    pub fn uses_recent_terminals(&self) -> bool {
        self.uses_previous_app() && self.recent_terminals == RecentTerminalText::On
    }

    /// Adds `app` to the list in its alphabetical place, unless the list has an app with its id.
    /// Returns whether the list changed.
    pub(crate) fn add(&mut self, app: &ScreenTextApp) -> bool {
        insert_in_name_order(&mut self.apps, app, |app| &app.app_id, |app| &app.app_name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::screen_text_app;

    fn surroundings_of(app_id: Option<&str>, app_name: Option<&str>) -> Surroundings {
        Surroundings {
            app_id: app_id.map(str::to_owned),
            app_name: app_name.map(str::to_owned),
            app_path: Some("C:\\Program Files\\App\\app.exe".to_owned()),
            ..Surroundings::default()
        }
    }

    #[test]
    fn new_app_entry_is_on_unless_the_app_is_a_password_manager() {
        let cases = [
            ("com.apple.mail", true),
            ("slack.exe", true),
            ("com.1password.1password", false),
            ("KeePassXC.exe", false),
        ];

        let switches = cases.map(|(app_id, _)| {
            ScreenTextApp::of(&surroundings_of(Some(app_id), Some("App"))).map(|entry| entry.is_on)
        });

        assert_eq!(switches, cases.map(|(_, is_on)| Some(is_on)));
    }

    #[test]
    fn app_entry_keeps_the_path_of_the_app() {
        let entry = ScreenTextApp::of(&surroundings_of(Some("notepad.exe"), Some("Notepad")));

        assert_eq!(
            entry,
            Some(ScreenTextApp {
                app_path: Some("C:\\Program Files\\App\\app.exe".to_owned()),
                ..screen_text_app("notepad.exe", "Notepad", true)
            })
        );
    }

    #[test]
    fn app_without_a_name_is_named_by_its_id() {
        let entry = ScreenTextApp::of(&surroundings_of(Some("notepad.exe"), None));

        assert_eq!(
            entry,
            Some(ScreenTextApp {
                app_path: Some("C:\\Program Files\\App\\app.exe".to_owned()),
                ..screen_text_app("notepad.exe", "notepad.exe", true)
            })
        );
    }

    #[test]
    fn app_without_an_id_has_no_entry() {
        let entry = ScreenTextApp::of(&surroundings_of(None, Some("Mail")));

        assert_eq!(entry, None);
    }

    #[test]
    fn app_switch_decides_for_its_app() {
        let settings = ScreenTextSettings {
            access: ScreenTextAccess::Allowed,
            apps: vec![
                screen_text_app("com.apple.mail", "Mail", false),
                screen_text_app("com.1password.1password", "1Password", true),
            ],
            ..ScreenTextSettings::default()
        };

        let allowed = ["com.apple.mail", "com.1password.1password", "com.apple.notes"]
            .map(|app_id| settings.allows(app_id));

        assert_eq!(allowed, [false, true, true]);
    }

    #[test]
    fn main_switch_off_allows_no_app() {
        let settings = ScreenTextSettings {
            access: ScreenTextAccess::Denied,
            apps: vec![screen_text_app("com.apple.mail", "Mail", true)],
            ..ScreenTextSettings::default()
        };

        let allowed = ["com.apple.mail", "com.apple.notes"].map(|app_id| settings.allows(app_id));

        assert_eq!(allowed, [false, false]);
    }

    #[test]
    fn previous_app_text_counts_only_while_the_main_switch_is_on() {
        let cases = [
            (ScreenTextAccess::Allowed, PreviousAppText::On, true),
            (ScreenTextAccess::Allowed, PreviousAppText::Off, false),
            (ScreenTextAccess::Denied, PreviousAppText::On, false),
            (ScreenTextAccess::Denied, PreviousAppText::Off, false),
        ];

        let uses = cases.map(|(access, previous_app, _)| {
            ScreenTextSettings {
                access,
                previous_app,
                ..ScreenTextSettings::default()
            }
            .uses_previous_app()
        });

        assert_eq!(uses, cases.map(|(.., expected)| expected));
    }

    #[test]
    fn previous_app_text_is_on_by_default() {
        let settings = ScreenTextSettings::default();

        assert_eq!(settings.previous_app, PreviousAppText::On);
    }

    #[test]
    fn apps_go_in_alphabetical_order_of_their_names() {
        let mut settings = ScreenTextSettings::default();

        let added = [
            screen_text_app("slack.exe", "Slack", true),
            screen_text_app("com.apple.mail", "mail", true),
            screen_text_app("b.exe", "Bear", true),
        ]
        .map(|entry| settings.add(&entry));

        assert_eq!(added, [true; 3]);
        assert_eq!(
            settings
                .apps
                .iter()
                .map(|entry| entry.app_name.as_str())
                .collect::<Vec<_>>(),
            ["Bear", "mail", "Slack"]
        );
    }

    #[test]
    fn known_app_is_not_added_again() {
        let mut settings = ScreenTextSettings {
            access: ScreenTextAccess::Allowed,
            apps: vec![screen_text_app("com.apple.mail", "Mail", false)],
            ..ScreenTextSettings::default()
        };

        let added = settings.add(&screen_text_app("com.apple.mail", "Mail", true));

        assert!(!added);
        assert_eq!(settings.apps, [screen_text_app("com.apple.mail", "Mail", false)]);
    }
}
