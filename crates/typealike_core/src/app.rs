//! The suggestion session, the pause state of TypeAlike and its stops that save energy, with the
//! tray menu and the badge at the caret that show and change them.

mod badge;
mod field_place;
mod gpu_memory;
mod settled_reads;
mod tray;

pub use badge::{BadgeCommand, BadgeEntry, BadgeItem, BadgeMenu, BadgeSettings, BadgeView};
pub use gpu_memory::{GpuMemoryState, LOW_GPU_MEMORY, LOW_GPU_MEMORY_READS, ModelPresence};
pub use tray::{TrayCommand, TrayGlyph, TrayItem, TrayOutcome, TrayView};

use std::collections::HashSet;
use std::time::Duration;

use badge::place_entries;
use field_place::{FieldPlace, ReadField};
use gpu_memory::GpuMemoryWatch;
use settled_reads::SettledReads;

use crate::desktop::{
    AfterCaret, AppWindow, Desktop, EnergySaver, Field, FullScreenActivity, GameActivity, GpuMemory,
    LinesBelow, OcrAvailability, OcrRead, OcrStart, ReadArea, ScreenRead, ScreenReadId, ScreenRect,
    ScreenSource, Surroundings, TreeRead,
};
use crate::diagnostics::KeptItems;
use crate::engine::{
    Engine, HidingRule, InputLineOutcome, MirrorAnchor, NoGhostReason, OcrLines, Reaction, ScreenAnswer,
};
use crate::history::HistoryEntry;
use crate::inference::{Completion, InferenceError, InferenceRequest};
use crate::key::{Key, Press};
use crate::localization::Translations;
use crate::log_facts::LogFact;
use crate::ocr_warm_up::OcrWarmUp;
use crate::place;
use crate::screen::{self, LineScope};
use crate::settings::{
    EnergySaverRule, FullScreenRule, GameRule, GpuMemoryRule, PromptPreparation, ScreenTextApp,
    ScreenTextSettings, Settings, SuggestionDisplay, SuggestionPlaces,
};
use crate::spelling::SpellChecker;
use crate::suggestion_log::{LoggedText, SuggestionLog};

/// The time without keys and clicks after which the caret is where the user types next. A short
/// stop on the way to another field must not start the model.
pub const INPUT_SETTLE_DELAY: Duration = Duration::from_millis(300);
/// The time without keys, clicks and scrolls, after [`INPUT_SETTLE_DELAY`], before the read of the
/// screen and the preparation of the prompt of a user who clicks around in one app without a key
/// ([`SettledWork::Wait`]).
pub const BROWSING_SETTLE_DELAY: Duration = Duration::from_millis(1200);
/// The time from the start of the stop of a game to the unload of the suggestion model. A game
/// needs the memory of the graphics card soon after it starts, so it waits less than an app in
/// full screen.
pub const GAME_UNLOAD_DELAY: Duration = Duration::from_secs(10);
/// The time from the start of the stop of an app in full screen to the unload of the suggestion
/// model. Many apps fill the screen only for some seconds: a media viewer, a screenshot tool, a
/// search window of the system or a task switcher. A load after each of them costs time and
/// energy.
pub const FULL_SCREEN_UNLOAD_DELAY: Duration = Duration::from_secs(30);

/// Whether TypeAlike is currently offering suggestions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Status {
    /// Suggestions are shown while typing.
    #[default]
    Active,
    /// The user paused suggestions from the tray or the badge.
    Paused,
}

impl Status {
    /// The message of the menu entry that pauses or resumes suggestions.
    fn toggle_message(self) -> &'static str {
        match self {
            Self::Active => "menu-pause",
            Self::Paused => "menu-resume",
        }
    }

    /// The message of the name of the app with this status.
    fn name_message(self) -> &'static str {
        match self {
            Self::Active => "status-active",
            Self::Paused => "status-paused",
        }
    }
}

/// The message of the name of the app in a field where the user turned suggestions off.
const OFF_HERE_NAME: &str = "status-off-here";
/// The message of the name of the app while the energy saver of the computer stops suggestions.
const ENERGY_SAVER_NAME: &str = "status-energy-saver";
/// The message of the name of the app while a game in front stops suggestions.
const GAME_NAME: &str = "status-game";
/// The message of the name of the app while an app in full screen stops suggestions.
const FULL_SCREEN_NAME: &str = "status-full-screen";
/// The message of the name of the app while a full graphics card stops suggestions.
const GPU_MEMORY_NAME: &str = "status-gpu-memory";

/// Why TypeAlike keeps the suggestion model unloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StopReason {
    /// The user paused suggestions from the tray or the badge.
    Paused,
    /// The energy saver of the computer is on, and the Energy saving pane stops suggestions then.
    EnergySaver,
    /// A game is in front, and the Energy saving pane stops suggestions then. After the game, a
    /// key still gets a suggestion: the next request for a suggestion that adds text ends this
    /// stop. A preparation of the prompt does not end it.
    Game,
    /// An app in full screen is in front, and the Energy saving pane stops suggestions then. After
    /// the full screen, a key still gets a suggestion: the next request for a suggestion that adds
    /// text ends this stop. A preparation of the prompt does not end it.
    FullScreen,
    /// Other apps need the memory of the graphics card that runs the model, and the Energy saving
    /// pane stops suggestions then. After the card has room for the model again, a key still gets
    /// a suggestion: the next request for a suggestion that adds text ends this stop. A
    /// preparation of the prompt does not end it.
    GpuMemory,
    /// The user did not type or click for the idle timeout of the Energy saving pane. A key still
    /// gets a suggestion: the next request for a suggestion ends this stop.
    Idle,
}

/// The stop of a game or an app in full screen while the suggestion model stays as it is, until
/// the delay of the stop runs out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnloadWait {
    /// The stop that waits: [`StopReason::Game`] or [`StopReason::FullScreen`].
    pub reason: StopReason,
    /// The time from the start of the stop to the unload: [`GAME_UNLOAD_DELAY`] or
    /// [`FULL_SCREEN_UNLOAD_DELAY`].
    pub delay: Duration,
}

/// What TypeAlike does when the input settles in a field, a session starts or a read of the
/// screen answers.
#[derive(Debug, Clone, PartialEq)]
pub enum SettledWork {
    /// Wait for [`BROWSING_SETTLE_DELAY`], then call [`App::on_input_settled`] again, which reads
    /// the screen or prepares the prompt. A key or a click before it ends the wait
    /// ([`App::on_input`]), and so does the read at the stop of a scroll
    /// ([`App::on_scroll_settled`]). Another scroll starts the wait again.
    Wait,
    /// Read the text near the focused field on the screen from `source`, off the thread of the
    /// keys. Give the answer with the id `read` to [`App::on_screen_read`].
    ReadScreen {
        /// The id of the answer.
        read: ScreenReadId,
        /// Where to read the text.
        source: ScreenSource,
    },
    /// Read the text of `window`, the front window of an app that the user left, off the thread of
    /// the keys, for the sessions in other apps. Give the answer with the id `read` to
    /// [`App::on_app_window_read`].
    ReadAppWindow {
        /// The id of the answer.
        read: ScreenReadId,
        /// The window to read.
        window: AppWindow,
    },
    /// Decode the prompt of the focused field before the user types. Submit it as the request of
    /// a [`Reaction::Request`]. Its completion goes to [`App::on_completion`].
    Prepare(InferenceRequest),
    /// Show a suggestion that no key asked for, such as the suggestion for the new line after
    /// Enter: do what the reaction asks, as after a key.
    Suggest(Reaction),
}

/// What a look at the block cursor changed.
#[derive(Debug, Clone, PartialEq)]
pub struct CursorLookOutcome {
    /// Whether the anchor of the mirror moved.
    pub is_anchor_moved: bool,
    /// The end of the suggestion in a field that hides the typed characters, or the new suggestion
    /// in a field that shows them again.
    pub suggestion: Option<SettledWork>,
}

/// The suggestion session and the pause state of TypeAlike, and the views that show them.
///
/// ```
/// use std::time::Duration;
///
/// use typealike_core::app::App;
/// use typealike_core::desktop::{CopiedText, Desktop, Field, Surroundings};
/// use typealike_core::engine::{AfterAccept, Reaction};
/// use typealike_core::inference::{Completion, LogProbability, TokenCount};
/// use typealike_core::key::{Key, Press};
///
/// struct Editor;
///
/// impl Desktop for Editor {
///     fn field(&self) -> Field { Field::Open }
///     fn surroundings(&self) -> Surroundings { Surroundings::default() }
///     fn copied_text(&self) -> Option<CopiedText> { None }
/// }
///
/// let mut app = App::new();
/// app.on_key(Key::Char('B'), Press::First, &Editor);
/// app.on_completion(Ok(Completion {
///     text: "est regards".to_owned(),
///     tokens: TokenCount(2),
///     duration: Duration::from_millis(80),
///     word_log_probabilities: Vec::new(),
///     typed_log_probability: LogProbability::default(),
///     correction: None,
/// }));
///
/// assert_eq!(
///     app.on_key(Key::Tab, Press::First, &Editor),
///     Reaction::Accept { text: "est".to_owned(), then: AfterAccept::Rest(" regards".to_owned()) }
/// );
/// assert!(matches!(
///     app.on_key(Key::Tab, Press::First, &Editor),
///     Reaction::Accept { text, then: AfterAccept::Next(next) }
///         if text == " regards" && matches!(*next, Reaction::Request(_))
/// ));
/// ```
#[derive(Debug, Default)]
pub struct App {
    engine: Engine,
    status: Status,
    is_in_open_field: bool,
    prompt_preparation: PromptPreparation,
    suggestion_display: SuggestionDisplay,
    screen_text: ScreenTextSettings,
    ocr_warm_up: OcrWarmUp,
    suggestion_places: SuggestionPlaces,
    /// The place of the field where the user types while suggestions are paused or off there,
    /// which then has no session.
    idle_field_place: Option<FieldPlace>,
    settled_reads: SettledReads,
    energy_saver: EnergySaver,
    energy_saver_rule: EnergySaverRule,
    game: GameActivity,
    game_rule: GameRule,
    full_screen: FullScreenActivity,
    full_screen_rule: FullScreenRule,
    gpu_memory: GpuMemoryWatch,
    gpu_memory_rule: GpuMemoryRule,
    /// The stops that keep the suggestion model unloaded until the next request for a suggestion:
    /// the idle timeout that ran out, a game or an app in full screen whose unload delay ran out,
    /// and a full graphics card.
    stops_until_request: HashSet<StopReason>,
}

impl App {
    /// Creates an active app with no typed context. Until [`use_settings`](Self::use_settings),
    /// the model reads no writer notes and no clipboard text.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Uses the writer notes and the clipboard access of `settings` from the next key in a new
    /// place on, and its prompt preparation, suggestion display, suggestion length, screen text
    /// and suggestion places from now on. A session in a place that is off now ends, and the
    /// earlier writing keeps none of its text. When the energy saver, a game, an app in full screen
    /// or a full graphics card stops suggestions now, the session ends.
    pub fn use_settings(&mut self, settings: &Settings) {
        self.use_energy_saver_state(self.energy_saver, settings.energy_saving.energy_saver);
        self.use_game_state(self.game, settings.energy_saving.game);
        self.use_full_screen_state(self.full_screen, settings.energy_saving.full_screen);
        self.use_gpu_memory_rule(settings.energy_saving.gpu_memory);
        self.engine.use_settings(settings);
        self.prompt_preparation = settings.prompt_preparation;
        self.suggestion_display = settings.suggestion_display;
        if self.screen_text != settings.screen_text {
            self.engine.forget_screen();
            self.screen_text = settings.screen_text.clone();
        }
        if self.suggestion_places != settings.suggestion_places {
            self.suggestion_places = settings.suggestion_places.clone();
            let off_session_place = self
                .session_place()
                .filter(|place| !place.is_on_in(&self.suggestion_places));
            if let Some(place) = off_session_place {
                self.engine.discard_session();
                self.idle_field_place = Some(place);
            }
        }
    }

    /// Cuts each suggestion of the model before a word that no one of `spell_checkers`, the
    /// dictionary of each language that the user writes, knows, and that the user did not write.
    /// Where the typo rule took typed letters that they know for a typo, asks again without the
    /// rule.
    pub fn use_spell_checkers(&mut self, spell_checkers: Vec<Box<dyn SpellChecker>>) {
        self.engine.use_spell_checkers(spell_checkers);
    }

    /// Uses `energy_saver`, the state of the energy saver of the computer, from now on. When the
    /// energy saver stops suggestions now, the session ends.
    pub fn use_energy_saver(&mut self, energy_saver: EnergySaver) {
        self.use_energy_saver_state(energy_saver, self.energy_saver_rule);
    }

    /// Uses the state of the energy saver and the rule of the Energy saving pane. The session ends
    /// when they start to stop suggestions.
    fn use_energy_saver_state(&mut self, energy_saver: EnergySaver, rule: EnergySaverRule) {
        let was_stopped = self.stops_for_energy_saver();
        self.energy_saver = energy_saver;
        self.energy_saver_rule = rule;
        if self.stops_for_energy_saver() && !was_stopped {
            self.end_session_for_a_stop();
        }
    }

    /// Uses `game`, whether a game is in front, from now on. When a game starts to stop
    /// suggestions, the session ends, and the stop waits for [`GAME_UNLOAD_DELAY`]
    /// ([`unload_wait`](Self::unload_wait)). After that delay, [`StopReason::Game`] applies until
    /// [`end_stops_before_request`](Self::end_stops_before_request) after the game.
    pub fn use_game(&mut self, game: GameActivity) {
        self.use_game_state(game, self.game_rule);
    }

    /// Uses whether a game is in front and the game rule of the Energy saving pane. The session
    /// ends when they start to stop suggestions. A rule that keeps suggestions ends the stop of an
    /// earlier game.
    fn use_game_state(&mut self, game: GameActivity, rule: GameRule) {
        let was_stopped = self.stops_for_game();
        self.game = game;
        self.game_rule = rule;
        if self.stops_for_game() && !was_stopped {
            self.end_session_for_a_stop();
        }
        if rule == GameRule::KeepSuggestions {
            self.stops_until_request.remove(&StopReason::Game);
        }
    }

    /// Uses `full_screen`, whether an app in full screen is in front, from now on. When the full
    /// screen starts to stop suggestions, the session ends, and the stop waits for
    /// [`FULL_SCREEN_UNLOAD_DELAY`] ([`unload_wait`](Self::unload_wait)). After that delay,
    /// [`StopReason::FullScreen`] applies until
    /// [`end_stops_before_request`](Self::end_stops_before_request) after the full screen.
    pub fn use_full_screen(&mut self, full_screen: FullScreenActivity) {
        self.use_full_screen_state(full_screen, self.full_screen_rule);
    }

    /// Uses whether an app in full screen is in front and the full-screen rule of the Energy
    /// saving pane. The session ends when they start to stop suggestions. A rule that keeps
    /// suggestions ends the stop of an earlier full screen.
    fn use_full_screen_state(&mut self, full_screen: FullScreenActivity, rule: FullScreenRule) {
        let was_stopped = self.stops_for_full_screen();
        self.full_screen = full_screen;
        self.full_screen_rule = rule;
        if self.stops_for_full_screen() && !was_stopped {
            self.end_session_for_a_stop();
        }
        if rule == FullScreenRule::KeepSuggestions {
            self.stops_until_request.remove(&StopReason::FullScreen);
        }
    }

    /// Uses `read`, the memory of the graphics card that runs the suggestion model, with `model`,
    /// whether the model is in memory. When the card becomes full and the Energy saving pane stops
    /// suggestions then, the session ends, and [`StopReason::GpuMemory`] applies until the next
    /// request that adds text after the card has room again. Returns the new state when the card
    /// became full or got room again.
    pub fn on_gpu_memory(&mut self, read: GpuMemory, model: ModelPresence) -> Option<GpuMemoryState> {
        let state = self.gpu_memory.state();
        let was_stopped = self.stops_for_gpu_memory();
        self.gpu_memory.on_read(read, model);
        self.start_gpu_memory_stop_when_due(was_stopped);
        Some(self.gpu_memory.state()).filter(|new_state| *new_state != state)
    }

    /// Starts the watch of the memory of the graphics card again after a load of the suggestion
    /// model: the model itself can fill a small card, so the card is full only after a read with
    /// room since the load.
    pub fn on_model_load(&mut self) {
        self.gpu_memory.on_load();
    }

    /// Ends the watch of the memory of the graphics card and its stop, for example when the model
    /// runs on another backend from now on. Returns whether a stop ended.
    pub fn end_gpu_memory_watch(&mut self) -> bool {
        let was_stopped = self.stops_for_gpu_memory();
        self.gpu_memory = GpuMemoryWatch::default();
        self.stops_until_request.remove(&StopReason::GpuMemory) || was_stopped
    }

    /// Uses the rule of the Energy saving pane for a full graphics card. The session ends when it
    /// starts to stop suggestions. A rule that keeps suggestions ends the stop.
    fn use_gpu_memory_rule(&mut self, rule: GpuMemoryRule) {
        let was_stopped = self.stops_for_gpu_memory();
        self.gpu_memory_rule = rule;
        self.start_gpu_memory_stop_when_due(was_stopped);
        if rule == GpuMemoryRule::KeepSuggestions {
            self.stops_until_request.remove(&StopReason::GpuMemory);
        }
    }

    /// Ends the session and keeps the suggestion model unloaded when a full graphics card starts
    /// to stop suggestions now. The card is full after several reads already, so the model unloads
    /// at once.
    fn start_gpu_memory_stop_when_due(&mut self, was_stopped: bool) {
        if self.stops_for_gpu_memory() && !was_stopped {
            self.end_session_for_a_stop();
            self.stops_until_request.insert(StopReason::GpuMemory);
        }
    }

    fn end_session_for_a_stop(&mut self) {
        self.engine.reset();
        self.idle_field_place = None;
    }

    /// The state of the energy saver of the computer.
    #[must_use]
    pub fn energy_saver(&self) -> EnergySaver {
        self.energy_saver
    }

    fn stops_for_energy_saver(&self) -> bool {
        self.energy_saver == EnergySaver::On && self.energy_saver_rule == EnergySaverRule::StopSuggestions
    }

    /// Whether a game is in front of the other apps.
    #[must_use]
    pub fn game(&self) -> GameActivity {
        self.game
    }

    fn stops_for_game(&self) -> bool {
        self.game == GameActivity::InFront && self.game_rule == GameRule::StopSuggestions
    }

    /// Whether an app in full screen is in front of the other apps.
    #[must_use]
    pub fn full_screen(&self) -> FullScreenActivity {
        self.full_screen
    }

    fn stops_for_full_screen(&self) -> bool {
        self.full_screen == FullScreenActivity::InFront
            && self.full_screen_rule == FullScreenRule::StopSuggestions
    }

    fn stops_for_gpu_memory(&self) -> bool {
        self.gpu_memory.state() == GpuMemoryState::Full
            && self.gpu_memory_rule == GpuMemoryRule::StopSuggestions
    }

    /// Whether a key in a place where suggestions are on can get a suggestion: the user did not
    /// pause suggestions, and neither the energy saver, a game, an app in full screen nor a full
    /// graphics card stops them.
    fn offers_suggestions(&self) -> bool {
        self.status == Status::Active
            && !self.stops_for_energy_saver()
            && !self.stops_for_game()
            && !self.stops_for_full_screen()
            && !self.stops_for_gpu_memory()
    }

    /// Why TypeAlike keeps the suggestion model unloaded now, or `None` when it keeps the model
    /// loaded. A pause comes first, then the energy saver, a game, an app in full screen, a full
    /// graphics card, and the idle timeout last. A game or an app in full screen is a reason only after its unload delay
    /// ([`end_unload_wait`](Self::end_unload_wait)).
    #[must_use]
    pub fn stop_reason(&self) -> Option<StopReason> {
        [
            (self.status == Status::Paused, StopReason::Paused),
            (self.stops_for_energy_saver(), StopReason::EnergySaver),
            (self.lasts_until_request(StopReason::Game), StopReason::Game),
            (
                self.lasts_until_request(StopReason::FullScreen),
                StopReason::FullScreen,
            ),
            (
                self.lasts_until_request(StopReason::GpuMemory),
                StopReason::GpuMemory,
            ),
            (self.lasts_until_request(StopReason::Idle), StopReason::Idle),
        ]
        .into_iter()
        .find_map(|(applies, reason)| applies.then_some(reason))
    }

    fn lasts_until_request(&self, reason: StopReason) -> bool {
        self.stops_until_request.contains(&reason)
    }

    /// The stop of a game or an app in full screen that applies now and waits for its delay
    /// before the suggestion model unloads, or `None`. A game comes first, because its delay is
    /// shorter.
    #[must_use]
    pub fn unload_wait(&self) -> Option<UnloadWait> {
        [
            (self.stops_for_game(), StopReason::Game, GAME_UNLOAD_DELAY),
            (
                self.stops_for_full_screen(),
                StopReason::FullScreen,
                FULL_SCREEN_UNLOAD_DELAY,
            ),
        ]
        .into_iter()
        .find(|&(applies, reason, _)| applies && !self.lasts_until_request(reason))
        .map(|(_, reason, delay)| UnloadWait { reason, delay })
    }

    /// Ends the wait of each stop of a game or an app in full screen that applies now: it becomes
    /// a [`stop_reason`](Self::stop_reason), which keeps the suggestion model unloaded until the
    /// next request that adds text after the stop.
    pub fn end_unload_wait(&mut self) {
        let waiting = [
            (self.stops_for_game(), StopReason::Game),
            (self.stops_for_full_screen(), StopReason::FullScreen),
        ];
        self.stops_until_request.extend(
            waiting
                .into_iter()
                .filter_map(|(applies, reason)| applies.then_some(reason)),
        );
    }

    /// Ends the stops that last until a request, except the stop of a game or an app in full
    /// screen that is still in front, and the stop of a graphics card that is still full. Returns
    /// whether one of them ended.
    fn end_stops_until_request(&mut self) -> bool {
        let is_game = self.stops_for_game();
        let is_full_screen = self.stops_for_full_screen();
        let is_gpu_memory_full = self.stops_for_gpu_memory();
        let count = self.stops_until_request.len();
        self.stops_until_request.retain(|reason| match reason {
            StopReason::Game => is_game,
            StopReason::FullScreen => is_full_screen,
            StopReason::GpuMemory => is_gpu_memory_full,
            StopReason::Paused | StopReason::EnergySaver | StopReason::Idle => false,
        });
        self.stops_until_request.len() < count
    }

    /// Handles the end of the idle timeout of the Energy saving pane: the session ends as after a
    /// focus change, and [`StopReason::Idle`] applies until [`end_idle`](Self::end_idle) or
    /// [`end_stops_before_request`](Self::end_stops_before_request).
    pub fn on_idle(&mut self) -> Reaction {
        self.stops_until_request.insert(StopReason::Idle);
        self.settled_reads.restart();
        self.on_context_lost()
    }

    /// Ends the stop of the idle timeout. Returns whether the app was idle.
    pub fn end_idle(&mut self) -> bool {
        self.stops_until_request.remove(&StopReason::Idle)
    }

    /// Ends the stops that last until the next request for a suggestion: the idle timeout, a game
    /// or an app in full screen that left the front, and a graphics card that has room again.
    /// Returns whether one of them ended.
    pub fn end_stops_before_request(&mut self) -> bool {
        self.end_stops_until_request()
    }

    /// The glyph that the tray icon shows, whose robot the badge also shows, and the message of
    /// the name of the app with that glyph.
    fn shown_glyph(&self) -> (TrayGlyph, &'static str) {
        let stop_name = [
            (self.stops_for_energy_saver(), ENERGY_SAVER_NAME),
            (self.stops_for_game(), GAME_NAME),
            (self.stops_for_full_screen(), FULL_SCREEN_NAME),
            (self.stops_for_gpu_memory(), GPU_MEMORY_NAME),
        ]
        .into_iter()
        .find_map(|(applies, name)| applies.then_some(name));
        match stop_name {
            Some(name) if self.status == Status::Active => (TrayGlyph::Stopped, name),
            _ => (TrayGlyph::from(self.status), self.status.name_message()),
        }
    }

    /// The place of the session, if a session runs.
    fn session_place(&self) -> Option<FieldPlace> {
        self.engine.has_session().then(|| FieldPlace {
            app: self.engine.session_app().cloned(),
            host: self.engine.session_domain().map(str::to_owned),
            is_private_window: self.engine.is_session_in_private_window(),
        })
    }

    /// The number of the items in each collection of the app that grows while TypeAlike runs.
    #[must_use]
    pub fn kept_items(&self) -> KeptItems {
        self.engine.kept_items()
    }

    /// Uses `entries`, the earlier writing of the user, oldest first, from the next key in a new
    /// place on.
    pub fn use_history(&mut self, entries: Vec<HistoryEntry>) {
        self.engine.use_history(entries);
    }

    /// Uses `entries`, the earlier writing that the store read, oldest first, and keeps the texts
    /// that the app kept since the start of the load after them.
    pub fn use_loaded_history(&mut self, entries: Vec<HistoryEntry>) {
        self.engine.use_loaded_history(entries);
    }

    /// Returns the earlier writing of the user, oldest first, when it changed since the last call:
    /// a finished typing added a text, or [`forget_history_of`](Self::forget_history_of) dropped
    /// texts.
    pub fn history_to_save(&mut self) -> Option<&[HistoryEntry]> {
        self.engine.history_to_save()
    }

    /// Forgets the earlier writing of the app with `app_id`.
    pub fn forget_history_of(&mut self, app_id: &str) {
        self.engine.forget_history_of(app_id);
    }

    /// Handles the caret that settled after a key. After a pressed Enter, it reads the field of
    /// `desktop` once, and returns the suggestion for the new line when the field shows the text
    /// of the session and a new line. The read when the input settles still decides whether the
    /// session continues there.
    pub fn on_caret_settled(&mut self, desktop: &dyn Desktop) -> Option<Reaction> {
        self.engine.suggest_on_settled_caret(desktop)
    }

    /// Handles a key, a click or another input, before what the input does. It ends the wait of a
    /// read of the screen ([`SettledWork::Wait`]), because the input then settles again.
    pub fn on_input(&mut self) {
        self.settled_reads.end_wait();
    }

    /// Whether a read of the screen waits, because the user clicks around in one app without a key
    /// ([`SettledWork::Wait`]).
    #[must_use]
    pub fn waits_to_read(&self) -> bool {
        self.settled_reads.is_waiting()
    }

    /// Handles [`INPUT_SETTLE_DELAY`] without keys and clicks. After Enter, it reads the field of
    /// `desktop` again. When the field shows the text of the session and a new line, the session
    /// continues there, and it returns the suggestion for the new line, unless the settled caret
    /// already asked for that line. Else the session ends, and the suggestion of the settled caret
    /// hides.
    /// Without Enter, the session takes the words that the app changed in the field, as an
    /// autocorrect does. A session whose field held no text takes the field when it shows text, and
    /// ends without its text when the place of that field is off. A session that a shortcut ended
    /// keeps only the text that the field still holds. After a key that the OS repeated while the
    /// user held it, it then returns the suggestion for the text of the session. It also does so
    /// when the read of the field changed the text of a suggestion that runs or shows, and the user
    /// pressed no key after its request. When the user named a recent app whose screen the prompt
    /// then shows, it returns the request for the suggestion again, unless the last key accepted a
    /// part of it.
    /// In a text field that gets suggestions, of an app where the screen text is on, it then starts
    /// a read of the screen, unless the session has its final screen text or waits for a read.
    /// Else, without a session, it prepares the prompt of the focused field of `desktop` with
    /// [`PromptPreparation::OnFocus`], or in a place where the earlier writing has a text, unless a
    /// game or an app in full screen keeps the model unloaded until a key. When nothing of this is
    /// due, also in a place where suggestions are off, it reads the window of an app that the user
    /// left and that has no read yet.
    ///
    /// From the third settle in a row in one app that reads the screen or prepares a prompt without
    /// a key between them, that read and that preparation wait ([`SettledWork::Wait`]). The rest of
    /// this work does not wait.
    pub fn on_input_settled(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        let has_waited = self.settled_reads.end_wait();
        self.settled_reads.follow_app(desktop.surroundings().app_id);
        self.engine.end_typing();
        self.engine.note_focused_app(desktop);
        self.settled_field_work(has_waited, desktop)
            .or_else(|| self.read_left_window(desktop))
    }

    /// The work of [`on_input_settled`](Self::on_input_settled) for the focused field of `desktop`,
    /// where the read of the screen already `has_waited` or not.
    fn settled_field_work(&mut self, has_waited: bool, desktop: &dyn Desktop) -> Option<SettledWork> {
        let is_open = desktop.field() == Field::Open;
        if !self.offers_suggestions() || !is_open || !self.allows_suggestions_in(desktop) {
            return None;
        }
        self.engine.follow_key_ended_session(desktop);
        if let Some(reaction) = self.engine.suggest_on_new_line(desktop) {
            return Some(SettledWork::Suggest(reaction));
        }
        let off_new_place = self
            .engine
            .follow_field(desktop)
            .then(|| FieldPlace::of(&desktop.surroundings()))
            .filter(|place| !place.is_on_in(&self.suggestion_places));
        if let Some(place) = off_new_place {
            self.engine.discard_session();
            self.idle_field_place = Some(place);
            return None;
        }
        let names_another_app = self.engine.names_another_app();
        let has_new_preface = self.engine.take_waiting_preface(desktop)
            || (self.is_preparation_due(desktop) && self.engine.pick_texts_again(desktop));
        if let Some(reaction) = self.engine.suggest_when_due() {
            return Some(SettledWork::Suggest(reaction));
        }
        if names_another_app && has_new_preface && self.engine.has_unaccepted_offer() {
            return Some(SettledWork::Suggest(self.engine.request_again()));
        }
        let needs_wait = !has_waited && self.settled_reads.needs_wait();
        if needs_wait && self.is_in_field_without_session(desktop) {
            self.settled_reads.start_wait();
            self.engine.note_waiting_read();
            return Some(SettledWork::Wait);
        }
        let work = self.read_screen_or_prepare(has_new_preface, desktop);
        if work.is_some() {
            self.settled_reads.add();
        }
        work
    }

    /// Whether the focused field of `desktop` can get suggestions and no session runs there.
    fn is_in_field_without_session(&self, desktop: &dyn Desktop) -> bool {
        let surroundings = desktop.surroundings();
        !self.engine.has_session() && surroundings.holds_text() && !place::is_excluded_field(&surroundings)
    }

    /// Starts the read of the screen of a settled input in the focused field of `desktop`. Without
    /// one, it prepares the prompt when no session runs, or when the session `has_new_preface`.
    fn read_screen_or_prepare(
        &mut self,
        has_new_preface: bool,
        desktop: &dyn Desktop,
    ) -> Option<SettledWork> {
        if self.reads_screen_in(desktop) {
            let source = self.screen_source(desktop);
            if let Some(read) = self.engine.start_screen_read(source) {
                return Some(SettledWork::ReadScreen { read, source });
            }
        }
        if self.engine.has_session() && !has_new_preface {
            return None;
        }
        self.read_left_window_or_prepare(desktop)
    }

    /// Handles the answer to a read of the screen. When the lines of the accessibility tree that
    /// the prompt can keep hold few words and `desktop` can do an OCR, it returns the OCR read. Else the screen text goes into the
    /// session when the session has no final screen text, and into the next session. When the new
    /// text changes the prompt of the suggestion that runs or shows, and the user pressed no key
    /// after its request, it returns the request for that suggestion again. Else, with
    /// [`PromptPreparation::OnFocus`], or in a place where the earlier writing has a text, it then
    /// returns the request that prepares the prompt of the focused field of `desktop` with the new
    /// screen text, unless a game or an app in full screen keeps the model unloaded until a key.
    /// In a place where suggestions are off, it only keeps the screen text.
    pub fn on_screen_read(&mut self, read: ScreenRead, desktop: &dyn Desktop) -> Option<SettledWork> {
        let is_active = self.is_screen_read_active(desktop);
        let is_ocr_due = self.is_ocr_due(&read, desktop);
        let can_read_ocr = self.ocr_warm_up.allows_reads();
        let ocr = (is_ocr_due && can_read_ocr).then(|| OcrRead {
            area: self.read_area(&self.engine.as_session_sees(desktop.surroundings())),
        });
        if let Some(ocr) = ocr
            && let Some(ocr_read) = self.engine.start_ocr_after(read.id, read.text.clone(), ocr)
        {
            return Some(SettledWork::ReadScreen {
                read: ocr_read,
                source: ScreenSource::Ocr(ocr),
            });
        }
        let is_ocr_missing = is_ocr_due && (!can_read_ocr || read.text.is_none());
        let answer = self.engine.on_screen_read(read, desktop);
        if answer != ScreenAnswer::Dropped {
            self.engine.note_ocr_lines(if is_ocr_missing {
                OcrLines::Missing
            } else {
                OcrLines::Complete
            });
        }
        self.work_after_answer(answer, is_active, desktop)
    }

    /// The source of the read of the screen that waits for its answer, else
    /// [`ScreenSource::Cursor`] while only a look at the cursor waits. `None` while nothing waits.
    #[must_use]
    pub fn waiting_screen_read(&self) -> Option<ScreenSource> {
        self.engine.waiting_screen_read()
    }

    /// Ends the read of the screen and the look at the cursor that got no answer in time, as
    /// answers without text, so that one read that never answers does not stop the later reads.
    /// An OCR read keeps the lines of the read of the tree before it. The ended reads start no OCR,
    /// their late answers drop, and the session reads the screen again at its next key or settled
    /// input. Then, as after an answer, it returns the request of the suggestion again or the
    /// request that prepares the prompt ([`App::on_screen_read`]).
    pub fn end_unanswered_screen_reads(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        let is_active = self.is_screen_read_active(desktop);
        let answer = self.engine.end_unanswered_screen_reads(desktop);
        self.work_after_answer(answer, is_active, desktop)
    }

    /// What TypeAlike does after `answer` kept or dropped the text of a read of the screen, in a
    /// field where the read goes into a session that offers suggestions when `is_active`.
    fn work_after_answer(
        &mut self,
        answer: ScreenAnswer,
        is_active: bool,
        desktop: &dyn Desktop,
    ) -> Option<SettledWork> {
        match answer {
            ScreenAnswer::Dropped => None,
            _ if !is_active => None,
            ScreenAnswer::ChangedSuggestionPrompt => Some(SettledWork::Suggest(self.engine.request_again())),
            ScreenAnswer::Kept => self.read_left_window_or_prepare(desktop),
        }
    }

    /// Whether `read` is the read of the window of the app that the user left, which waits for its
    /// answer ([`SettledWork::ReadAppWindow`]).
    #[must_use]
    pub fn is_app_window_read(&self, read: ScreenReadId) -> bool {
        self.engine.is_app_window_read(read)
    }

    /// The id of the read of the window of the app that the user left, while it waits for its
    /// answer.
    #[must_use]
    pub fn waiting_app_window_read(&self) -> Option<ScreenReadId> {
        self.engine.waiting_app_window_read()
    }

    /// Handles the answer to the read of the window of an app that the user left. Its text goes into
    /// the session that starts in the focused field of `desktop`, and into later sessions. Then it
    /// returns the read of the next app that the user left, else, without a session, the request
    /// that prepares the prompt of that field. While a read of the screen runs, its answer does this
    /// work.
    pub fn on_app_window_read(&mut self, read: ScreenRead, desktop: &dyn Desktop) -> Option<SettledWork> {
        if !self.engine.on_app_window_read(read, desktop) || self.engine.is_reading_screen() {
            return None;
        }
        if self.engine.has_session() || !self.is_screen_read_active(desktop) {
            return self.read_left_window(desktop);
        }
        self.read_left_window_or_prepare(desktop)
    }

    /// Returns the read of the window of an app that the user left, for the session that a
    /// preparation starts in the focused field of `desktop`, when the engine starts one. Else it
    /// returns that preparation, or nothing while such a read waits for its answer. A session that
    /// runs, and an app that gets no screen of another app, wait for no such read.
    fn read_left_window_or_prepare(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        if !self.engine.has_session() && self.engine.uses_previous_screens(desktop) {
            if let Some(work) = self.read_left_window(desktop) {
                return Some(work);
            }
            if self.engine.waiting_app_window_read().is_some() {
                return None;
            }
        }
        self.prepare_on_focus(desktop).map(SettledWork::Prepare)
    }

    /// Returns the read of the window of an app that the user left before the app of `desktop`, when
    /// the engine starts one. It starts none while suggestions are off or TypeAlike prepares no
    /// prompt there, so that the read never delays the first suggestion. The read can use the OCR
    /// of the whole window when the OCR reads at once.
    fn read_left_window(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        let is_due =
            self.offers_suggestions() && self.is_preparation_due(desktop) && !self.waits_for_text_request();
        if !is_due {
            return None;
        }
        let ocr = self.reads_ocr_at_once(desktop).then_some(OcrRead {
            area: ReadArea::Window,
        });
        let (read, window) = self.engine.start_app_window_read(desktop, ocr)?;
        Some(SettledWork::ReadAppWindow { read, window })
    }

    /// Handles the end of a wait for the OCR, with its success or its failure: a warm-up, also of
    /// an OCR that the platform loads again, or a recognition past its deadline. The warm-up of the
    /// OCR is then over. A session whose last read needed the OCR and got no answer of it reads the
    /// screen again at its next key, a limited number of times until the OCR answers.
    pub fn on_ocr_wait_end(&mut self) {
        self.ocr_warm_up.end();
        self.engine.on_ocr_wait_end();
    }

    /// Starts the warm-up of the OCR when `read` is the first answer after which an OCR is due, on
    /// a platform whose OCR reads only after a warm-up ([`OcrStart::AfterWarmUp`]). Tells whether
    /// the platform must start it now. Until the warm-up ends, [`App::on_screen_read`] starts no
    /// OCR read.
    pub fn start_ocr_warm_up(&mut self, read: &ScreenRead, desktop: &dyn Desktop) -> bool {
        desktop.ocr_start() == OcrStart::AfterWarmUp
            && self.is_ocr_due(read, desktop)
            && self.ocr_warm_up.start()
    }

    /// Whether a screen read in the focused field of `desktop` goes into a session that offers
    /// suggestions.
    fn is_screen_read_active(&self, desktop: &dyn Desktop) -> bool {
        self.offers_suggestions() && desktop.field() == Field::Open && self.allows_suggestions_in(desktop)
    }

    /// Whether the answer `read` needs an OCR: the lines of the tree hold too few words, and
    /// `desktop` can do an OCR now.
    fn is_ocr_due(&self, read: &ScreenRead, desktop: &dyn Desktop) -> bool {
        self.is_screen_read_active(desktop)
            && desktop.ocr_availability() == OcrAvailability::Ready
            && !read.text.as_ref().is_some_and(|text| {
                let surroundings = self.engine.as_session_sees(desktop.surroundings());
                screen::has_enough_words(text, &surroundings)
            })
    }

    /// Handles a scroll, which moves the text on the screen: the session reads the screen again at
    /// its next key.
    pub fn on_scroll(&mut self) {
        self.engine.read_screen_again();
    }

    /// Handles the stop of a scroll. In a text field that gets suggestions, of a chat or an email
    /// app where the screen text is on, it returns the read of the accessibility tree, so that the
    /// screen text also gets the lines that the scroll showed. Give the answer to
    /// [`App::on_screen_read`]. The read takes the place of a read that waits
    /// ([`App::waits_to_read`]), so that wait ends.
    pub fn on_scroll_settled(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        let field = ReadField {
            desktop,
            surroundings: desktop.surroundings(),
        };
        let is_active =
            self.offers_suggestions() && desktop.field() == Field::Open && self.allows_suggestions_in(&field);
        let is_conversation = LineScope::of(&field.surroundings) == LineScope::Column;
        if !is_active || !is_conversation || !self.reads_screen_in(&field) {
            return None;
        }
        let source = self.screen_source(&field);
        let read = self.engine.start_screen_read(source)?;
        self.settled_reads.end_wait();
        Some(SettledWork::ReadScreen { read, source })
    }

    /// Starts a read of the screen for the session of the last key, when the session is in a text
    /// field that gets suggestions, of an app where the screen text is on. The session uses the
    /// stored screen text until the answer comes. A session that has its own screen text or waits
    /// for a read starts none. The read starts with the OCR in a field of `desktop` that shows its
    /// text only on the screen, when the OCR can read now.
    pub fn start_session_screen_read(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        if !self.engine.is_session_screen_read_due(&self.screen_text) {
            return None;
        }
        let source = self.screen_source(desktop);
        self.engine
            .start_screen_read(source)
            .map(|read| SettledWork::ReadScreen { read, source })
    }

    /// The source of a new read of the screen in the focused field of `desktop`, which keeps the
    /// area of the field ([`screen::read_area`]). The tree holds no text of a field that shows its
    /// text only on the screen, as a terminal, so that field reads with the OCR at once when the
    /// OCR can read now: with no warm-up, or after its warm-up.
    fn screen_source(&self, desktop: &dyn Desktop) -> ScreenSource {
        let surroundings = self.engine.as_session_sees(desktop.surroundings());
        let area = self.read_area(&surroundings);
        let is_ocr_first = surroundings.shows_text_only_on_screen
            && self.reads_ocr_at_once(desktop)
            && self.is_screen_read_active(desktop);
        if is_ocr_first {
            ScreenSource::Ocr(OcrRead { area })
        } else {
            ScreenSource::Accessibility(TreeRead { area })
        }
    }

    /// The area of a new read of the screen in the field of `surroundings`: the pane around the
    /// cursor in a terminal that the app draws in its window, else [`screen::read_area`].
    fn read_area(&self, surroundings: &Surroundings) -> ReadArea {
        self.engine
            .drawn_terminal_cursor()
            .map_or_else(|| screen::read_area(surroundings), ReadArea::PaneAround)
    }

    /// Whether `desktop` can read the screen with OCR now, and without a wait for the load of its
    /// model: with no warm-up, or after its warm-up.
    fn reads_ocr_at_once(&self, desktop: &dyn Desktop) -> bool {
        let is_ocr_warm = match desktop.ocr_start() {
            OcrStart::Immediate => true,
            OcrStart::AfterWarmUp => self.ocr_warm_up == OcrWarmUp::Ended,
        };
        is_ocr_warm && desktop.ocr_availability() == OcrAvailability::Ready
    }

    /// The app where the user types now, when it has an id. The first key in a field starts the
    /// typing there, also while suggestions are paused or off there.
    #[must_use]
    pub fn typed_app(&self) -> Option<&ScreenTextApp> {
        self.engine
            .session_app()
            .or_else(|| self.idle_field_place.as_ref()?.app.as_ref())
    }

    /// The host of the website where the user types now, if any. The first key in a field starts
    /// the typing there, also while suggestions are paused or off there.
    #[must_use]
    pub fn typed_host(&self) -> Option<&str> {
        self.engine
            .session_domain()
            .or_else(|| self.idle_field_place.as_ref()?.host.as_deref())
    }

    /// Whether the focused field of `desktop` gives no text in a place where suggestions are on.
    /// Some apps build the text of their fields only after an assistive app reads the tree of the
    /// window, so the platform then reads that tree.
    #[must_use]
    pub fn should_wake_field_text(&self, desktop: &dyn Desktop) -> bool {
        let surroundings = desktop.surroundings();
        self.offers_suggestions()
            && desktop.field() == Field::Open
            && !surroundings.holds_text()
            && FieldPlace::of(&surroundings).is_on_in(&self.suggestion_places)
    }

    /// Whether suggestions show in the focused field of `desktop`. A session runs only in a place
    /// where they show.
    fn allows_suggestions_in(&self, desktop: &dyn Desktop) -> bool {
        self.engine.has_session() || FieldPlace::of(&desktop.surroundings()).is_on_in(&self.suggestion_places)
    }

    /// Whether the user types in a place where suggestions are off.
    fn is_in_off_place(&self) -> bool {
        self.idle_field_place
            .as_ref()
            .is_some_and(|place| !place.is_on_in(&self.suggestion_places))
    }

    fn reads_screen_in(&self, desktop: &dyn Desktop) -> bool {
        let surroundings = self.engine.as_session_sees(desktop.surroundings());
        surroundings.holds_text()
            && !place::is_excluded_field(&surroundings)
            && surroundings
                .app_id
                .is_some_and(|app_id| self.screen_text.allows(&app_id))
    }

    fn prepare_on_focus(&mut self, desktop: &dyn Desktop) -> Option<InferenceRequest> {
        if self.is_preparation_due(desktop) && !self.waits_for_text_request() {
            self.engine.prepare(desktop)
        } else {
            None
        }
    }

    /// Whether a game, an app in full screen or a full graphics card keeps the suggestion model
    /// unloaded until a request that adds text. A preparation adds no text, so it must not load the
    /// model then.
    fn waits_for_text_request(&self) -> bool {
        [StopReason::Game, StopReason::FullScreen, StopReason::GpuMemory]
            .into_iter()
            .any(|reason| self.lasts_until_request(reason))
    }

    /// Whether TypeAlike prepares the prompt of the focused field of `desktop` before a key: with
    /// [`PromptPreparation::OnFocus`], or in a place where the earlier writing has a text.
    fn is_preparation_due(&self, desktop: &dyn Desktop) -> bool {
        match self.prompt_preparation {
            PromptPreparation::OnFocus => true,
            PromptPreparation::OnFirstKey => self.engine.has_earlier_writing_in(desktop),
        }
    }

    /// Handles a key pressed in the focused field of `desktop`, before the key reaches the field.
    /// While suggestions are paused, the energy saver, a game or an app in full screen stops them,
    /// or they are off in the app or on the website of the field, the key gets no suggestion and starts no session.
    /// A key that the OS repeats while the user holds it gets no suggestion until the input
    /// settles.
    pub fn on_key(&mut self, key: Key, press: Press, desktop: &dyn Desktop) -> Reaction {
        self.settled_reads.restart();
        let field = desktop.field();
        self.is_in_open_field = field == Field::Open;
        if !self.is_in_open_field {
            let is_typed_letter =
                matches!(key, Key::Char(character) if !character.is_whitespace() && !character.is_control());
            if field == Field::Excluded && is_typed_letter {
                self.engine.forget_app_screen(desktop);
            }
            self.idle_field_place = None;
            return self.engine.reset();
        }
        if self.offers_suggestions() && !self.engine.starts_session_with(key) {
            return self.engine.on_key(key, press, desktop);
        }
        let read_field = ReadField {
            desktop,
            surroundings: desktop.surroundings(),
        };
        let place = FieldPlace::of(&read_field.surroundings);
        if self.offers_suggestions() && place.is_on_in(&self.suggestion_places) {
            self.idle_field_place = None;
            return self.engine.on_key(key, press, &read_field);
        }
        self.idle_field_place = Some(place);
        Reaction::Hide
    }

    /// Handles the completion of the last [`Reaction::Request`].
    pub fn on_completion(&mut self, result: Result<Completion, InferenceError>) -> Reaction {
        self.engine.on_completion(result)
    }

    /// Handles the turn after the key that returned [`Reaction::RequestAfterKey`]: returns the
    /// request at the caret that waits, after the dictionary gave its guesses. `None` when no
    /// request waits, because a later key or event replaced it.
    pub fn on_guess_turn(&mut self) -> Option<InferenceRequest> {
        self.engine.on_guess_turn()
    }

    /// Returns the rule that hid the suggestion of the completion of the newest request, once.
    pub fn take_hiding_rule(&mut self) -> Option<HidingRule> {
        self.engine.take_hiding_rule()
    }

    /// Returns why the answer of the last completion shows no ghost text, once. `None` when its
    /// ghost text shows, or a rule hid its suggestion.
    pub fn take_no_ghost_reason(&mut self) -> Option<NoGhostReason> {
        self.engine.take_no_ghost_reason()
    }

    /// Returns what the newest read of the screen gave the session from the input line of a field
    /// that shows its text only on the screen, once.
    pub fn take_input_line_outcome(&mut self) -> Option<InputLineOutcome> {
        self.engine.take_input_line_outcome()
    }

    /// Collects the facts for the suggestion log from now on when `suggestion_log` is on.
    pub fn use_suggestion_log(&mut self, suggestion_log: SuggestionLog) {
        self.engine.use_suggestion_log(suggestion_log);
    }

    /// Returns the facts for the suggestion log since the last call. It has none while the log is
    /// off.
    pub fn take_log_facts(&mut self) -> Vec<LogFact> {
        self.engine.take_log_facts()
    }

    /// Notes that the ghost text of the suggestion is on the screen, for the suggestion log.
    pub fn note_visible_suggestion(&mut self) {
        self.engine.note_visible_suggestion();
    }

    /// Handles `text`, the text that the completion of the last [`Reaction::Request`] added so far.
    /// Returns the reaction when the ghost text changes, or `None`. Only
    /// [`SuggestionDisplay::WordByWord`] changes the ghost text before the completion finishes.
    /// In each display, a typed key that continues `text` keeps the request.
    pub fn on_partial_completion(&mut self, text: &str) -> Option<Reaction> {
        match self.suggestion_display {
            SuggestionDisplay::WordByWord => self.engine.on_partial_completion(text),
            SuggestionDisplay::WhenComplete => {
                self.engine.record_partial_completion(text);
                None
            }
        }
    }

    /// Handles the caret moving somewhere unknown: focus change, mouse click. The screen text
    /// of the last field is not used again, and the pause of the suggestions in the field ends.
    pub fn on_context_lost(&mut self) -> Reaction {
        self.is_in_open_field = false;
        self.idle_field_place = None;
        self.engine.forget_screen();
        self.engine.end_field_pause();
        self.engine.reset()
    }

    /// Ends the pause of the suggestions in the field that [`Reaction::PauseField`] started, so
    /// that the next key there gets a suggestion again.
    pub fn end_field_pause(&mut self) {
        self.engine.end_field_pause();
    }

    /// Returns what the tray icon and menu must show now, with the texts of `translations`. While
    /// the energy saver, a game or an app in full screen stops suggestions, the icon shows as
    /// stopped.
    #[must_use]
    pub fn tray_view(&self, translations: &Translations) -> TrayView {
        let (glyph, name) = self.shown_glyph();
        TrayView {
            glyph,
            tooltip: translations.text(name),
            ..TrayView::of(self.status, translations)
        }
    }

    /// The anchor of the mirror when the platform finds no caret in the field at `field` on the
    /// screen, in a field that shows its text only on the screen, as a terminal: the block cursor
    /// that a look of the session found, else the bottom edge of the field. The input line of a
    /// terminal is most often near that edge. `None` for other fields, whose mirror shows next to
    /// the field.
    #[must_use]
    pub fn mirror_anchor(&self, field: Option<ScreenRect>) -> Option<MirrorAnchor> {
        self.engine.mirror_anchor(field)
    }

    /// Starts a look at the block cursor of the field of the session, a capture of its pixels
    /// without OCR, when its field shows its text only on the screen, `desktop` can capture it,
    /// and the user typed far enough since the newest look: the next key while no look of the
    /// session found the cursor, else enough keys to wrap the typed line. The screen text setting
    /// of its app must allow it. Give the answer to [`App::on_cursor_look`].
    pub fn start_cursor_look(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        let is_allowed = self
            .engine
            .session_app()
            .is_some_and(|app| self.screen_text.allows(&app.app_id));
        if !is_allowed
            || !self.engine.is_cursor_look_due()
            || desktop.ocr_availability() != OcrAvailability::Ready
        {
            return None;
        }
        self.engine
            .start_cursor_look()
            .map(|read| SettledWork::ReadScreen {
                read,
                source: ScreenSource::Cursor,
            })
    }

    /// Starts a look at the pixels of the field of the session at a key, when the looks still search
    /// for a proof: for a terminal in a window without a text field, or for a terminal that shows
    /// the typed characters. Only the first keys of a session start one.
    pub fn start_proof_look(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        if !self.engine.needs_proof() {
            return None;
        }
        self.start_cursor_look(desktop)
    }

    /// Whether the session is in a terminal that the app draws in its window without a field. No
    /// ghost text shows there before a look finds the cursor.
    #[must_use]
    pub fn is_in_drawn_terminal(&self) -> bool {
        self.engine.drawn_terminal_cursor().is_some()
    }

    /// Starts the read of the pane of the terminal that a look found in the window of the session,
    /// unless the session has its screen text or waits for it.
    pub fn read_drawn_terminal(&mut self, desktop: &dyn Desktop) -> Option<SettledWork> {
        if !self.is_in_drawn_terminal() {
            return None;
        }
        self.start_session_screen_read(desktop)
    }

    /// Whether `read` is the look at the cursor that runs, which has no text for the prompt.
    #[must_use]
    pub fn is_cursor_look(&self, read: ScreenReadId) -> bool {
        self.engine.is_cursor_look(read)
    }

    /// Keeps the look at the block cursor of `read` for the session, when `read` answers the look
    /// that runs or the newest read of the screen. The suggestion that runs or shows ends when the
    /// field turns out to hide the typed characters, and a new one starts when a later look proves
    /// that the field shows them.
    pub fn on_cursor_look(&mut self, read: &ScreenRead) -> CursorLookOutcome {
        let withheld_before = self.engine.withholds_suggestions();
        let is_anchor_moved = self.engine.on_cursor_look(read);
        let suggestion = match (withheld_before, self.engine.withholds_suggestions()) {
            (false, true) => Some(self.engine.dismiss()),
            (true, false) => Some(self.engine.suggest()),
            (false, false) | (true, true) => None,
        };
        CursorLookOutcome {
            is_anchor_moved,
            suggestion: suggestion.map(SettledWork::Suggest),
        }
    }

    /// How a record of the suggestion log holds the text of the session, masked without a session.
    #[must_use]
    pub fn logged_text(&self) -> LoggedText {
        self.engine.logged_text()
    }

    /// Returns the text before the caret in the session, empty without a session.
    #[must_use]
    pub fn text_before_caret(&self) -> &str {
        self.engine.text_before_caret()
    }

    /// Whether the line of the caret has no text after the caret, also without a session, as a look
    /// that sees `after` shows it. `false` in a field that hides that line, because text can follow
    /// the caret there.
    #[must_use]
    pub fn is_caret_at_line_end(&self, after: AfterCaret) -> bool {
        self.engine.is_caret_at_line_end(after)
    }

    /// What the field shows on the lines below the line of the caret, as the text after the caret
    /// of the session shows it. Without a session, the lines are empty.
    #[must_use]
    pub fn lines_below_caret(&self) -> LinesBelow {
        self.engine.lines_below_caret()
    }

    /// Whether the ghost text has a suggestion or a fix, or the completion of the newest
    /// [`Reaction::Request`] still runs and can give one.
    #[must_use]
    pub fn has_offer(&self) -> bool {
        self.engine.has_offer()
    }

    /// Whether the ghost text is a part of the completion of the newest [`Reaction::Request`],
    /// which still runs.
    #[must_use]
    pub fn shows_running_part(&self) -> bool {
        self.engine.shows_running_part()
    }

    /// Whether the badge shows at the caret: while the user types in a field that TypeAlike
    /// watches.
    #[must_use]
    pub fn has_badge(&self) -> bool {
        self.is_in_open_field
    }

    /// Returns the badge to show at the caret, with the texts of `translations`, or `None` while
    /// the user types in no field that TypeAlike watches. In a place where suggestions are off, and
    /// while the energy saver, a game or an app in full screen stops suggestions, the badge shows
    /// as paused.
    #[must_use]
    pub fn badge_view(&self, translations: &Translations) -> Option<BadgeView> {
        self.is_in_open_field.then(|| {
            let (status, name) = if self.offers_suggestions() && self.is_in_off_place() {
                (Status::Paused, OFF_HERE_NAME)
            } else {
                let (glyph, name) = self.shown_glyph();
                (glyph.face(), name)
            };
            BadgeView {
                status,
                label: translations.text(name),
                frame: None,
            }
        })
    }

    /// Returns the menu that a click on the badge at the caret shows, or `None` while no badge
    /// shows. The menu pauses or resumes suggestions. In a private window, it also turns on or off
    /// the switch that stops suggestions in private windows. When the lists of
    /// `suggestion_places` have the app or the website where the user types, it also turns their
    /// suggestions on or off. When the lists of `screen_text` and `personalization` have the app,
    /// it also switches the screen text of the app and selects the scope of its earlier writing.
    /// The entries have the texts of `translations`.
    #[must_use]
    pub fn badge_menu(&self, settings: &BadgeSettings<'_>, translations: &Translations) -> Option<BadgeMenu> {
        if !self.is_in_open_field {
            return None;
        }
        let pause = BadgeEntry::Item(BadgeItem {
            label: translations.text(self.status.toggle_message()),
            command: BadgeCommand::TogglePause,
            is_checked: false,
            is_enabled: true,
        });
        let place_entries = self
            .session_place()
            .or_else(|| self.idle_field_place.clone())
            .map(|place| place_entries(&place, settings, translations))
            .unwrap_or_default();
        let separator = (!place_entries.is_empty()).then_some(BadgeEntry::Separator);
        Some(BadgeMenu {
            entries: [Some(pause), separator]
                .into_iter()
                .flatten()
                .chain(place_entries)
                .collect(),
            language: translations.language(),
        })
    }

    /// Runs a command picked from the tray menu or the menu of the badge.
    pub fn on_tray_command(&mut self, command: TrayCommand) -> TrayOutcome {
        match command {
            TrayCommand::TogglePause => self.toggle_pause(),
            TrayCommand::OpenSettings => TrayOutcome::OpenSettings,
            TrayCommand::Quit => TrayOutcome::Quit,
        }
    }

    fn toggle_pause(&mut self) -> TrayOutcome {
        self.engine.reset();
        self.idle_field_place = None;
        let (status, outcome) = match self.status {
            Status::Active => (Status::Paused, TrayOutcome::Paused),
            Status::Paused => {
                self.end_stops_until_request();
                (Status::Active, TrayOutcome::Resumed)
            }
        };
        self.status = status;
        outcome
    }
}

#[cfg(test)]
mod tests;
