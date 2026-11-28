//! Converts the screen text settings to and from the format of the settings file.

use serde::{Deserialize, Serialize};
use typealike_core::settings::{
    OcrLevel, OcrLevelChoice, ScreenTextAccess, ScreenTextApp, ScreenTextSettings,
};

#[derive(Debug, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct StoredScreenText {
    access: StoredScreenTextAccess,
    apps: Vec<StoredScreenTextApp>,
    /// `None` in a file of an older version, which has only `ocr_level`.
    #[serde(default)]
    ocr_choice: Option<StoredOcrChoice>,
    /// The level of an older version. Its default, Fast, was also saved for a user who never
    /// picked a level, so Fast becomes the automatic choice.
    #[serde(default, skip_serializing)]
    ocr_level: Option<StoredOcrLevel>,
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
enum StoredOcrLevel {
    Fast,
    Accurate,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum StoredOcrChoice {
    Automatic,
    Fast,
    Accurate,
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
        let ocr_choice = match settings.ocr_level {
            OcrLevelChoice::Automatic => StoredOcrChoice::Automatic,
            OcrLevelChoice::Fixed(OcrLevel::Fast) => StoredOcrChoice::Fast,
            OcrLevelChoice::Fixed(OcrLevel::Accurate) => StoredOcrChoice::Accurate,
        };
        Self {
            access,
            apps,
            ocr_choice: Some(ocr_choice),
            ocr_level: None,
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
        let ocr_level = match (stored.ocr_choice, stored.ocr_level) {
            (Some(StoredOcrChoice::Automatic), _) | (None, None | Some(StoredOcrLevel::Fast)) => {
                OcrLevelChoice::Automatic
            }
            (Some(StoredOcrChoice::Fast), _) => OcrLevelChoice::Fixed(OcrLevel::Fast),
            (Some(StoredOcrChoice::Accurate), _) | (None, Some(StoredOcrLevel::Accurate)) => {
                OcrLevelChoice::Fixed(OcrLevel::Accurate)
            }
        };
        Self {
            access,
            apps,
            ocr_level,
        }
    }
}
