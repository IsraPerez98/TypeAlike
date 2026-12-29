//! Runs TypeAlike from the events of the platform: keys, clicks, timers, the tray menu, the
//! settings window and the answers of the services. The platform reports its events to the
//! [`Controller`] and does what the controller asks through the [`Shell`].

mod badge_place;
mod caret_wait;
mod ghost_view;
mod screen_wait;
mod services;
mod shell;
mod tab_hold;

pub use ghost_view::{Ghost, GhostPlacement, GhostView, WrappedLines};
pub use services::{BackendChoice, Delivery, DeliverySink, Services, Startup};
pub use shell::{AppWindowRead, CaretLook, CaretRead, FocusChange, GhostAtKey, Shell, SuggestionEnd, Timer};

use std::sync::Arc;
use std::time::Duration;
use std::{fmt, mem, slice};

use badge_place::line_end_badge;
use caret_wait::{CaretWait, GhostTiming, LookOutcome, RestSight};
use ghost_view::FieldRoom;
use screen_wait::FollowedWait;
use services::delivering_sink;
use tab_hold::TabHold;

use crate::app::{
    App, BROWSING_SETTLE_DELAY, BadgeCommand, BadgeMenu, BadgeSettings, BadgeView, GpuMemoryState,
    INPUT_SETTLE_DELAY, ModelPresence, SettledWork, TrayCommand, TrayOutcome, TrayView,
};
use crate::desktop::{
    AfterCaret, CopiedText, CursorLook, Desktop, EnergySaver, Field, FullScreenActivity, GameActivity,
    GpuMemory, LinesBelow, OcrAvailability, OcrStart, Permission, PermissionState, ScreenRead, ScreenReadId,
    ScreenRect, ScreenText, Surroundings, Timestamp,
};
use crate::diagnostics::KeptItems;
use crate::engine::{AfterAccept, NoGhostReason, Reaction};
use crate::history::{HistoryEntry, HistorySink, WritingHistory};
use crate::hub::ModelFile;
use crate::hub::{HubEvent, HubEventSink, HubRequest, ModelHub};
use crate::inference::{Backend, InferenceEvent, InferenceEventSink, InferenceRequest, ModelRunner};
use crate::key::{Disposition, Key, Press};
use crate::localization::Translations;
use crate::log_facts::ScreenWaitEnd;
use crate::release::{DownloadSink, ReleaseFeed, ReleaseReadFailed, ReleaseSink};
use crate::settings::{HistoryAccess, HistoryApp, Settings, SettingsStore, Setup, SuggestionApp};
use crate::settings_window::about::{AboutAction, AboutPane, AboutRequest};
use crate::settings_window::energy_saving::{EnergySavingAction, EnergySavingPane};
use crate::settings_window::general::{GeneralAction, GeneralPane, ResetPress, presses_reset};
use crate::settings_window::languages::{LanguagesAction, LanguagesOutcome, LanguagesPane, OsLanguages};
use crate::settings_window::models::{ModelsAction, ModelsPane};
use crate::settings_window::permissions;
use crate::settings_window::personalization::{
    PersonalizationAction, PersonalizationChange, PersonalizationPane,
};
use crate::settings_window::screen_text::{ScreenTextAction, ScreenTextPane};
use crate::settings_window::suggestion_model::SuggestionModelState;
use crate::settings_window::suggestion_places::{SuggestionPlacesAction, SuggestionPlacesPane};
use crate::settings_window::view::{PageIcon, Row, SettingsInput, SettingsView};
use crate::setup::{Opening, SetupAction, SetupContext, SetupFlow, SetupOutcome, SetupView, TrayPlace};
use crate::spelling::{
    DictionaryEvent, DictionaryEventSink, DictionaryHub, DictionaryRequest, OsDictionaries,
};
use crate::suggestion_log::logged_key;

/// The time that a host app takes to move its caret after a key. The ghost text and the badge
/// show after it, so that they show at the new caret.
const CARET_SETTLE_DELAY: Duration = Duration::from_millis(40);
/// The time between two looks at a caret that did not move yet after a key. A terminal moves its
/// caret only after the program in it writes the typed text back.
const CARET_MOVE_CHECK_DELAY: Duration = Duration::from_millis(20);
/// The most looks at the caret after a key, before the ghost text shows at the caret where it is.
const MAX_CARET_MOVE_CHECKS: u8 = 20;
/// The most looks at the caret that are left after a look that finds no caret and no field frame.
/// A window that draws its text itself gives neither at each look, but one read that failed in a
/// field also gives neither.
const MAX_CHECKS_WITHOUT_CARET_OR_FIELD: u8 = 2;
/// The wait for [`Timer::AfterKey`]: none, because the shell runs the timer only after the key
/// reaches the app.
const AFTER_KEY_DELAY: Duration = Duration::ZERO;
/// How long the suggestions in a field pause after Escape rejects the suggestion that shows.
const FIELD_PAUSE_DELAY: Duration = Duration::from_secs(10);
/// The time without a scroll event after which a scroll stopped.
const SCROLL_SETTLE_DELAY: Duration = Duration::from_millis(300);
/// The longest wait for the answer to a read of the screen. A read of the tree or an OCR answers
/// within about 200 ms. A read that never answers must not stop the later reads and the
/// preparation of the prompt.
const SCREEN_READ_DEADLINE: Duration = Duration::from_secs(5);
/// The time from the launch to the first check for a new version, so that the check does not
/// slow the load of the model.
const FIRST_UPDATE_CHECK_DELAY: Duration = Duration::from_secs(60);
/// The time between two checks for a new version.
const UPDATE_CHECK_INTERVAL: Duration = Duration::from_hours(24);
/// The shortest wait for the next check after a rate limit, so that a reset in the past or a clock
/// that differs from the clock of the service does not start the next check at once.
const MIN_RATE_LIMIT_WAIT: Duration = Duration::from_mins(5);

/// How far the load of the earlier writing is. The controller saves the earlier writing only after
/// the answer of its load, so that a save never replaces the entries that the store did not read.
#[derive(Debug, Clone, PartialEq, Eq)]
enum HistoryLoad {
    /// The controller did not start the load.
    NotStarted,
    /// The controller waits for the answer of the load. The app forgets the texts of the
    /// `forgotten_apps` again when the answer comes.
    Waiting { forgotten_apps: Vec<String> },
    /// The controller waits for the answer of the load, and the user deleted all earlier writing
    /// after its start. The answer gives no entries.
    WaitingAfterDelete,
    /// The app has the entries of the store.
    Done,
}

/// Something that the user did in a pane of the settings window.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PaneAction {
    General(GeneralAction),
    Languages(LanguagesAction),
    SuggestionPlaces(SuggestionPlacesAction),
    ScreenText(ScreenTextAction),
    Personalization(PersonalizationAction),
    EnergySaving(EnergySavingAction),
    Models(ModelsAction),
    Permissions(Permission),
    About(AboutAction),
    Setup(SetupAction),
    ResetSettings,
}

/// TypeAlike while it runs: the suggestions at the caret, the panes of the settings window and
/// the services, driven by the events of the platform.
pub struct Controller {
    app: App,
    translations: Translations,
    models: ModelsPane,
    suggestion_model: SuggestionModelState,
    general: GeneralPane,
    languages: LanguagesPane,
    suggestion_places: SuggestionPlacesPane,
    screen_text: ScreenTextPane,
    personalization: PersonalizationPane,
    energy_saving: EnergySavingPane,
    about: AboutPane,
    hub: Box<dyn ModelHub>,
    runner: Box<dyn ModelRunner>,
    settings_store: Box<dyn SettingsStore>,
    history: Box<dyn WritingHistory>,
    releases: Box<dyn ReleaseFeed>,
    os_dictionaries: Box<dyn OsDictionaries>,
    dictionary_hub: Option<Box<dyn DictionaryHub>>,
    /// How far the load of the entries of `history` is, which the controller reads only while the
    /// history is on.
    history_load: HistoryLoad,
    history_sink: HistorySink,
    hub_sink: HubEventSink,
    dictionary_sink: DictionaryEventSink,
    suggestion_model_sink: InferenceEventSink,
    suggestion_sink: InferenceEventSink,
    recommendation_sink: InferenceEventSink,
    release_sink: ReleaseSink,
    download_sink: DownloadSink,
    /// Gives the controller the turns that it asks for after an event.
    deliver: DeliverySink,
    caret_wait: CaretWait,
    /// The reason that the shell gets when the wait for the caret stops before the ghost text of
    /// the newest answer of a completion shows. `None` when no such ghost text waits.
    undrawn_answer: Option<NoGhostReason>,
    /// The event that ended the suggestion of the newest request before its answer came, for the
    /// reason [`NoGhostReason::SuggestionEnded`]. `None` while a suggestion shows or runs, and
    /// after an end by another event.
    suggestion_end: Option<SuggestionEnd>,
    /// Whether a ghost text of a part of the oldest running completion drew. The answer of that
    /// completion then gives the shell no reason for a missing ghost text.
    has_drawn_running_part: bool,
    /// The wait before the reads of a user who clicks around, for the suggestion log.
    followed_wait: FollowedWait,
    tab_hold: TabHold,
    /// The delay of the running [`Timer::StopUnload`], while a game or an app in full screen waits
    /// before the suggestion model unloads.
    unload_delay: Option<Duration>,
    /// Whether the Apps and websites, Copied and screen text or Earlier writing pane has an app or
    /// a website that the settings store does not have yet.
    has_unsaved_app: bool,
    /// The state of the setup window while it shows.
    setup: Option<SetupFlow>,
    /// Whether the next full setup that opens plays the intro: only the first one while
    /// TypeAlike runs.
    setup_opening: Opening,
    tray: TrayPlace,
}

impl fmt::Debug for Controller {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Controller")
            .field("app", &self.app)
            .field("caret_wait", &self.caret_wait)
            .field("tab_hold", &self.tab_hold)
            .finish_non_exhaustive()
    }
}

impl Controller {
    /// Starts TypeAlike with the saved `settings` and the `services`, and starts to load the
    /// suggestion model of `settings`, unless the energy saver, a game or an app in full screen of
    /// `startup` stops suggestions. The model is not in memory yet, so a game or an app in full
    /// screen at the start does not wait for its delay: the model loads at the first request that
    /// adds text after it. The services answer through `deliver`. When the backend choice of
    /// `startup` changes the saved backend, it saves the settings with the new backend.
    #[must_use]
    pub fn new(settings: Settings, services: Services, startup: Startup, deliver: &DeliverySink) -> Self {
        let Services {
            hub,
            runner,
            mut settings_store,
            autostart,
            history,
            os_dictionaries,
            dictionary_hub,
            releases,
            libraries,
            build,
        } = services;
        let mut app = App::new();
        app.use_suggestion_log(startup.suggestion_log);
        app.use_settings(&settings);
        app.use_energy_saver(startup.energy_saver);
        app.use_game(startup.game);
        app.use_full_screen(startup.full_screen);
        app.end_unload_wait();
        let os_languages = OsLanguages {
            preferred: os_dictionaries.preferred_languages(),
            available: os_dictionaries.available_languages(),
        };
        let catalog = dictionary_hub
            .as_ref()
            .map(|hub| hub.catalog())
            .unwrap_or_default();
        let languages = LanguagesPane::new(settings.spelling.clone(), os_languages, catalog)
            .with_language_choice(startup.language_choice);
        let energy_saving = EnergySavingPane::new(settings.energy_saving);
        let suggestion_places = SuggestionPlacesPane::new(settings.suggestion_places.clone());
        let screen_text = ScreenTextPane::new(settings.screen_text.clone());
        let personalization = PersonalizationPane::new(settings.personalization.clone());
        let saved_backend = settings.backend;
        let about = AboutPane::new(libraries, settings.updates, releases.self_update(), build);
        let general = match startup.backend_choice {
            BackendChoice::User => GeneralPane::new(settings),
            BackendChoice::Platform(backend) => GeneralPane::new(settings).with_platform_backend(backend),
        };
        if general.settings().backend != saved_backend {
            settings_store.save(general.settings());
        }
        let suggestion_model = SuggestionModelState::with_backend(general.settings().backend);
        let general = general
            .with_autostart(autostart)
            .with_system_language(startup.ui_language);
        let mut controller = Self {
            app,
            translations: Translations::new(general.language()),
            models: ModelsPane::new(),
            suggestion_model,
            general,
            languages,
            suggestion_places,
            screen_text,
            personalization,
            energy_saving,
            about,
            hub,
            runner,
            settings_store,
            history,
            releases,
            os_dictionaries,
            dictionary_hub,
            history_load: HistoryLoad::NotStarted,
            history_sink: delivering_sink(deliver, Delivery::History),
            hub_sink: delivering_sink(deliver, Delivery::Hub),
            dictionary_sink: delivering_sink(deliver, Delivery::Dictionary),
            suggestion_model_sink: delivering_sink(deliver, Delivery::SuggestionModel),
            suggestion_sink: delivering_sink(deliver, Delivery::Suggestion),
            recommendation_sink: delivering_sink(deliver, Delivery::Recommendation),
            release_sink: delivering_sink(deliver, Delivery::Release),
            download_sink: delivering_sink(deliver, Delivery::ReleaseDownload),
            deliver: Arc::clone(deliver),
            caret_wait: CaretWait::default(),
            undrawn_answer: None,
            suggestion_end: None,
            has_drawn_running_part: false,
            followed_wait: FollowedWait::new(startup.suggestion_log),
            tab_hold: TabHold::default(),
            unload_delay: None,
            has_unsaved_app: false,
            setup: None,
            setup_opening: Opening::Intro,
            tray: startup.tray,
        };
        controller.use_dictionaries();
        let requests = controller.languages.start();
        controller.submit_dictionary_requests(requests);
        controller.submit_model_request();
        controller.list_models_for_drafter();
        controller.read_gpu_memory_for_recommendation();
        controller.load_history_when_on();
        controller
    }

    /// Asks the hub for the downloaded models when the suggestion model has a drafter, so that the
    /// Models pane can ask for the drafter when it is missing.
    fn list_models_for_drafter(&mut self) {
        let has_drafter = self
            .general
            .settings()
            .suggestion_model
            .as_ref()
            .and_then(ModelFile::drafter)
            .is_some();
        if has_drafter {
            self.hub.submit(HubRequest::ListInstalled, &self.hub_sink);
        }
    }

    /// Opens the dictionary of each language that the user writes on its own, and gives them to
    /// the app, so that they check the words of the next suggestions. The app then also finds the
    /// language of a text.
    fn use_dictionaries(&mut self) {
        let dictionaries = self.languages.dictionaries();
        let mut spell_checkers = dictionaries
            .os
            .iter()
            .map(|language| self.os_dictionaries.open(slice::from_ref(language)))
            .collect::<Vec<_>>();
        if let Some(hub) = &self.dictionary_hub {
            spell_checkers.extend(
                dictionaries
                    .downloaded
                    .iter()
                    .map(|language| hub.open(slice::from_ref(language))),
            );
        }
        self.app.use_spell_checkers(spell_checkers);
    }

    fn submit_dictionary_requests(&mut self, requests: Vec<DictionaryRequest>) {
        let Some(hub) = &mut self.dictionary_hub else {
            return;
        };
        for request in requests {
            hub.submit(request, &self.dictionary_sink);
        }
    }

    /// Does what the Writing languages pane asks after a change: keeps its settings, gives the
    /// work to the dictionary hub, and opens the dictionaries again.
    fn apply_languages_outcome(&mut self, outcome: LanguagesOutcome) {
        if outcome.is_settings_change {
            self.keep_pane_settings();
        }
        self.submit_dictionary_requests(outcome.requests);
        if outcome.is_dictionary_change {
            self.use_dictionaries();
        }
    }

    fn on_dictionary_event(&mut self, event: DictionaryEvent, shell: &mut dyn Shell) {
        let outcome = self.languages.on_event(event);
        self.apply_languages_outcome(outcome);
        self.render_settings(shell);
    }

    /// The number of the items in each collection in memory that grows while TypeAlike runs, for
    /// the suggestion log.
    #[must_use]
    pub fn kept_items(&self) -> KeptItems {
        self.app.kept_items()
    }

    /// Returns what the tray icon and its menu must show now.
    #[must_use]
    pub fn tray_view(&self) -> TrayView {
        self.app.tray_view(&self.translations)
    }

    /// Shows the setup when TypeAlike starts, until the user finishes it, and starts the wait for
    /// the first check for a new version and the idle timeout. The platform calls this one time,
    /// after it can show windows.
    pub fn on_launch(&mut self, shell: &mut dyn Shell) {
        shell.start_timer(Timer::UpdateCheck, FIRST_UPDATE_CHECK_DELAY);
        self.restart_idle_timer(shell);
        if self.needs_setup() {
            self.open_setup(shell);
        }
    }

    /// Handles a close of the setup window by the user. The setup starts again at its first step
    /// the next time that it shows.
    pub fn on_setup_closed(&mut self) {
        self.setup = None;
    }

    /// Handles a key or a click of the user, or another app that comes to the front: TypeAlike
    /// waits for the input to settle again, and the idle timeout of the Energy saving pane starts
    /// again.
    pub fn on_input(&mut self, shell: &mut dyn Shell) {
        self.record_facts(None, shell);
        self.app.on_input();
        self.followed_wait.interrupt();
        shell.start_timer(Timer::InputSettle, INPUT_SETTLE_DELAY);
        if let Some(timeout) = self.energy_saving.settings().idle_timeout.duration() {
            shell.start_timer(Timer::Idle, timeout);
        }
    }

    /// Handles a key that the user pressed, before the key reaches the focused app. `key` is
    /// `None` for a press that the platform does not translate, such as a modifier key alone. The
    /// first key of a session also reads the screen, so that the prompt gets the newest messages.
    /// After the last part of a suggestion, a quick Tab does not reach the app while the next
    /// suggestion can still come and does not show yet. A key that the OS repeats while the user
    /// holds it gets no suggestion until the input settles.
    pub fn on_key_down(&mut self, key: Option<Key>, press: Press, shell: &mut dyn Shell) -> Disposition {
        let ghost_at_key = GhostAtKey::of(shell);
        if key.is_some_and(Key::edits_text) {
            self.followed_wait.end(ScreenWaitEnd::Key, shell);
        }
        self.refresh_focus(shell);
        let Some(key) = key else {
            return Disposition::Pass;
        };
        if self.tab_hold.holds(key, shell) {
            return Disposition::Swallow;
        }
        self.caret_wait.on_key(key);
        let had_offer = self.app.has_offer();
        let reaction = if self.caret_wait.is_rest() {
            self.app.on_key(key, press, &DesktopWithPendingRest(&*shell))
        } else {
            self.app.on_key(key, press, &*shell)
        };
        let disposition = self.apply(reaction, shell);
        self.note_suggestion_end(had_offer, SuggestionEnd::Key(logged_key(key)));
        if key == Key::Tab && disposition == Disposition::Pass {
            shell.record_passed_tab(ghost_at_key);
        }
        self.render_badge_after_caret_settles(shell);
        let read = self
            .app
            .start_session_screen_read(&*shell)
            .or_else(|| self.app.start_proof_look(&*shell));
        self.do_settled_work(read, shell);
        self.record_facts(Some(SuggestionEnd::Key(logged_key(key))), shell);
        disposition
    }

    /// Gives the shell the facts for the suggestion log that core collected during `event`, or
    /// `None` for an event that the shell need not know.
    fn record_facts(&mut self, event: Option<SuggestionEnd>, shell: &mut dyn Shell) {
        for fact in self.app.take_log_facts() {
            shell.record_fact(&fact, event);
        }
    }

    /// Handles a move of the focus that no key and no click caused, for example when the window
    /// in front closes or another app opens a window. When another window has the focus, the ghost
    /// text and the badge hide, as after a click.
    pub fn on_focus_moved(&mut self, shell: &mut dyn Shell) {
        self.refresh_focus(shell);
    }

    /// Handles a caret that moved somewhere unknown: another window has the focus, the user
    /// clicked, or the screen changed.
    pub fn on_context_lost(&mut self, shell: &mut dyn Shell) {
        self.followed_wait.end(ScreenWaitEnd::ContextLost, shell);
        self.lose_context(SuggestionEnd::ContextLost, shell);
    }

    /// Handles a caret that moved somewhere unknown after `end`, the event that moved it.
    fn lose_context(&mut self, end: SuggestionEnd, shell: &mut dyn Shell) {
        let had_offer = self.app.has_offer();
        self.tab_hold.end(shell);
        self.caret_wait.on_context_lost();
        let reaction = self.app.on_context_lost();
        self.apply(reaction, shell);
        shell.hide_badge();
        self.note_suggestion_end(had_offer, end);
        self.record_facts(Some(end), shell);
    }

    /// Notes `end` as the event that ended the suggestion of the newest request, when the
    /// suggestion ended during `end`: an offer before the event (`had_offer`), and none after it.
    /// An event that ran inside `end`, such as a focus change at a key, keeps its own note. An
    /// offer after the event drops the note, because a new suggestion runs or shows.
    fn note_suggestion_end(&mut self, had_offer: bool, end: SuggestionEnd) {
        if self.app.has_offer() {
            self.suggestion_end = None;
        } else if had_offer && self.suggestion_end.is_none() {
            self.suggestion_end = Some(end);
        }
    }

    /// Handles a scroll of the mouse wheel or the touchpad, which moves the caret on the screen but
    /// does not change the text. While the badge shows or waits for the caret, the ghost text and
    /// the badge hide, and show again with the same suggestion at the caret when the scroll stops.
    /// A scroll does not end the session and does not count as input, but it moves the text on the
    /// screen, so the next key of the session reads the screen again. In a chat or an email app,
    /// the stop of the scroll also reads it. While a read of the screen waits because the user
    /// clicks around, the wait starts again, and the read at the stop of the scroll ends it.
    pub fn on_scroll(&mut self, shell: &mut dyn Shell) {
        self.app.on_scroll();
        shell.start_timer(Timer::ScrollSettle, SCROLL_SETTLE_DELAY);
        if self.app.waits_to_read() {
            shell.start_timer(Timer::InputSettle, BROWSING_SETTLE_DELAY);
        }
        if !self.app.has_badge() {
            return;
        }
        shell.hide_ghost();
        shell.hide_badge();
        self.caret_wait.on_scroll(shell);
    }

    /// Handles a `timer` that ran out.
    pub fn on_timer(&mut self, timer: Timer, shell: &mut dyn Shell) {
        let had_offer = self.app.has_offer();
        match timer {
            Timer::CaretSettle => self.on_caret_settled(shell),
            Timer::InputSettle => self.on_input_settled(shell),
            Timer::TabHold => self.tab_hold.on_timer(),
            Timer::Idle => self.on_idle(shell),
            Timer::StopUnload => self.on_unload_delay_end(shell),
            Timer::FieldPause => self.app.end_field_pause(),
            Timer::ScrollSettle => self.on_scroll_settled(shell),
            Timer::UpdateCheck => self.on_update_check_time(shell),
            Timer::AfterKey => self.caret_wait.redraw_kept_view(shell),
            Timer::ScreenReadDeadline => self.on_screen_read_deadline(shell),
        }
        self.note_suggestion_end(had_offer, SuggestionEnd::Timer(timer));
        self.record_facts(Some(SuggestionEnd::Timer(timer)), shell);
    }

    /// Ends the read of the screen, the look at the cursor and the read of the window of another
    /// app that got no answer within [`SCREEN_READ_DEADLINE`] after the start of the newest read,
    /// as answers without text. It notes the read of the screen in the shell.
    fn on_screen_read_deadline(&mut self, shell: &mut dyn Shell) {
        if let Some(read) = self.app.waiting_app_window_read() {
            self.on_app_window_read(read, None, shell);
        }
        let Some(source) = self.app.waiting_screen_read() else {
            return;
        };
        shell.record_unanswered_screen_read(source);
        let work = self.app.end_unanswered_screen_reads(&*shell);
        self.do_settled_work(work, shell);
    }

    /// Starts the check for a new version of the day, and the wait for the next one.
    fn on_update_check_time(&mut self, shell: &mut dyn Shell) {
        shell.start_timer(Timer::UpdateCheck, UPDATE_CHECK_INTERVAL);
        let request = self.about.on_scheduled_check();
        self.on_about_request(request, shell);
        self.render_settings(shell);
    }

    /// Handles a change of the energy saver of the computer. While the energy saver is on and the
    /// Energy saving pane stops suggestions then, the session ends, the suggestion model unloads,
    /// and the tray and the badge show the stop. When it goes off, the model loads again, unless
    /// the user paused suggestions or the idle timeout ran out.
    pub fn on_energy_saver(&mut self, energy_saver: EnergySaver, shell: &mut dyn Shell) {
        self.app.use_energy_saver(energy_saver);
        self.on_stop_change(shell);
    }

    /// Handles a change of the app in front: whether it is a game. While a game is in front and the
    /// Energy saving pane stops suggestions then, the session ends, and the tray and the badge show
    /// the stop. The suggestion model unloads when the game is still in front after
    /// [`GAME_UNLOAD_DELAY`](crate::app::GAME_UNLOAD_DELAY). After a game that left before the
    /// delay, the model in memory gives the next suggestion. After a longer game, the next request
    /// for a suggestion that adds text loads the model again. The same state again changes nothing.
    pub fn on_game(&mut self, game: GameActivity, shell: &mut dyn Shell) {
        if self.app.game() == game {
            return;
        }
        self.app.use_game(game);
        self.on_stop_change(shell);
    }

    /// Handles a change of the app in front: whether it shows in full screen. While an app in full
    /// screen is in front and the Energy saving pane stops suggestions then, the session ends, and
    /// the tray and the badge show the stop. The suggestion model unloads when the app is still in
    /// full screen after [`FULL_SCREEN_UNLOAD_DELAY`](crate::app::FULL_SCREEN_UNLOAD_DELAY), as
    /// after a game. The same state again changes nothing.
    pub fn on_full_screen(&mut self, full_screen: FullScreenActivity, shell: &mut dyn Shell) {
        if self.app.full_screen() == full_screen {
            return;
        }
        self.app.use_full_screen(full_screen);
        self.on_stop_change(shell);
    }

    /// Handles `read`, a read of the memory of the graphics card that the platform gives at a
    /// regular time. It counts only while the suggestion model runs on a graphics card with memory
    /// of its own ([`Backend::uses_graphics_card_memory`]), and not while the model loads. When the
    /// card becomes full and the Energy saving pane stops suggestions then, the session ends, the
    /// suggestion model unloads, and the tray and the badge show the stop. After the card has room
    /// again, the next request for a suggestion that adds text loads the model again. Returns the
    /// new state when the card became full or got room again.
    pub fn on_gpu_memory(&mut self, read: GpuMemory, shell: &mut dyn Shell) -> Option<GpuMemoryState> {
        if !self.general.settings().backend.uses_graphics_card_memory() || self.suggestion_model.is_loading()
        {
            return None;
        }
        let model = if self.suggestion_model.loaded_model().is_some() {
            ModelPresence::InMemory
        } else {
            ModelPresence::NotInMemory
        };
        let change = self.app.on_gpu_memory(read, model);
        if change.is_some() {
            self.on_stop_change(shell);
        }
        change
    }

    /// Handles the end of the delay of a game or an app in full screen: when the stop still
    /// applies, the suggestion model unloads. A timer that runs out after the end of the stop does
    /// nothing.
    fn on_unload_delay_end(&mut self, shell: &mut dyn Shell) {
        if self.app.unload_wait().is_none() {
            return;
        }
        self.unload_delay = None;
        self.app.end_unload_wait();
        self.on_stop_change(shell);
    }

    /// Handles the end of the idle timeout: the session ends and the suggestion model unloads. The
    /// next request for a suggestion loads it again.
    fn on_idle(&mut self, shell: &mut dyn Shell) {
        self.tab_hold.end(shell);
        let reaction = self.app.on_idle();
        self.apply(reaction, shell);
        shell.hide_badge();
        self.on_stop_change(shell);
    }

    /// Handles `read`, the look at the caret that the shell gives after it answered
    /// [`CaretLook::Later`]. Shows the waiting ghost text and the badge at the caret of `read`.
    /// After a key, a caret that did not move yet gets only the badge, and the controller looks
    /// again later. The ghost text that keys of the suggestion kept stays there as it shows. A
    /// caret far from the frame of its field counts as no caret. Drops `read` when a key came
    /// after the look started, because the key can move the caret.
    pub fn on_caret_read(&mut self, read: &CaretRead, shell: &mut dyn Shell) {
        let Some(outcome) = self.caret_wait.on_caret_read(read) else {
            return;
        };
        match outcome {
            LookOutcome::GhostAndBadge => self.render_at_caret(read, shell),
            LookOutcome::BadgeOnly if self.caret_wait.has_kept_view() => {}
            LookOutcome::BadgeOnly => {
                let badge = self.badge_at(read, &self.room_after_caret(read), &*shell);
                shell.render_at_caret(None, badge);
            }
            LookOutcome::Nothing => {
                self.note_no_place_for_answer();
                shell.hide_ghost();
                shell.hide_badge();
            }
        }
        self.caret_wait.after_render(shell);
    }

    /// Returns the menu that a click on the badge at the caret shows, or `None` while no badge
    /// shows.
    #[must_use]
    pub fn badge_menu(&self) -> Option<BadgeMenu> {
        let settings = BadgeSettings {
            suggestion_places: self.suggestion_places.settings(),
            screen_text: self.screen_text.settings(),
            personalization: self.personalization.settings(),
        };
        self.app.badge_menu(&settings, &self.translations)
    }

    /// Runs a command that the user picked in the menu of the badge at the caret, then shows the
    /// panes as they are now.
    pub fn on_badge_command(&mut self, command: BadgeCommand, shell: &mut dyn Shell) {
        match command {
            BadgeCommand::TogglePause => self.on_tray_command(TrayCommand::TogglePause, shell),
            BadgeCommand::SwitchScreenText { app_id, is_on } => {
                self.on_screen_text_action(ScreenTextAction::SwitchApp { app_id, is_on });
                self.render_settings(shell);
            }
            BadgeCommand::SwitchAppSuggestions { app_id, is_on } => {
                self.switch_suggestions_here(SuggestionPlacesAction::SwitchApp { app_id, is_on }, shell);
            }
            BadgeCommand::SwitchSiteSuggestions { host, is_on } => {
                self.switch_suggestions_here(SuggestionPlacesAction::SwitchSite { host, is_on }, shell);
            }
            BadgeCommand::SwitchPrivateWindows(rule) => {
                self.switch_suggestions_here(SuggestionPlacesAction::SwitchPrivateWindows(rule), shell);
            }
            BadgeCommand::SelectHistoryScope { app_id, scope } => {
                self.on_personalization_action(PersonalizationAction::SelectAppScope { app_id, scope });
                self.render_settings(shell);
            }
        }
    }

    /// Turns suggestions on or off in the place where the user types, then hides the ghost text
    /// and shows the badge and the panes as they are now.
    fn switch_suggestions_here(&mut self, action: SuggestionPlacesAction, shell: &mut dyn Shell) {
        self.on_suggestion_places_action(action);
        self.tab_hold.end(shell);
        self.hide_ghost(shell);
        self.render_waiting_ghost(shell);
        self.render_settings(shell);
    }

    /// Runs a command that the user picked in the tray menu.
    pub fn on_tray_command(&mut self, command: TrayCommand, shell: &mut dyn Shell) {
        match self.app.on_tray_command(command) {
            TrayOutcome::Paused | TrayOutcome::Resumed => self.on_stop_change(shell),
            TrayOutcome::OpenSettings if self.needs_setup() => self.open_setup(shell),
            TrayOutcome::OpenSettings => self.open_settings(shell),
            TrayOutcome::Quit => self.quit(shell),
        }
    }

    fn quit(&mut self, shell: &mut dyn Shell) {
        self.save_history();
        shell.quit();
    }

    /// Opens the setup with only the permission step, because TypeAlike lacks a permission that it
    /// needs to show suggestions. Until the user finishes the setup, it opens the whole setup, which
    /// also asks for the permission.
    pub fn on_missing_permission(&mut self, shell: &mut dyn Shell) {
        if !self.needs_setup() {
            self.setup.get_or_insert_with(SetupFlow::permission_only);
        }
        self.open_setup(shell);
    }

    /// Shows the new state of the permissions in the settings window, after the user gave or took
    /// back a permission.
    pub fn on_permission_change(&mut self, shell: &mut dyn Shell) {
        self.render_settings(shell);
    }

    /// Handles something that the user did with a control of the settings window or of the setup
    /// window, then shows the panes and the setup as they are now. A menu then shows its selected
    /// entry again, also when the picked entry does nothing.
    pub fn on_settings_input(&mut self, input: &SettingsInput, shell: &mut dyn Shell) {
        let action = self.pane_action(input);
        if !matches!(action, Some(PaneAction::Personalization(_))) {
            self.personalization.cancel_delete();
        }
        if action != Some(PaneAction::ResetSettings) {
            self.general.cancel_reset();
        }
        match action {
            Some(PaneAction::Setup(action)) => self.on_setup_action(action, shell),
            Some(PaneAction::ResetSettings) => {
                if self.general.press_reset() == ResetPress::Confirmed {
                    self.reset_settings(shell);
                }
            }
            Some(PaneAction::General(action)) => self.on_general_action(action, shell),
            Some(PaneAction::Languages(action)) => {
                let outcome = self.languages.on_action(action);
                self.apply_languages_outcome(outcome);
            }
            Some(PaneAction::SuggestionPlaces(action @ SuggestionPlacesAction::ShowAppList)) => {
                self.on_suggestion_places_action(action);
                self.show_settings_at(Some(PageIcon::AppGrid), shell);
            }
            Some(PaneAction::SuggestionPlaces(action)) => self.on_suggestion_places_action(action),
            Some(PaneAction::ScreenText(ScreenTextAction::AskForOcrPermission)) => {
                shell.ask_for_permission(Permission::ScreenRecording);
            }
            Some(PaneAction::ScreenText(action)) => self.on_screen_text_action(action),
            Some(PaneAction::Personalization(action)) => self.on_personalization_action(action),
            Some(PaneAction::EnergySaving(action)) => self.on_energy_saving_action(action, shell),
            Some(PaneAction::Models(action)) => {
                if let Some(request) = self.models.on_action(action) {
                    self.hub.submit(request, &self.hub_sink);
                }
            }
            Some(PaneAction::Permissions(permission)) => shell.ask_for_permission(permission),
            Some(PaneAction::About(action)) => {
                let request = self.about.on_action(action);
                self.on_about_request(request, shell);
            }
            None => {}
        }
        self.render_settings(shell);
    }

    fn on_about_request(&mut self, request: Option<AboutRequest>, shell: &mut dyn Shell) {
        match request {
            Some(AboutRequest::ReadNewestRelease) => self.releases.read_newest(&self.release_sink),
            Some(AboutRequest::DownloadRelease(tag)) => self.releases.download(&tag, &self.download_sink),
            Some(AboutRequest::OpenWebPage(url)) => shell.open_web_page(&url),
            Some(AboutRequest::SaveSettings) => self.keep_pane_settings(),
            None => {}
        }
    }

    /// Installs the release that the About pane downloaded, then quits so that the new version
    /// starts. A model download that runs must end first, because the quit stops it.
    fn install_downloaded_release(&mut self, shell: &mut dyn Shell) {
        if self.models.has_running_download() {
            return;
        }
        let Some(release) = self.about.release_to_install().cloned() else {
            return;
        };
        let install = self.releases.install(&release);
        self.about.on_install(install);
        if install.is_ok() {
            self.quit(shell);
        }
    }

    /// The action of the pane that owns the control of `input`, if the input does something.
    fn pane_action(&self, input: &SettingsInput) -> Option<PaneAction> {
        let installed = self.models.installed_files();
        if let Some(action) = SetupFlow::action_for(input) {
            return Some(PaneAction::Setup(action));
        }
        if presses_reset(input) {
            return Some(PaneAction::ResetSettings);
        }
        self.general
            .action_for(input, &self.suggestion_model, &installed)
            .map(PaneAction::General)
            .or_else(|| self.languages.action_for(input).map(PaneAction::Languages))
            .or_else(|| {
                self.suggestion_places
                    .action_for(input)
                    .map(PaneAction::SuggestionPlaces)
            })
            .or_else(|| self.screen_text.action_for(input).map(PaneAction::ScreenText))
            .or_else(|| {
                self.personalization
                    .action_for(input)
                    .map(PaneAction::Personalization)
            })
            .or_else(|| self.energy_saving.action_for(input).map(PaneAction::EnergySaving))
            .or_else(|| {
                self.models
                    .action_for(input, self.general.settings().backend, &self.translations)
                    .map(PaneAction::Models)
            })
            .or_else(|| permissions::action_for(input).map(PaneAction::Permissions))
            .or_else(|| self.about.action_for(input).map(PaneAction::About))
    }

    /// Shows the panes in the settings window, and the setup in its window while it shows.
    fn render_settings(&self, shell: &mut dyn Shell) {
        shell.render_settings(&self.settings_view(shell));
        if let Some(view) = self.setup_view(shell) {
            shell.render_setup(&view);
        }
    }

    fn needs_setup(&self) -> bool {
        self.general.settings().setup == Setup::Needed
    }

    /// Shows the setup window at the step that it shows, or at its first step when it is closed.
    fn open_setup(&mut self, shell: &mut dyn Shell) {
        let request = self.models.on_open();
        self.hub.submit(request, &self.hub_sink);
        if self.setup.is_none() {
            self.setup = Some(SetupFlow::new(self.setup_opening));
            self.setup_opening = Opening::Plain;
        }
        if let Some(view) = self.setup_view(shell) {
            shell.show_setup(&view);
        }
    }

    fn on_setup_action(&mut self, action: SetupAction, shell: &mut dyn Shell) {
        let Some(mut flow) = self.setup.take() else {
            return;
        };
        let installed = self.models.installed_files();
        let permissions = shell.permissions();
        let outcome = flow.on_action(action, &self.setup_context(&installed, &permissions));
        match outcome {
            SetupOutcome::Shown => self.setup = Some(flow),
            SetupOutcome::Finished(autostart) => {
                shell.close_setup();
                self.on_general_action(autostart, shell);
                self.on_general_action(GeneralAction::FinishSetup, shell);
            }
            SetupOutcome::Done => shell.close_setup(),
        }
    }

    fn setup_view(&self, desktop: &dyn Desktop) -> Option<SetupView> {
        let flow = self.setup.as_ref()?;
        let installed = self.models.installed_files();
        let permissions = desktop.permissions();
        Some(flow.view(&self.setup_context(&installed, &permissions)))
    }

    fn setup_context<'context>(
        &'context self,
        installed: &'context [ModelFile],
        permissions: &'context [(Permission, PermissionState)],
    ) -> SetupContext<'context> {
        SetupContext {
            general: &self.general,
            languages: &self.languages,
            models: &self.models,
            suggestion_model: &self.suggestion_model,
            installed,
            personalization: self.personalization.settings(),
            screen_text: self.screen_text.settings(),
            permissions,
            tray: self.tray,
            translations: &self.translations,
        }
    }

    /// Gives each pane the settings of the first start, except the suggestion model, and opens the
    /// setup at its first step. The downloaded models and the earlier writing stay.
    fn reset_settings(&mut self, shell: &mut dyn Shell) {
        let first_start = self.settings_store.first_start_settings();
        let outcome = self
            .general
            .reset(first_start.clone(), &mut self.suggestion_model);
        self.use_language(shell);
        self.suggestion_places = SuggestionPlacesPane::new(first_start.suggestion_places);
        self.screen_text = ScreenTextPane::new(first_start.screen_text);
        self.personalization = PersonalizationPane::new(first_start.personalization);
        self.energy_saving = EnergySavingPane::new(first_start.energy_saving);
        let languages = self.languages.reset(first_start.spelling);
        self.apply_languages_outcome(languages);
        self.about
            .on_action(AboutAction::SwitchUpdates(first_start.updates));
        let settings = self.save_settings(self.general.settings().clone());
        self.app.use_settings(&settings);
        shell.use_clipboard_access(settings.clipboard_access);
        if let Some(request) = outcome.request {
            self.runner.submit(request, &self.suggestion_model_sink);
        }
        self.load_history_when_on();
        self.read_gpu_memory_for_recommendation();
        self.restart_idle_timer(shell);
        self.setup = None;
        self.on_stop_change(shell);
        self.open_setup(shell);
    }

    /// Handles the answer of a service.
    pub fn on_delivery(&mut self, delivery: Delivery, shell: &mut dyn Shell) {
        let event = SuggestionEnd::of_delivery(&delivery);
        match delivery {
            Delivery::Hub(event) => self.on_hub_event(event, shell),
            Delivery::Dictionary(event) => self.on_dictionary_event(event, shell),
            Delivery::SuggestionModel(event) => self.on_suggestion_model_event(event, shell),
            Delivery::Suggestion(event) => self.on_suggestion_event(event, shell),
            Delivery::Recommendation(event) => self.on_recommendation_event(&event, shell),
            Delivery::Screen(read) => self.on_screen_read(read, shell),
            Delivery::CursorLook { read, look } => self.on_cursor_before_text(read, look, shell),
            Delivery::OcrWarmUpEnded => self.app.on_ocr_warm_up_end(),
            Delivery::Release(release) => {
                if let Err(ReleaseReadFailed::RateLimited { resets_in }) = release {
                    shell.start_timer(Timer::UpdateCheck, wait_after_rate_limit(resets_in));
                }
                let request = self.about.on_newest_release(release);
                self.on_about_request(request, shell);
                self.render_settings(shell);
            }
            Delivery::ReleaseDownload(release) => {
                self.about.on_release_downloaded(release);
                self.install_downloaded_release(shell);
                self.render_settings(shell);
            }
            Delivery::History(entries) => self.on_history_loaded(entries),
            Delivery::GuessTurn => {
                if let Some(request) = self.app.on_guess_turn() {
                    self.request_suggestion(request, shell);
                }
            }
        }
        self.record_facts(event, shell);
    }

    fn refresh_focus(&mut self, shell: &mut dyn Shell) {
        if shell.refresh_focus() == FocusChange::Changed {
            self.followed_wait
                .end_interrupted(ScreenWaitEnd::FocusChange, shell);
            self.lose_context(SuggestionEnd::FocusChange, shell);
        }
    }

    fn on_caret_settled(&mut self, shell: &mut dyn Shell) {
        self.caret_wait.on_timer();
        if let Some(reaction) = self.app.on_caret_settled(&*shell) {
            self.apply(reaction, shell);
        }
        self.render_waiting_ghost(shell);
    }

    /// Shows the ghost text that waits for the caret, and the badge, at the caret: at once when the
    /// shell reads the caret at once, else when the shell gives its look at the caret.
    fn render_waiting_ghost(&mut self, shell: &mut dyn Shell) {
        self.caret_wait.wait_for_look();
        if let CaretLook::Now(read) = shell.read_caret() {
            self.on_caret_read(&read, shell);
        }
    }

    /// Shows `ghost` at once when the caret settled after the last key, else when it settles.
    fn show_at_settled_caret(&mut self, ghost: Ghost, shell: &mut dyn Shell) {
        if self.caret_wait.show_at_settled_caret(ghost, shell) == GhostTiming::Now {
            self.render_waiting_ghost(shell);
        }
    }

    fn on_input_settled(&mut self, shell: &mut dyn Shell) {
        self.refresh_focus(shell);
        self.followed_wait
            .end_interrupted(ScreenWaitEnd::OtherInput, shell);
        if mem::take(&mut self.has_unsaved_app) {
            self.keep_pane_settings();
            self.render_settings(shell);
        }
        self.save_history();
        let work = self.app.on_input_settled(&*shell);
        let wait_end = if work.is_some() {
            ScreenWaitEnd::Read
        } else {
            ScreenWaitEnd::NoRead
        };
        self.followed_wait.end(wait_end, shell);
        if self.app.should_wake_field_text(&*shell) {
            shell.wake_field_text();
        }
        self.do_settled_work(work, shell);
    }

    fn on_scroll_settled(&mut self, shell: &mut dyn Shell) {
        self.refresh_focus(shell);
        let was_waiting = self.app.waits_to_read();
        let work = self.app.on_scroll_settled(&*shell);
        if was_waiting && !self.app.waits_to_read() {
            shell.stop_timer(Timer::InputSettle);
            self.followed_wait.end(ScreenWaitEnd::Scroll, shell);
        }
        self.do_settled_work(work, shell);
    }

    fn do_settled_work(&mut self, work: Option<SettledWork>, shell: &mut dyn Shell) {
        match work {
            Some(SettledWork::Wait) => {
                shell.start_timer(Timer::InputSettle, BROWSING_SETTLE_DELAY);
                self.followed_wait.start(shell);
            }
            Some(SettledWork::ReadScreen { read, source }) => {
                shell.start_timer(Timer::ScreenReadDeadline, SCREEN_READ_DEADLINE);
                shell.read_screen(read, source);
            }
            Some(SettledWork::ReadAppWindow { read, window }) => match shell.read_app_window(read, &window) {
                AppWindowRead::Now(text) => self.on_app_window_read(read, text, shell),
                AppWindowRead::Later => shell.start_timer(Timer::ScreenReadDeadline, SCREEN_READ_DEADLINE),
            },
            Some(SettledWork::Prepare(request)) => self.request_suggestion(request, shell),
            Some(SettledWork::Suggest(reaction)) => {
                self.apply(reaction, shell);
            }
            None => {}
        }
    }

    /// Adds the app where a suggestion shows to the lists of the apps of the Apps and websites,
    /// Copied and screen text and Earlier writing panes, and its website to the Apps and websites
    /// pane, when they do not have them. A window without a text field, such as a game, shows no suggestion, so the lists get
    /// no such app. The settings are saved when the input settles, because a key must not wait for
    /// the disk.
    fn add_suggested_place(&mut self) {
        if let Some(app) = self.app.typed_app() {
            self.has_unsaved_app |= self.suggestion_places.add_app(&SuggestionApp::of(app));
            self.has_unsaved_app |= self.screen_text.add_app(app);
            self.has_unsaved_app |= self.personalization.add_app(&HistoryApp::of(app));
        }
        if let Some(host) = self.app.typed_host() {
            self.has_unsaved_app |= self.suggestion_places.add_site(host);
        }
    }

    /// Adds the app where the user types to the Apps and websites pane with its switch off, when
    /// its suggestions are off by default, such as in a spreadsheet, and the pane does not have it.
    /// Thus the user can turn it on in the pane or in the badge menu.
    fn add_off_by_default_app(&mut self) {
        let off_app = self
            .app
            .typed_app()
            .map(SuggestionApp::of)
            .filter(|app| !app.is_on);
        if let Some(app) = off_app {
            self.has_unsaved_app |= self.suggestion_places.add_app(&app);
        }
    }

    /// Keeps the settings of the Writing languages, Apps and websites, Copied and screen text,
    /// Earlier writing and Energy saving panes for the next run, and uses them.
    fn keep_pane_settings(&mut self) {
        let settings = self.save_settings(self.general.settings().clone());
        self.app.use_settings(&settings);
    }

    /// Saves `general`, the settings of the General pane, with the settings of the Writing
    /// languages, Apps and websites, Copied and screen text, Earlier writing, Energy saving and
    /// About panes, and returns them all.
    fn save_settings(&mut self, general: Settings) -> Settings {
        let settings = Settings {
            suggestion_places: self.suggestion_places.settings().clone(),
            spelling: self.languages.settings().clone(),
            screen_text: self.screen_text.settings().clone(),
            personalization: self.personalization.settings().clone(),
            energy_saving: *self.energy_saving.settings(),
            updates: self.about.updates(),
            ..general
        };
        self.settings_store.save(&settings);
        settings
    }

    fn on_suggestion_places_action(&mut self, action: SuggestionPlacesAction) {
        if self.suggestion_places.on_action(action) {
            self.keep_pane_settings();
        }
    }

    fn on_screen_text_action(&mut self, action: ScreenTextAction) {
        if self.screen_text.on_action(action) {
            self.keep_pane_settings();
        }
    }

    fn on_personalization_action(&mut self, action: PersonalizationAction) {
        match self.personalization.on_action(action) {
            PersonalizationChange::None => {}
            PersonalizationChange::Settings => {
                self.keep_pane_settings();
                self.load_history_when_on();
            }
            PersonalizationChange::AppOff(app_id) => {
                self.keep_pane_settings();
                self.load_history();
                self.forget_history_of(app_id);
                self.save_history();
            }
            PersonalizationChange::ReplyWordsOff => {
                self.keep_pane_settings();
                self.load_history();
                self.save_history();
            }
            PersonalizationChange::DeleteAll => {
                self.app.use_history(Vec::new());
                self.history.delete();
                if matches!(self.history_load, HistoryLoad::Waiting { .. }) {
                    self.history_load = HistoryLoad::WaitingAfterDelete;
                }
            }
        }
    }

    /// Uses the change of the Energy saving pane: the idle timeout starts again with its new time,
    /// and the suggestion model loads or unloads for the new stop reason.
    fn on_energy_saving_action(&mut self, action: EnergySavingAction, shell: &mut dyn Shell) {
        if !self.energy_saving.on_action(action) {
            return;
        }
        self.keep_pane_settings();
        self.restart_idle_timer(shell);
        self.on_stop_change(shell);
    }

    /// Starts the idle timeout again with the time of the Energy saving pane, or stops it when the
    /// pane has no timeout.
    fn restart_idle_timer(&mut self, shell: &mut dyn Shell) {
        if let Some(timeout) = self.energy_saving.settings().idle_timeout.duration() {
            shell.start_timer(Timer::Idle, timeout);
        } else {
            shell.stop_timer(Timer::Idle);
            self.app.end_idle();
        }
    }

    /// Gives the app the entries of the history store the first time that the history is on.
    fn load_history_when_on(&mut self) {
        if self.personalization.settings().history == HistoryAccess::On {
            self.load_history();
        }
    }

    /// Starts the load of the entries of the history store, when the controller did not start it
    /// yet. The keys before the answer get suggestions without them.
    fn load_history(&mut self) {
        if self.history_load == HistoryLoad::NotStarted {
            self.history_load = HistoryLoad::Waiting {
                forgotten_apps: Vec::new(),
            };
            self.history.load(&self.history_sink);
        }
    }

    /// Gives the app the `entries` of the answer of the history load, with the texts that the app
    /// kept since the start of the load, and saves them when they changed. After a delete of all
    /// earlier writing, the app gets none of the `entries`.
    fn on_history_loaded(&mut self, entries: Vec<HistoryEntry>) {
        match mem::replace(&mut self.history_load, HistoryLoad::Done) {
            HistoryLoad::Waiting { forgotten_apps } => {
                self.app.use_loaded_history(entries);
                for app_id in &forgotten_apps {
                    self.app.forget_history_of(app_id);
                }
            }
            HistoryLoad::WaitingAfterDelete => self.app.use_loaded_history(Vec::new()),
            state @ (HistoryLoad::NotStarted | HistoryLoad::Done) => {
                self.history_load = state;
                return;
            }
        }
        self.save_history();
    }

    /// Forgets the earlier writing of the app with `app_id`, also in the answer of a load that
    /// runs.
    fn forget_history_of(&mut self, app_id: String) {
        self.app.forget_history_of(&app_id);
        if let HistoryLoad::Waiting { forgotten_apps } = &mut self.history_load {
            forgotten_apps.push(app_id);
        }
    }

    /// Keeps the earlier writing of the user when it changed, after the answer of its load.
    fn save_history(&mut self) {
        if self.history_load != HistoryLoad::Done {
            return;
        }
        if let Some(entries) = self.app.history_to_save() {
            self.history.save(entries);
        }
    }

    fn apply(&mut self, reaction: Reaction, shell: &mut dyn Shell) -> Disposition {
        match reaction {
            Reaction::Show(text) => {
                self.show_at_settled_caret(Ghost::Text(text), shell);
                Disposition::Pass
            }
            Reaction::ShowFix(fix) => {
                self.show_at_settled_caret(Ghost::Fix(fix), shell);
                Disposition::Pass
            }
            Reaction::Hide => {
                self.hide_ghost(shell);
                Disposition::Pass
            }
            Reaction::Accept { text, then } => {
                self.undrawn_answer = None;
                self.caret_wait.stop(shell);
                self.caret_wait.on_tab_part(&text);
                self.type_tab_text(0, text, shell);
                self.apply_after_accept(then, shell);
                Disposition::Swallow
            }
            Reaction::Replace { deleted, text, then } => {
                self.hide_ghost(shell);
                self.caret_wait.on_replace(deleted, &text);
                self.type_tab_text(deleted, text, shell);
                self.apply_after_accept(then, shell);
                Disposition::Swallow
            }
            Reaction::Swallow => {
                self.hide_ghost(shell);
                Disposition::Swallow
            }
            Reaction::PauseField => {
                self.hide_ghost(shell);
                shell.start_timer(Timer::FieldPause, FIELD_PAUSE_DELAY);
                Disposition::Pass
            }
            Reaction::Request(request) => {
                self.hide_ghost(shell);
                self.request_suggestion(request, shell);
                Disposition::Pass
            }
            Reaction::RequestAfterKey => {
                self.hide_ghost(shell);
                (self.deliver)(Delivery::GuessTurn);
                Disposition::Pass
            }
        }
    }

    /// Types `text`, the text that Tab accepted, in place of the `deleted` characters before the
    /// caret.
    fn type_tab_text(&self, deleted: usize, text: String, shell: &mut dyn Shell) {
        shell.record_tab(deleted, &self.app.logged_text().of(&text));
        shell.replace_before_caret(deleted, text);
    }

    fn apply_after_accept(&mut self, then: AfterAccept, shell: &mut dyn Shell) {
        match then {
            AfterAccept::Rest(rest) => {
                if self.caret_wait.show_rest_after_settle(rest, shell) == RestSight::Hidden {
                    self.tab_hold.start(shell);
                }
            }
            AfterAccept::Next(reaction) => {
                self.apply(*reaction, shell);
                if self.app.has_offer() {
                    self.tab_hold.start(shell);
                }
            }
        }
    }

    fn on_suggestion_event(&mut self, event: InferenceEvent, shell: &mut dyn Shell) {
        let is_completed = matches!(event, InferenceEvent::Completed(_));
        let gives_text =
            matches!(&event, InferenceEvent::Completed(Ok(completion)) if completion.gives_text());
        let reaction = match event {
            InferenceEvent::Partial(text) => self.app.on_partial_completion(&text),
            InferenceEvent::Completed(result) => Some(self.app.on_completion(result)),
            InferenceEvent::Loaded { .. } | InferenceEvent::GpuMemory { .. } => None,
        };
        if is_completed
            && matches!(reaction, Some(Reaction::Hide))
            && let Some(rule) = self.app.take_hiding_rule()
        {
            shell.record_hidden_suggestion(rule);
        }
        if gives_text {
            self.note_answer(reaction.as_ref(), shell);
        }
        if is_completed {
            self.has_drawn_running_part = false;
        }
        match reaction {
            // A completion does not move the caret, so it must not change the wait for the caret.
            Some(Reaction::Show(text)) if self.caret_wait.is_timer_pending() => {
                self.caret_wait.replace_ghost(Ghost::Text(text));
            }
            Some(Reaction::ShowFix(fix)) if self.caret_wait.is_timer_pending() => {
                self.caret_wait.replace_ghost(Ghost::Fix(fix));
            }
            Some(Reaction::Hide) if self.caret_wait.is_timer_pending() => {
                self.caret_wait.forget_ghost();
                shell.hide_ghost();
            }
            Some(Reaction::Request(request)) if self.caret_wait.is_timer_pending() => {
                self.caret_wait.forget_ghost();
                shell.hide_ghost();
                self.request_suggestion(request, shell);
            }
            Some(reaction) => {
                self.apply(reaction, shell);
            }
            None => {}
        }
        if !self.app.has_offer() {
            self.tab_hold.end(shell);
        }
    }

    /// Notes in the shell why the answer of a completion with text shows no ghost text, when core
    /// knows it at the answer. When `reaction` shows the answer and no ghost text shows yet, the
    /// controller waits for its draw, so that a hide before the draw also gets its reason. An
    /// answer whose part drew gets no reason, because the user saw that part.
    fn note_answer(&mut self, reaction: Option<&Reaction>, shell: &mut dyn Shell) {
        let reason = self.app.take_no_ghost_reason();
        if self.has_drawn_running_part {
            self.undrawn_answer = None;
            return;
        }
        let is_undrawn = reason.is_none()
            && matches!(reaction, Some(Reaction::Show(_) | Reaction::ShowFix(_)))
            && !shell.is_ghost_shown();
        self.undrawn_answer = is_undrawn.then_some(NoGhostReason::HiddenBeforeDraw);
        if let Some(reason) = reason {
            let ended_by = (reason == NoGhostReason::SuggestionEnded)
                .then(|| self.suggestion_end.take())
                .flatten();
            shell.record_no_ghost(reason, ended_by);
        }
    }

    /// Notes that a look at the caret gave the waiting ghost text of the newest answer no place.
    fn note_no_place_for_answer(&mut self) {
        if let Some(reason) = &mut self.undrawn_answer {
            *reason = NoGhostReason::NoPlaceAtCaret;
        }
    }

    /// Gives `event` to the Models pane, and sends the downloads of missing drafters that it asks
    /// for. When the first model download finishes and no suggestion model is selected, the model
    /// becomes the suggestion model, and the idle timeout starts again for it.
    fn on_hub_event(&mut self, event: HubEvent, shell: &mut dyn Shell) {
        let finished = match &event {
            HubEvent::DownloadFinished { file, result: Ok(_) } => Some(file.clone()),
            _ => None,
        };
        let is_first_model =
            self.models.installed_files().is_empty() && self.general.settings().suggestion_model.is_none();
        for request in self.models.on_event(event) {
            self.hub.submit(request, &self.hub_sink);
        }
        let first_model =
            finished.filter(|file| is_first_model && self.models.installed_files().contains(file));
        if let Some(file) = first_model {
            self.on_general_action(GeneralAction::SelectSuggestionModel(file), shell);
            self.restart_idle_timer(shell);
            if let Some(flow) = &mut self.setup {
                flow.on_first_model_downloaded();
            }
        }
        self.install_downloaded_release(shell);
        self.render_settings(shell);
    }

    fn on_suggestion_model_event(&mut self, event: InferenceEvent, shell: &mut dyn Shell) {
        let is_load = matches!(event, InferenceEvent::Loaded { result: Ok(()), .. });
        self.suggestion_model.on_event(event);
        if is_load && self.suggestion_model.loaded_model().is_some() {
            self.app.on_model_load();
        }
        if let Some(settings) = self.general.keep_suggestion_model(&self.suggestion_model) {
            self.save_settings(settings);
        }
        self.render_settings(shell);
    }

    fn on_recommendation_event(&mut self, event: &InferenceEvent, shell: &mut dyn Shell) {
        if let InferenceEvent::GpuMemory { backend, result } = event {
            self.models.on_gpu_memory(*backend, *result);
            self.render_settings(shell);
        }
    }

    fn on_general_action(&mut self, action: GeneralAction, shell: &mut dyn Shell) {
        let backend = self.general.settings().backend;
        let outcome = self.general.on_action(action, &mut self.suggestion_model);
        if let Some(settings) = outcome.settings {
            let settings = self.save_settings(settings);
            self.app.use_settings(&settings);
            shell.use_clipboard_access(settings.clipboard_access);
        }
        if let Some(request) = outcome.request {
            self.runner.submit(request, &self.suggestion_model_sink);
        }
        if self.general.settings().backend != backend {
            if self.app.end_gpu_memory_watch() {
                self.on_stop_change(shell);
            }
            self.read_gpu_memory_for_recommendation();
        }
        self.use_language(shell);
    }

    /// Takes the texts of the language of the General pane, and shows the tray in it, when the
    /// language changed. The practice of an open setup starts again, because its text changes.
    fn use_language(&mut self, shell: &mut dyn Shell) {
        let language = self.general.language();
        if language == self.translations.language() {
            return;
        }
        self.translations = Translations::new(language);
        if let Some(setup) = &mut self.setup {
            setup.restart_practice();
        }
        shell.render_tray(&self.app.tray_view(&self.translations));
    }

    /// Reads the free memory of the GPU of the backend while no suggestion model is selected, so
    /// that the model that TypeAlike recommends fits in it.
    fn read_gpu_memory_for_recommendation(&mut self) {
        let settings = self.general.settings();
        if settings.suggestion_model.is_some() || settings.backend == Backend::Cpu {
            return;
        }
        let backend = settings.backend;
        self.models.start_gpu_memory_read(backend);
        self.runner.submit(
            InferenceRequest::ReadGpuMemory { backend },
            &self.recommendation_sink,
        );
    }

    /// Submits `request` for a suggestion. After the idle timeout, a game, an app in full screen
    /// or a full graphics card, it first loads the suggestion model again, so that the runner
    /// completes the request after the load. The app gives no preparation of the prompt while a
    /// game, an app in full screen or a full graphics card keeps the model unloaded, so only a
    /// request that adds text ends their stop.
    fn request_suggestion(&mut self, request: InferenceRequest, shell: &mut dyn Shell) {
        if self.app.end_stops_before_request() {
            self.submit_model_request();
            self.render_settings(shell);
        }
        self.runner.submit(request, &self.suggestion_sink);
    }

    /// Unloads the suggestion model while a stop reason applies, and loads it again when no stop
    /// reason applies and no model is in memory. While a game or an app in full screen waits for
    /// its delay, the model stays as it is: a loaded model stays loaded, and an unloaded model
    /// stays unloaded with the reason of that stop.
    fn submit_model_request(&mut self) {
        let is_unloaded = self.suggestion_model.is_model_unloaded();
        let waiting = self
            .app
            .unload_wait()
            .filter(|_| is_unloaded)
            .map(|wait| wait.reason);
        let request = match self.app.stop_reason().or(waiting) {
            Some(reason) => self
                .general
                .unload_suggestion_model(&mut self.suggestion_model, reason),
            None if is_unloaded => self.general.load_suggestion_model(&mut self.suggestion_model),
            None => None,
        };
        if let Some(request) = request {
            self.runner.submit(request, &self.suggestion_model_sink);
        }
    }

    /// Runs [`Timer::StopUnload`] while a game or an app in full screen waits before the
    /// suggestion model unloads. A stop with a shorter delay starts the timer again with that
    /// delay, but a wait never gets longer.
    fn follow_unload_wait(&mut self, shell: &mut dyn Shell) {
        let delay = self.app.unload_wait().map(|wait| wait.delay);
        match (self.unload_delay, delay) {
            (Some(_), None) => shell.stop_timer(Timer::StopUnload),
            (Some(running), Some(delay)) if delay >= running => return,
            (_, Some(delay)) => shell.start_timer(Timer::StopUnload, delay),
            (None, None) => return,
        }
        self.unload_delay = delay;
    }

    /// Uses the stop reason of the app after it changed: the ghost text hides while a stop
    /// applies, the suggestion model loads or unloads, the OCR unloads with it, and the tray, the
    /// badge and the panes show the new state. A game or an app in full screen first waits for its
    /// delay before the unload.
    fn on_stop_change(&mut self, shell: &mut dyn Shell) {
        if self.app.stop_reason().is_some() || self.app.unload_wait().is_some() {
            self.tab_hold.end(shell);
            self.hide_ghost(shell);
        }
        self.submit_model_request();
        if self.app.stop_reason().is_some() {
            shell.unload_ocr();
        }
        self.follow_unload_wait(shell);
        shell.render_tray(&self.app.tray_view(&self.translations));
        self.render_waiting_ghost(shell);
        self.render_settings(shell);
    }

    /// Opens the settings window at the page that it shows, and asks the hub for the downloaded
    /// models.
    fn open_settings(&mut self, shell: &mut dyn Shell) {
        self.personalization.cancel_delete();
        let request = self.models.on_open();
        self.hub.submit(request, &self.hub_sink);
        self.show_settings_at(None, shell);
    }

    /// Shows the settings window at the page with the icon `page`, else at the page that it shows.
    fn show_settings_at(&self, page: Option<PageIcon>, shell: &mut dyn Shell) {
        let view = self.settings_view(shell);
        let page = page.and_then(|icon| view.pages.iter().position(|shown| shown.icon == icon));
        shell.show_settings(&view, page);
    }

    fn settings_view(&self, desktop: &dyn Desktop) -> SettingsView {
        let translations = &self.translations;
        let installed = self.models.installed_files();
        let backend = self.general.settings().backend;
        let first_run: Vec<Row> = self
            .models
            .recommendation_warning(backend, translations)
            .into_iter()
            .chain(self.models.recommended_row(backend, translations))
            .collect();
        let general = &self.general;
        let mut pages = vec![
            general.page(first_run, translations),
            general.suggestions_page(translations),
            self.suggestion_places.page(
                self.screen_text.settings(),
                self.personalization.settings(),
                translations,
            ),
        ];
        pages.extend(self.languages.page(translations));
        pages.extend([
            general.about_you_page(translations),
            self.personalization.page(translations),
            self.screen_text
                .page(
                    desktop.ocr_availability(),
                    self.personalization.settings().history,
                    translations,
                )
                .with_first_section(general.copied_text_section(translations)),
            self.energy_saving
                .page(self.app.energy_saver(), backend, translations)
                .with_last_section(general.preparation_section(translations)),
            self.models.page(
                general.model_section(&self.suggestion_model, &installed, translations),
                backend,
                translations,
            ),
        ]);
        pages.extend(permissions::page(&desktop.permissions(), translations));
        pages.push(self.about.page(translations));
        SettingsView {
            pages,
            language: translations.language(),
        }
    }

    fn render_badge_after_caret_settles(&mut self, shell: &mut dyn Shell) {
        if self.app.has_badge() {
            self.caret_wait.restart_timer(shell);
        } else {
            shell.hide_badge();
        }
    }

    /// Shows the waiting ghost text and the badge at the caret of `read`, with the ghost text fit
    /// into the room after the caret before the badge. When the ghost text shows, its app and its
    /// website go into the lists of the panes. Else an app whose suggestions are off by default
    /// goes into the list of the Apps and websites pane.
    fn render_at_caret(&mut self, read: &CaretRead, shell: &mut dyn Shell) {
        let room = self.room_after_caret(read);
        let badge = self.badge_at(read, &room, &*shell);
        let badge_frame = badge.as_ref().and_then(|badge| badge.frame);
        let ghost = self.ghost_view_at(read, &room, badge_frame, &*shell);
        self.caret_wait.note_view(ghost.as_ref(), read.caret);
        if ghost.is_some() {
            self.undrawn_answer = None;
        } else {
            self.note_no_place_for_answer();
        }
        shell.render_at_caret(ghost.as_ref(), badge);
        let is_suggestion_shown = ghost.is_some() && shell.is_ghost_shown();
        self.has_drawn_running_part |= is_suggestion_shown && self.app.shows_running_part();
        if is_suggestion_shown {
            self.app.note_visible_suggestion();
            self.add_suggested_place();
        } else {
            self.add_off_by_default_app();
        }
        if is_suggestion_shown && read.caret.is_none() {
            let work = self.app.start_cursor_look(&*shell);
            self.do_settled_work(work, shell);
        }
    }

    /// Handles the answer of a read of the screen. Its look at the block cursor goes to the
    /// session, and the text of a read that is not only a look goes to the prompt. The suggestion
    /// ends when the field turns out to hide the typed characters. When the look
    /// moves the anchor of the mirror, the shown ghost text shows again at the new anchor. A ghost
    /// text that waits for the caret shows there when the caret settles. The answer of a read of
    /// the window of another app goes to [`App::on_app_window_read`].
    fn on_screen_read(&mut self, read: ScreenRead, shell: &mut dyn Shell) {
        if self.app.is_app_window_read(read.id) {
            self.on_app_window_read(read.id, read.text, shell);
            return;
        }
        let is_only_a_look = self.app.is_cursor_look(read.id);
        let look = self.app.on_cursor_look(&read);
        if let Some(outcome) = self.app.take_input_line_outcome() {
            shell.record_input_line(outcome);
        }
        self.do_settled_work(look.suggestion, shell);
        if !is_only_a_look {
            if self.app.start_ocr_warm_up(&read, &*shell) {
                shell.warm_up_ocr();
            }
            let work = self.app.on_screen_read(read, &*shell);
            self.do_settled_work(work, shell);
        }
        self.render_at_moved_anchor(look.is_anchor_moved, shell);
    }

    /// Gives `look`, the look at the cursor of the read `read`, to the session before the text of
    /// the read comes. The read still runs.
    fn on_cursor_before_text(&mut self, read: ScreenReadId, look: CursorLook, shell: &mut dyn Shell) {
        let outcome = self.app.on_cursor_look(&ScreenRead {
            id: read,
            text: None,
            cursor: Some(look),
        });
        self.do_settled_work(outcome.suggestion, shell);
        self.render_at_moved_anchor(outcome.is_anchor_moved, shell);
    }

    /// Shows the shown ghost text again at the anchor of the mirror when `is_anchor_moved`. A ghost
    /// text that waits for the caret shows there when the caret settles. The first anchor in a
    /// terminal that the app draws in its window also shows the ghost text that had no place, and
    /// starts the read of its text.
    fn render_at_moved_anchor(&mut self, is_anchor_moved: bool, shell: &mut dyn Shell) {
        if !is_anchor_moved {
            return;
        }
        let read = self.app.read_drawn_terminal(&*shell);
        self.do_settled_work(read, shell);
        let has_place = shell.is_ghost_shown() || self.app.is_in_drawn_terminal();
        if has_place && !self.caret_wait.is_timer_pending() {
            self.render_waiting_ghost(shell);
        }
    }

    /// Gives `text`, the answer `read` to the read of the window of another app, to
    /// [`App::on_app_window_read`], and does the work after it.
    fn on_app_window_read(&mut self, read: ScreenReadId, text: Option<ScreenText>, shell: &mut dyn Shell) {
        let answer = ScreenRead {
            id: read,
            text,
            cursor: None,
        };
        let work = self.app.on_app_window_read(answer, &*shell);
        self.do_settled_work(work, shell);
    }

    /// The badge at the caret of `read`, or `None` while no badge shows. A shell that gives the
    /// side of its badge gets the badge at the end of the line of the caret, inside the field of
    /// `room`, where it covers no text. Thus that badge hides while text can follow the caret on
    /// its line, as `room` tells it, when the line has no room for it, and without a field frame.
    /// A shell without a badge side puts the badge at the caret by itself.
    fn badge_at(&self, read: &CaretRead, room: &RoomAfterCaret, shell: &dyn Shell) -> Option<BadgeView> {
        let view = self.app.badge_view(&self.translations)?;
        let side = read.caret.and_then(|caret| shell.badge_side(caret));
        let (Some(caret), Some(side)) = (read.caret, side) else {
            return Some(view);
        };
        if read.after == AfterCaret::Selection || room.placement != GhostPlacement::AfterCaret {
            return None;
        }
        let field = room.field.filter(ScreenRect::has_area)?;
        let frame = line_end_badge(caret, field, side)?;
        Some(BadgeView {
            frame: Some(frame),
            ..view
        })
    }

    /// The view of the waiting ghost text at the caret of `read`, in `room`. The ghost text goes
    /// after the caret, and below it only while text follows the caret on its line. On the line
    /// of the caret, it ends before `badge`, the frame of the badge at the end of that line. It
    /// wraps onto the lines below only while they have no text. It never shows while the app
    /// selects text after the caret, because it would cover the suggestion of the app. `None`
    /// when no ghost text waits.
    fn ghost_view_at(
        &self,
        read: &CaretRead,
        room: &RoomAfterCaret,
        badge: Option<ScreenRect>,
        shell: &dyn Shell,
    ) -> Option<GhostView> {
        if read.after == AfterCaret::Selection {
            return None;
        }
        let view = GhostView {
            logged_text: self.app.logged_text(),
            ..self
                .caret_wait
                .ghost_view(self.app.text_before_caret(), room.placement)?
        };
        if read.caret.is_none() {
            let mirror_anchor = self.app.mirror_anchor(read.field);
            return Some(GhostView {
                mirror_anchor,
                ..view
            });
        }
        let Some(field_room) = room.field_room(read.caret, badge) else {
            return Some(view);
        };
        Some(view.fit_to(&field_room, |ghost| shell.ghost_width(ghost)))
    }

    /// The room after the caret of `read`: as its pixels after the caret show it when the look
    /// has them, else as the look and the text of the session tell it.
    fn room_after_caret(&self, read: &CaretRead) -> RoomAfterCaret {
        RoomAfterCaret::seen_in_pixels(read).unwrap_or_else(|| self.room_as_read(read))
    }

    /// The room after the caret of `read` as the look and the text of the session tell it.
    fn room_as_read(&self, read: &CaretRead) -> RoomAfterCaret {
        let placement = if self.app.is_caret_at_line_end(read.after) {
            GhostPlacement::AfterCaret
        } else {
            GhostPlacement::BelowCaret
        };
        let lines_below = match read.after {
            AfterCaret::TextBelow => LinesBelow::WithText,
            _ => self.app.lines_below_caret(),
        };
        RoomAfterCaret {
            placement,
            lines_below,
            field: read.field,
        }
    }

    fn hide_ghost(&mut self, shell: &mut dyn Shell) {
        if let Some(reason) = self.undrawn_answer.take() {
            shell.record_no_ghost(reason, None);
        }
        self.caret_wait.stop(shell);
        shell.hide_ghost();
    }
}

/// Where a ghost text at the caret goes, and the room that it has there.
struct RoomAfterCaret {
    placement: GhostPlacement,
    /// What the lines below the line of the caret show.
    lines_below: LinesBelow,
    /// The field that the ghost text after the caret fits into.
    field: Option<ScreenRect>,
}

impl RoomAfterCaret {
    /// The room after the caret of `read` as the pixels of the look show it: the ghost text goes
    /// after the caret where the pixels show no text after the caret on its line, and it wraps
    /// only onto the lines below that the pixels show without text. `None` without pixels that
    /// show the line of the caret.
    fn seen_in_pixels(read: &CaretRead) -> Option<Self> {
        let (pixels, caret, field) = (read.pixels.as_ref()?, read.caret?, read.field?);
        let seen = pixels.after_caret(caret, field)?;
        Some(Self {
            placement: match seen.after {
                AfterCaret::Text | AfterCaret::Selection => GhostPlacement::BelowCaret,
                AfterCaret::Nothing | AfterCaret::TextBelow | AfterCaret::Unknown => {
                    GhostPlacement::AfterCaret
                }
            },
            lines_below: match seen.after {
                AfterCaret::Nothing => LinesBelow::Empty,
                _ => LinesBelow::WithText,
            },
            field: Some(ScreenRect {
                bottom: seen.field.bottom.min(pixels.frame().bottom),
                ..seen.field
            }),
        })
    }

    /// The room for a ghost text after `caret` in the field of this room, above the text of its
    /// lines below, with the line of the caret ending before `badge`. `None` without a caret or a
    /// field frame with area, and the ghost text then stays whole.
    fn field_room(&self, caret: Option<ScreenRect>, badge: Option<ScreenRect>) -> Option<FieldRoom> {
        let (caret, field) = (caret?, self.field.filter(ScreenRect::has_area)?);
        let room = FieldRoom::after(caret, field, self.lines_below);
        Some(badge.map_or(room, |badge| room.before(badge)))
    }
}

/// The desktop of a shell while the rest of a suggestion that Tab or a typed key took a part of
/// waits for the caret. The rest counts as shown, because the user saw it before the key.
struct DesktopWithPendingRest<'shell>(&'shell dyn Shell);

impl Desktop for DesktopWithPendingRest<'_> {
    fn field(&self) -> Field {
        self.0.field()
    }

    fn surroundings(&self) -> Surroundings {
        self.0.surroundings()
    }

    fn copied_text(&self) -> Option<CopiedText> {
        self.0.copied_text()
    }

    fn ocr_availability(&self) -> OcrAvailability {
        self.0.ocr_availability()
    }

    fn ocr_start(&self) -> OcrStart {
        self.0.ocr_start()
    }

    fn permissions(&self) -> Vec<(Permission, PermissionState)> {
        self.0.permissions()
    }

    fn now(&self) -> Option<Timestamp> {
        self.0.now()
    }

    fn is_ghost_shown(&self) -> bool {
        true
    }
}

/// The wait for the next check for a new version after a rate limit that resets after
/// `resets_in`: until the reset, but at least [`MIN_RATE_LIMIT_WAIT`] and at most
/// [`UPDATE_CHECK_INTERVAL`].
fn wait_after_rate_limit(resets_in: Duration) -> Duration {
    resets_in.clamp(MIN_RATE_LIMIT_WAIT, UPDATE_CHECK_INTERVAL)
}

#[cfg(test)]
mod tests;
