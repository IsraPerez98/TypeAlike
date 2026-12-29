//! The services that the controller uses, and the way their answers come back to it.

use std::fmt;
use std::sync::Arc;

use crate::desktop::{CursorLook, EnergySaver, FullScreenActivity, GameActivity, ScreenRead, ScreenReadId};
use crate::history::{HistoryEntry, WritingHistory};
use crate::hub::{HubEvent, ModelHub};
use crate::inference::{Backend, InferenceEvent, ModelRunner};
use crate::localization::UiLanguage;
use crate::release::{
    Build, DownloadedRelease, ReleaseDownloadFailed, ReleaseFeed, ReleaseReadFailed, ReleaseTag,
};
use crate::settings::{Autostart, SettingsStore};
use crate::settings_window::about::Library;
use crate::settings_window::languages::LanguageChoice;
use crate::setup::TrayPlace;
use crate::spelling::{DictionaryEvent, DictionaryHub, OsDictionaries};
use crate::suggestion_log::SuggestionLog;

/// Who picks the backend that runs each model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackendChoice {
    /// The user, in the Models pane.
    User,
    /// The platform, which runs each model on this backend.
    Platform(Backend),
}

/// What the platform tells the controller when TypeAlike starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Startup {
    /// Who picks the backend that runs each model.
    pub backend_choice: BackendChoice,
    /// Who picks the languages whose dictionaries check the words of suggestions.
    pub language_choice: LanguageChoice,
    /// Whether the energy saver of the computer is on. The platform reports each later change to
    /// [`Controller::on_energy_saver`](super::Controller::on_energy_saver).
    pub energy_saver: EnergySaver,
    /// Whether a game is in front. The platform reports each later change to
    /// [`Controller::on_game`](super::Controller::on_game).
    pub game: GameActivity,
    /// Whether an app in full screen is in front. The platform reports each later change to
    /// [`Controller::on_full_screen`](super::Controller::on_full_screen).
    pub full_screen: FullScreenActivity,
    /// The language of the texts that TypeAlike shows while the user picked no language in the
    /// settings, from the preferred languages of the user ([`UiLanguage::for_preferred`]).
    pub ui_language: UiLanguage,
    /// Where the platform shows the icon of TypeAlike, which the setup tells the user.
    pub tray: TrayPlace,
    /// Whether the controller collects the facts of the suggestion log
    /// ([`Shell::record_fact`](super::Shell::record_fact)).
    pub suggestion_log: SuggestionLog,
}

/// The answer of a service, or a turn that the controller asked for. The platform gives it back to
/// the controller on the thread that runs the controller, after the event that runs now.
#[derive(Debug, Clone, PartialEq)]
pub enum Delivery {
    /// For the Models pane.
    Hub(HubEvent),
    /// For the Writing languages pane.
    Dictionary(DictionaryEvent),
    /// For the load of the suggestion model.
    SuggestionModel(InferenceEvent),
    /// For the ghost text at the caret.
    Suggestion(InferenceEvent),
    /// For the model that TypeAlike recommends before the first download.
    Recommendation(InferenceEvent),
    /// The answer to a read of the screen that [`Shell::read_screen`](super::Shell::read_screen) started.
    Screen(ScreenRead),
    /// The look at the block cursor of the read of the screen `read`, before the text of that read.
    /// The answer of the read ([`Delivery::Screen`]) holds the same look. A platform gives it when
    /// its read finds the cursor much sooner than the text, so that the mirror moves to the cursor
    /// sooner.
    CursorLook {
        /// The read that runs.
        read: ScreenReadId,
        /// The blocks that the capture of the read found.
        look: CursorLook,
    },
    /// The end of a wait for the OCR, also when it failed: the warm-up that
    /// [`Shell::warm_up_ocr`](super::Shell::warm_up_ocr) started, a later load of the OCR, or a
    /// recognition that ran after the platform answered its read without lines.
    OcrWaitEnded,
    /// The newest release, for the check for updates of the About pane.
    Release(Result<ReleaseTag, ReleaseReadFailed>),
    /// The downloaded release, which the About pane installs.
    ReleaseDownload(Result<DownloadedRelease, ReleaseDownloadFailed>),
    /// The entries of the earlier writing that [`WritingHistory::load`] read.
    History(Vec<HistoryEntry>),
    /// The turn after a key whose request at the caret waits for new guesses of the dictionary,
    /// so that the key reaches the app before the dictionary answers.
    GuessTurn,
}

/// Takes a delivery from any thread to the thread that runs the controller, and gives it to
/// [`Controller::on_delivery`](super::Controller::on_delivery) there.
pub type DeliverySink = Arc<dyn Fn(Delivery) + Send + Sync>;

/// The services that the controller uses.
pub struct Services {
    /// Finds, downloads and deletes models for the Models pane.
    pub hub: Box<dyn ModelHub>,
    /// Loads the suggestion model, and completes the text that the user types.
    pub runner: Box<dyn ModelRunner>,
    /// Keeps the settings that the user changes in the settings window.
    pub settings_store: Box<dyn SettingsStore>,
    /// Starts TypeAlike at login when the user turns it on in the General pane.
    pub autostart: Box<dyn Autostart>,
    /// Keeps the earlier writing of the user while the Earlier writing pane allows it.
    pub history: Box<dyn WritingHistory>,
    /// The spelling dictionaries of the OS, which know the words of the languages that the user
    /// writes, so that a suggestion stops before a word that the model made up.
    pub os_dictionaries: Box<dyn OsDictionaries>,
    /// Downloads the dictionaries of the languages that the OS has no dictionary for, on an OS that
    /// has few of them.
    pub dictionary_hub: Option<Box<dyn DictionaryHub>>,
    /// Finds, downloads and installs the newest release of TypeAlike for the About pane.
    pub releases: Box<dyn ReleaseFeed>,
    /// The third-party libraries of the build, which the About pane lists with their licenses.
    pub libraries: &'static [Library],
    /// The identity of the build, which the About pane shows. A development build never installs
    /// a new release by itself.
    pub build: Build,
}

impl fmt::Debug for Services {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Services").finish_non_exhaustive()
    }
}

/// Returns a sink that gives each event to `deliver`, wrapped by `wrap`.
pub(super) fn delivering_sink<Event: 'static>(
    deliver: &DeliverySink,
    wrap: fn(Event) -> Delivery,
) -> Arc<dyn Fn(Event) + Send + Sync> {
    let deliver = Arc::clone(deliver);
    Arc::new(move |event| deliver(wrap(event)))
}
