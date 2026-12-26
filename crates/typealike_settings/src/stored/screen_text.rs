//! Converts the screen text settings to and from the format of the settings file.

use serde::{Deserialize, Serialize};
use typealike_core::settings::{
    PreviousAppText, RecentTerminalText, ScreenTextAccess, ScreenTextApp, ScreenTextSettings,
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct StoredScreenText {
    access: StoredScreenTextAccess,
    apps: Vec<StoredScreenTextApp>,
    previous_app: StoredPreviousAppText,
    recent_terminals: StoredRecentTerminalText,
}

impl Default for StoredScreenText {
    fn default() -> Self {
        ScreenTextSettings::default().into()
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum StoredScreenTextAccess {
    Allowed,
    Denied,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum StoredPreviousAppText {
    Off,
    On,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum StoredRecentTerminalText {
    Off,
    On,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredScreenTextApp {
    app_id: String,
    app_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    app_path: Option<String>,
    is_on: bool,
}

impl From<ScreenTextSettings> for StoredScreenText {
    fn from(settings: ScreenTextSettings) -> Self {
        let access = match settings.access {
            ScreenTextAccess::Allowed => StoredScreenTextAccess::Allowed,
            ScreenTextAccess::Denied => StoredScreenTextAccess::Denied,
        };
        let apps = settings
            .apps
            .into_iter()
            .map(|app| StoredScreenTextApp {
                app_id: app.app_id,
                app_name: app.app_name,
                app_path: app.app_path,
                is_on: app.is_on,
            })
            .collect();
        let previous_app = match settings.previous_app {
            PreviousAppText::Off => StoredPreviousAppText::Off,
            PreviousAppText::On => StoredPreviousAppText::On,
        };
        let recent_terminals = match settings.recent_terminals {
            RecentTerminalText::Off => StoredRecentTerminalText::Off,
            RecentTerminalText::On => StoredRecentTerminalText::On,
        };
        Self {
            access,
            apps,
            previous_app,
            recent_terminals,
        }
    }
}

impl From<StoredScreenText> for ScreenTextSettings {
    fn from(stored: StoredScreenText) -> Self {
        let access = match stored.access {
            StoredScreenTextAccess::Allowed => ScreenTextAccess::Allowed,
            StoredScreenTextAccess::Denied => ScreenTextAccess::Denied,
        };
        let apps = stored
            .apps
            .into_iter()
            .map(|app| ScreenTextApp {
                app_id: app.app_id,
                app_name: app.app_name,
                app_path: app.app_path,
                is_on: app.is_on,
            })
            .collect();
        let previous_app = match stored.previous_app {
            StoredPreviousAppText::Off => PreviousAppText::Off,
            StoredPreviousAppText::On => PreviousAppText::On,
        };
        let recent_terminals = match stored.recent_terminals {
            StoredRecentTerminalText::Off => RecentTerminalText::Off,
            StoredRecentTerminalText::On => RecentTerminalText::On,
        };
        Self {
            access,
            apps,
            previous_app,
            recent_terminals,
        }
    }
}
