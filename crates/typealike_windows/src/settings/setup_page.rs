//! The content of the setup window: the picture, the chapter name, the title and the body of the
//! step, the practice of Tab, the sections of the step as on a settings page, a footnote, and a
//! footer with the language menu or the progress, the status of the model download and the
//! buttons. The welcome step is a hero screen: the logo, a large title and the practice field, in
//! the middle of the window. The first opening of the setup while TypeAlike runs plays an intro of
//! 1.4 s. A new step slides in and its parts come in one after the other, unless the animation
//! effects of Windows are off. A key press or a click shows all the parts at once, and the key
//! then does its normal action. The window has a fixed size in the center of the main monitor, so
//! the content of each step fits in it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use typealike_core::key::{Key, Press};
use typealike_core::localization::UiLanguage;
use typealike_core::settings_window::view::{ControlId, SettingsInput};
use typealike_core::setup::{
    DownloadLine, DownloadState, Opening, Practice, PracticePhase, ReadyState, SetupStep, SetupView,
    StepProgress,
};
use windows_reactor::{
    AutomationHeadingLevel, Border, Button, ButtonStyle, CharacterEventInfo, Component, ComponentContext,
    ComponentTimer, ElementRef, EncodedImage, FocusEventInfo, FontIcon, FontWeight, Grid, GridLength,
    HorizontalAlignment, Image, InputModifiers, KeyEventInfo, KeyedView, PointerEventInfo, RoutedCallback,
    ScrollBarVisibility, ScrollViewer, StackPanel, TextAlignment, TextBlock, TextWrapping, ThemeBrush,
    Thickness, TooltipExt, VerticalAlignment, View, ViewContext, VirtualKey, WindowBackdrop, WindowVisuals,
    keyed,
};

use super::fixed_window::{Size, WindowPlace, fix_size};
use super::icons::{SetupPicture, setup_picture};
use super::layout::secondary_text;
use super::page::Renderer;
use super::typed_texts::TypedTexts;
use super::window_icon::show_app_icon;
use super::{RowMessage, on_row_message, setup_dropped, setup_opened};
use crate::system_theme::{Contrast, SystemTheme, are_animations_on};

const WINDOW_SIZE: Size = Size {
    width: 720,
    height: 720,
};
const PICTURE_SIZE: f64 = 56.0;
const GLYPH_SIZE: f64 = 48.0;
/// The picture of a step of a chapter, smaller, so the chapter name fits above the title.
const CHAPTER_PICTURE_SIZE: f64 = 40.0;
const CHAPTER_GLYPH_SIZE: f64 = GLYPH_SIZE * CHAPTER_PICTURE_SIZE / PICTURE_SIZE;
const TITLE_SIZE: f64 = 28.0;
const BODY_SIZE: f64 = 14.0;
const WELCOME_PICTURE_SIZE: f64 = 96.0;
/// The title large size of the type ramp of Fluent.
const WELCOME_TITLE_SIZE: f64 = 40.0;
/// The body large size of the type ramp of Fluent.
const WELCOME_BODY_SIZE: f64 = 18.0;
const WELCOME_TITLE_MARGIN: Thickness = Thickness::new(0.0, 24.0, 0.0, 8.0);
const WELCOME_PRACTICE_MARGIN: Thickness = Thickness::new(0.0, 24.0, 0.0, 0.0);
const BODY_OPACITY: f64 = 0.8;
const CONTENT_MAX_WIDTH: f64 = 560.0;
const CONTENT_MARGIN: Thickness = Thickness::new(40.0, 32.0, 40.0, 32.0);
const TITLE_MARGIN: Thickness = Thickness::new(0.0, 20.0, 0.0, 8.0);
const CAPTION_MARGIN: Thickness = Thickness::new(0.0, 12.0, 0.0, 0.0);
const TITLE_AFTER_CAPTION_MARGIN: Thickness = Thickness::new(0.0, 4.0, 0.0, 8.0);
const BLOCK_MARGIN: Thickness = Thickness::new(0.0, 16.0, 0.0, 0.0);
const SECTION_MARGIN: Thickness = Thickness::new(0.0, 12.0, 0.0, 0.0);
const CARD_GAP: f64 = 4.0;
const PRACTICE_WIDTH: f64 = 520.0;
/// Three lines of the text of the field and the padding of the card.
const PRACTICE_HEIGHT: f64 = 124.0;
const PRACTICE_PADDING: Thickness = Thickness::xy(24.0, 20.0);
const PRACTICE_RADIUS: f64 = 8.0;
const PRACTICE_TEXT_SIZE: f64 = 20.0;
const PRACTICE_COLUMN_GAP: f64 = 12.0;
const FOCUS_STROKE: f64 = 2.0;
const GHOST_OPACITY: f64 = 0.5;
const KEY_PADDING: Thickness = Thickness::xy(12.0, 4.0);
const KEY_RADIUS: f64 = 4.0;
const KEY_STROKE: f64 = 1.0;
const PRESSED_KEY_STROKE: f64 = 2.0;
const KEY_TEXT_SIZE: f64 = 14.0;
const KEY_PRESSED_SCALE: f64 = 0.92;
const KEY_ARRIVAL_SCALE: f64 = 0.85;
const KEY_IDLE_SCALE: f64 = 1.06;
const KEY_DOWN_TIME: Duration = Duration::from_millis(83);
const KEY_UP_TIME: Duration = Duration::from_millis(167);
const KEY_EXIT_TIME: Duration = Duration::from_millis(83);
/// The key cap stays down at least this long, so that a quick press shows.
const MIN_KEY_PRESS: Duration = Duration::from_millis(90);
/// The key cap goes up after this long without a key up, such as when the focus moved.
const KEY_PRESS_TIMEOUT: Duration = Duration::from_millis(400);
/// The check of the practice, in Segoe Fluent Icons and in Segoe MDL2 Assets.
const CHECK_GLYPH: &str = "\u{E930}";
const CHECK_SIZE: f64 = 28.0;
const CHECK_START_SCALE: f64 = 0.5;
const CHECK_SCALE_TIME: Duration = Duration::from_millis(250);
const CHECK_FADE_TIME: Duration = Duration::from_millis(167);
const SUGGESTION_FADE: Duration = Duration::from_millis(250);
const HINT_SIZE: f64 = 14.0;
const HINT_MARGIN: Thickness = Thickness::new(0.0, 12.0, 0.0, 0.0);
/// Two lines of the hint and the button below it, so that the field stays in place.
const HINT_BLOCK_HEIGHT: f64 = 76.0;
const HINT_EXIT_TIME: Duration = Duration::from_millis(167);
const LOGO_NOD_SCALE: f64 = 1.05;
const NOD_TIME: Duration = Duration::from_millis(167);
/// The idle hint plays after this long without a key, and once more after the second wait.
const IDLE_HINT_WAITS: [Duration; 2] = [Duration::from_secs(4), Duration::from_secs(14)];
const IDLE_GLOW_TIME: Duration = Duration::from_millis(600);
const IDLE_GLOWS: usize = 2;
/// When the last word of the start text starts to type itself in the intro, after the window
/// opens.
const INTRO_TYPING_WAIT: Duration = Duration::from_millis(560);
const TYPING_LETTER_WAIT: Duration = Duration::from_millis(60);
const SUGGESTION_WAIT: Duration = Duration::from_millis(200);
const STROKE: f64 = 1.0;
const FOOTER_PADDING: Thickness = Thickness::xy(24.0, 16.0);
const FOOTER_GAP: f64 = 8.0;
const LINE_GAP: f64 = 8.0;
const LINE_GLYPH_SIZE: f64 = 14.0;
const LINE_EXIT_TIME: Duration = Duration::from_millis(167);
const DOWNLOAD_GLYPH: &str = "\u{E896}";
const FINISHED_GLYPH: &str = "\u{E73E}";
const FAILED_GLYPH: &str = "\u{E7BA}";
const DOT_SIZE: f64 = 6.0;
const DOT_GAP: f64 = 10.0;
const PILL_WIDTH: f64 = 18.0;
const DOT_OPACITY: f64 = 0.35;
const SLIDE_DISTANCE: f64 = 40.0;
const SLIDE_TIME: Duration = Duration::from_millis(300);
const FADE_TIME: Duration = Duration::from_millis(200);
/// The wait before a new step slides in. The step must exist on the screen first, because WinUI
/// animates only a change of a shown element.
const ENTER_DELAY: Duration = Duration::from_millis(40);
const PART_GAP: Duration = Duration::from_millis(40);
const PART_TIME: Duration = Duration::from_millis(250);
const PART_RISE: f64 = 8.0;
/// The wait for the open animation of the window before the intro starts.
const INTRO_START: Duration = Duration::from_millis(150);
const INTRO_TITLE_WAIT: Duration = Duration::from_millis(110);
const INTRO_PART_GAP: Duration = Duration::from_millis(70);
/// The footer fades in last, and its fade ends the intro 1.4 s after the window opens.
const INTRO_FOOTER_WAIT: Duration = Duration::from_millis(700);
const INTRO_PART_TIME: Duration = Duration::from_millis(300);
const INTRO_RISE: f64 = 12.0;
const INTRO_LANDING_SCALE: f64 = 0.7;
const INTRO_LANDING_RISE: f64 = 16.0;
const INTRO_LANDING_TIME: Duration = Duration::from_millis(550);
const LANDING_SCALE: f64 = 0.8;
const LANDING_TIME: Duration = Duration::from_millis(333);
/// The time after a change of the step in which a press of a button does not count, so that a
/// double click on the next button goes one step and does not skip a step.
const TURN_TIME: Duration = Duration::from_millis(350);

/// What the setup page reacts to.
#[derive(Clone)]
pub(super) enum SetupMessage {
    /// The controller sends a new view.
    Show(Box<SetupView>),
    /// The controller asks to bring the window to the front.
    Activate,
    /// The controller closes the window.
    Close,
    /// High contrast went on or off.
    Contrast(Contrast),
    /// A control of a row did something.
    Row(RowMessage),
    /// The new step slides in.
    Enter,
    /// The next part of the step shows.
    RevealTick,
    /// The user pressed a key or clicked, so all the parts show at once.
    SkipIntro,
    /// The check of the last step lands, after the model became ready while the step showed.
    CheckLands,
    /// The arrival of the practice shows its next frame.
    PracticeTick,
    /// The practice field got the keyboard focus.
    FieldFocused,
    /// The practice field lost the keyboard focus.
    FieldUnfocused,
    /// Tab went down in the practice field while the field takes it.
    KeyCapDown,
    /// Tab went up in the practice field.
    KeyCapUp,
    /// The key cap goes up, after its shortest press or after its timeout.
    KeyCapRelease,
    /// The check of the finished practice lands.
    PracticeCheckLands,
    /// The logo nods after the practice: it grows, then shrinks back.
    LogoNod(LogoNod),
    /// The practice field takes the keyboard focus.
    FocusPractice,
    /// The default button takes the keyboard focus, after Escape in the practice field.
    FocusNext,
    /// The user waited, so the key cap glows twice to remind of Tab.
    IdleHint,
    /// A glow of the idle hint starts.
    IdleGlowStart,
    /// A glow of the idle hint ends.
    IdleGlowEnd,
    /// The time of a change of the step is over, and the buttons count again.
    Turned,
    /// The window got its fixed size, or the change of its frame failed.
    Fixed(windows::core::Result<()>),
    /// The window got the app icon, or the load of the icon failed.
    IconShown(windows::core::Result<()>),
}

impl From<RowMessage> for SetupMessage {
    fn from(message: RowMessage) -> Self {
        Self::Row(message)
    }
}

/// Whether the setup window animates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Motion {
    Animated,
    Still,
}

impl Motion {
    fn of_system() -> Self {
        if are_animations_on() {
            Self::Animated
        } else {
            Self::Still
        }
    }
}

/// Where the step that shows comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entrance {
    /// The next step, which slides in from the trailing edge.
    FromEnd,
    /// The step before, which slides in from the leading edge.
    FromStart,
    /// The step is in its place.
    Entered,
}

/// The entrance of the step of `new` after the step of `old`, or `None` for the same step.
fn entrance(old: Option<&SetupView>, new: &SetupView, motion: Motion) -> Option<Entrance> {
    match old {
        Some(old) if old.step == new.step => None,
        Some(old) if motion == Motion::Animated && new.step > old.step => Some(Entrance::FromEnd),
        Some(_) if motion == Motion::Animated => Some(Entrance::FromStart),
        Some(_) | None => Some(Entrance::Entered),
    }
}

/// The check of the last step when the model becomes ready while the step shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CheckLanding {
    /// The check is small and hidden for one render, because WinUI animates only a change of a
    /// shown element.
    Waiting,
    /// The check shows at its size.
    Landed,
}

/// Whether the check of `new` lands, because the model became ready while the last step showed.
fn lands_check(old: Option<&SetupView>, new: &SetupView, motion: Motion) -> bool {
    motion == Motion::Animated
        && new.ready == Some(ReadyState::Ready)
        && old.is_some_and(|old| old.step == new.step && old.ready != new.ready)
}

/// The step whose picture shows for `view`: the last step shows the picture of the model step
/// until the model is ready.
fn picture_step(view: &SetupView) -> SetupStep {
    match view.ready {
        Some(ReadyState::Downloading | ReadyState::ModelMissing) => SetupStep::Model,
        Some(ReadyState::Ready) | None => view.step,
    }
}

/// The pace of the entrance of the parts of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RevealTiming {
    /// The first opening of the setup while TypeAlike runs: slower, with a longer rise, and the
    /// footer as the last part.
    Intro,
    /// A change of the step.
    Step,
}

impl RevealTiming {
    /// The wait before the part at `index` of `count` parts shows, after the part before it. The
    /// last part of the intro is the footer.
    fn wait_before(self, index: usize, count: usize) -> Duration {
        match (self, index) {
            (Self::Step, 0) => ENTER_DELAY,
            (Self::Step, _) => PART_GAP,
            (Self::Intro, 0) => INTRO_START,
            (Self::Intro, 1) => INTRO_TITLE_WAIT,
            (Self::Intro, _) if index + 1 == count => INTRO_FOOTER_WAIT,
            (Self::Intro, _) => INTRO_PART_GAP,
        }
    }

    fn rise(self) -> f64 {
        match self {
            Self::Intro => INTRO_RISE,
            Self::Step => PART_RISE,
        }
    }

    /// The time of the fade and the rise of a part.
    fn part_time(self) -> Duration {
        match self {
            Self::Intro => INTRO_PART_TIME,
            Self::Step => PART_TIME,
        }
    }

    /// The size and the distance below its place from where a picture lands, and the time of
    /// the landing.
    fn landing(self) -> (f64, f64, Duration) {
        match self {
            Self::Intro => (INTRO_LANDING_SCALE, INTRO_LANDING_RISE, INTRO_LANDING_TIME),
            Self::Step => (LANDING_SCALE, 0.0, LANDING_TIME),
        }
    }
}

/// How many parts of a step show, in reading order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reveal {
    timing: RevealTiming,
    shown: usize,
}

impl Reveal {
    /// The start of an entrance: no part shows, unless the window does not animate.
    fn first(timing: RevealTiming, motion: Motion) -> Self {
        match motion {
            Motion::Animated => Self { timing, shown: 0 },
            Motion::Still => Self::all(timing),
        }
    }

    fn all(timing: RevealTiming) -> Self {
        Self {
            timing,
            shown: usize::MAX,
        }
    }

    /// How long to wait before the next of `count` parts shows, or `None` when all show.
    fn wait(self, count: usize) -> Option<Duration> {
        (self.shown < count).then(|| self.timing.wait_before(self.shown, count))
    }

    fn next(self) -> Self {
        Self {
            shown: self.shown.saturating_add(1),
            ..self
        }
    }

    fn shows(self, index: usize) -> bool {
        index < self.shown
    }
}

/// The nod of the logo when the user finishes the practice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LogoNod {
    /// The logo is at its size.
    Rest,
    /// The logo grows.
    Up,
    /// The logo shrinks back.
    Down,
}

/// What changed from the practice that the page showed to the new one, in the order of the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PracticeChange {
    /// A new practice: the first one of the page, one in a new language, or one after "Try
    /// again".
    Arrived,
    /// The user typed the whole suggestion.
    Finished,
    /// The suggestion hid after a letter that is not in it.
    Hidden,
    /// The suggestion came back after Backspace.
    Restored,
    /// The text got longer.
    Grew,
    /// The text got shorter.
    Shrank,
    /// Nothing that shows changed.
    Unchanged,
}

/// Whether the language of the UI changed since the practice before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LanguageChange {
    Kept,
    Changed,
}

/// The change from `old`, the practice that the page showed, to `new`. A new language of the UI
/// gives a new practice.
fn practice_change(old: Option<&Practice>, new: &Practice, language: LanguageChange) -> PracticeChange {
    let Some(old) = old else {
        return PracticeChange::Arrived;
    };
    let is_again = old.phase == PracticePhase::Done && new.phase == PracticePhase::Start;
    if language == LanguageChange::Changed || is_again {
        return PracticeChange::Arrived;
    }
    if old.phase != PracticePhase::Done && new.phase == PracticePhase::Done {
        return PracticeChange::Finished;
    }
    match (&old.suggestion, &new.suggestion) {
        (Some(_), None) => return PracticeChange::Hidden,
        (None, Some(_)) => return PracticeChange::Restored,
        _ => {}
    }
    let (old_letters, new_letters) = (old.text.chars().count(), new.text.chars().count());
    if new_letters > old_letters && new.text.starts_with(&old.text) {
        PracticeChange::Grew
    } else if new_letters < old_letters {
        PracticeChange::Shrank
    } else {
        PracticeChange::Unchanged
    }
}

/// Where a key down in the practice field goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PracticeRoute {
    /// To core, as this key. The field handles it, so the focus stays.
    Send(Key),
    /// The default button takes the press.
    PressNext,
    /// The default button takes the focus.
    FocusNext,
    /// WinUI handles the key: Tab and Shift+Tab move the focus, and a character comes as a
    /// character event.
    Pass,
}

/// Where Tab without modifiers goes from the practice field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabTarget {
    /// To core, which types the next word of the suggestion.
    Practice,
    /// WinUI moves the focus to the next control.
    NextControl,
}

impl TabTarget {
    /// Where Tab goes for `practice`: to the practice exactly while a suggestion shows.
    fn of(practice: &Practice) -> Self {
        if practice.takes_tab {
            Self::Practice
        } else {
            Self::NextControl
        }
    }
}

/// Where a key down of `key`, with `modifiers`, goes in the practice field while Tab goes to
/// `tab`.
fn practice_route(key: VirtualKey, modifiers: InputModifiers, tab: TabTarget) -> PracticeRoute {
    let is_plain = modifiers == InputModifiers::NONE;
    let is_shortcut = modifiers.contains(InputModifiers::CONTROL) || modifiers.contains(InputModifiers::ALT);
    match key {
        VirtualKey::TAB if is_plain && tab == TabTarget::Practice => PracticeRoute::Send(Key::Tab),
        VirtualKey::ENTER if !is_shortcut => PracticeRoute::PressNext,
        VirtualKey::ESCAPE => PracticeRoute::FocusNext,
        VirtualKey::BACK if !is_shortcut => PracticeRoute::Send(Key::Backspace),
        _ => PracticeRoute::Pass,
    }
}

/// The key of a character that the practice field received, or `None` for a part of a character
/// that takes two UTF-16 units. Core drops the control characters, such as Tab and Backspace.
fn typed_key(unit: u16) -> Option<Key> {
    char::from_u32(u32::from(unit)).map(Key::Char)
}

/// How the practice arrives: the last word of its start text types itself, then the suggestion and
/// the key cap show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PracticeArrival {
    /// This many letters of the last word of the start text show, and the suggestion and the key
    /// cap wait. The intro starts with none.
    Typing(usize),
    /// The text shows, and the suggestion and the key cap fade in at the next frame.
    Revealing,
    /// The whole practice shows.
    Shown,
}

impl PracticeArrival {
    /// The first frame of an arrival: the intro types the last word, a later arrival only fades
    /// in the suggestion, and a still window shows all at once.
    fn first(opening: Opening, motion: Motion) -> Self {
        match (opening, motion) {
            (_, Motion::Still) => Self::Shown,
            (Opening::Intro, Motion::Animated) => Self::Typing(0),
            (Opening::Plain, Motion::Animated) => Self::Revealing,
        }
    }

    /// How long this frame shows before the next frame, for a last word of `letters` letters, or
    /// `None` for the last frame.
    fn wait(self, letters: usize) -> Option<Duration> {
        match self {
            Self::Typing(0) => Some(INTRO_TYPING_WAIT),
            Self::Typing(shown) if shown < letters => Some(TYPING_LETTER_WAIT),
            Self::Typing(_) => Some(SUGGESTION_WAIT),
            Self::Revealing => Some(ENTER_DELAY),
            Self::Shown => None,
        }
    }

    /// The frame after this one, for a last word of `letters` letters.
    fn next(self, letters: usize) -> Self {
        match self {
            Self::Typing(shown) if shown < letters => Self::Typing(shown + 1),
            Self::Typing(_) | Self::Revealing | Self::Shown => Self::Shown,
        }
    }

    /// How many letters at the end of the start text still wait to type themselves, for a last
    /// word of `letters` letters.
    fn hidden_letters(self, letters: usize) -> usize {
        match self {
            Self::Typing(shown) => letters.saturating_sub(shown),
            Self::Revealing | Self::Shown => 0,
        }
    }
}

/// The number of letters of the last word of `text`.
fn last_word_letters(text: &str) -> usize {
    text.rsplit(char::is_whitespace)
        .next()
        .map_or(0, |word| word.chars().count())
}

/// How long the key cap stays down after the key up, when the key went down `pressed_for` ago.
fn key_release_delay(pressed_for: Duration) -> Duration {
    MIN_KEY_PRESS.saturating_sub(pressed_for)
}

/// The time without a key after which the idle hint plays when it `played` before, or `None` when
/// it played twice.
fn idle_hint_wait(played: usize) -> Option<Duration> {
    IDLE_HINT_WAITS.get(played).copied()
}

/// The key of the content of `step`, so that each step gets a new scroll viewer that starts at
/// its top.
fn step_key(step: SetupStep) -> String {
    format!("{step:?}")
}

/// The number of parts of `view` that show one after the other: the picture, the chapter name,
/// the title, the body, the practice, the sections and the footnote, when the step has them.
fn part_count(view: &SetupView) -> usize {
    [
        true,
        view.chapter.is_some(),
        true,
        view.body.is_some(),
        view.practice.is_some(),
        !view.sections.is_empty(),
        view.footnote.is_some(),
    ]
    .into_iter()
    .filter(|&has_part| has_part)
    .count()
}

/// The content of the setup window.
pub(super) struct SetupPage {
    view: Option<SetupView>,
    place: WindowPlace,
    /// The text that the user typed in each field, as on a settings page.
    typed: TypedTexts,
    /// No row of the setup shows an app, so this stays empty.
    app_icons: HashMap<String, Option<EncodedImage>>,
    contrast: Contrast,
    motion: Motion,
    entrance: Entrance,
    reveal: Reveal,
    check: CheckLanding,
    entrance_timer: Option<ComponentTimer>,
    reveal_timer: Option<ComponentTimer>,
    check_timer: Option<ComponentTimer>,
    /// Runs while the step changes. Until it ends, the presses of buttons do not count.
    turn_timer: Option<ComponentTimer>,
    practice: PracticeState,
}

/// The state of the practice that the page keeps between renders: the frame of its arrival, the
/// key cap, the check, the idle hint and the focus.
struct PracticeState {
    arrival: PracticeArrival,
    arrival_timer: Option<ComponentTimer>,
    field: ElementRef<Border>,
    next: ElementRef<Button>,
    is_focused: bool,
    key_down_at: Option<Instant>,
    key_timer: Option<ComponentTimer>,
    check: CheckLanding,
    check_timer: Option<ComponentTimer>,
    nod: LogoNod,
    nod_timer: Option<ComponentTimer>,
    focus_timer: Option<ComponentTimer>,
    idle_played: usize,
    glows_left: usize,
    is_glowing: bool,
    idle_timer: Option<ComponentTimer>,
    /// The practice that the page showed last, in the language of its texts. It stays while
    /// another step shows, so a step back shows the same practice without a new arrival.
    shown: Option<(Practice, UiLanguage)>,
}

impl PracticeState {
    fn new() -> Self {
        Self {
            arrival: PracticeArrival::Shown,
            arrival_timer: None,
            field: ElementRef::new(),
            next: ElementRef::new(),
            is_focused: false,
            key_down_at: None,
            key_timer: None,
            check: CheckLanding::Landed,
            check_timer: None,
            nod: LogoNod::Rest,
            nod_timer: None,
            focus_timer: None,
            idle_played: 0,
            glows_left: 0,
            is_glowing: false,
            idle_timer: None,
            shown: None,
        }
    }
}

impl SetupPage {
    fn show(&mut self, view: SetupView, context: &ComponentContext<Self>) {
        let is_first_view = self.view.is_none();
        let is_new_step = self.view.as_ref().is_none_or(|old| old.step != view.step);
        if is_new_step {
            self.motion = Motion::of_system();
        }
        if is_new_step && self.view.is_some() {
            self.turn_timer = Some(context.set_timeout(TURN_TIME, SetupMessage::Turned));
        }
        if let Some(next) = entrance(self.view.as_ref(), &view, self.motion) {
            self.entrance = next;
            self.entrance_timer =
                (next != Entrance::Entered).then(|| context.set_timeout(ENTER_DELAY, SetupMessage::Enter));
        }
        if lands_check(self.view.as_ref(), &view, self.motion) {
            self.check = CheckLanding::Waiting;
            self.check_timer = Some(context.set_timeout(ENTER_DELAY, SetupMessage::CheckLands));
        }
        let opening = view.opening;
        let language = view.language;
        let practice = view.practice.clone();
        self.typed.on_view(&view.sections);
        self.view = Some(view);
        if is_new_step {
            self.reveal = match (is_first_view, opening) {
                (true, Opening::Intro) => Reveal::first(RevealTiming::Intro, self.motion),
                (true, Opening::Plain) => Reveal::all(RevealTiming::Step),
                (false, _) => Reveal::first(RevealTiming::Step, self.motion),
            };
            self.schedule_reveal(context);
        }
        let Some(practice) = practice else {
            self.practice.idle_timer = None;
            return;
        };
        let old = self.practice.shown.take();
        let language_change = match &old {
            Some((_, old_language)) if *old_language != language => LanguageChange::Changed,
            _ => LanguageChange::Kept,
        };
        let old = old.map(|(old, _)| old);
        let change = practice_change(old.as_ref(), &practice, language_change);
        let arrival = if is_first_view { opening } else { Opening::Plain };
        self.on_practice_change(&change, old.as_ref(), arrival, context);
        if is_new_step {
            self.practice.focus_timer = Some(context.set_timeout(ENTER_DELAY, SetupMessage::FocusPractice));
            self.restart_idle(context);
        }
        self.practice.shown = Some((practice, language));
    }

    /// Starts the effects of `change`, from the practice `old` to the practice of the view. A new
    /// practice comes in as `arrival` says.
    fn on_practice_change(
        &mut self,
        change: &PracticeChange,
        old: Option<&Practice>,
        arrival: Opening,
        context: &ComponentContext<Self>,
    ) {
        match change {
            PracticeChange::Unchanged => return,
            PracticeChange::Arrived => {
                self.practice.check = CheckLanding::Landed;
                self.practice.idle_played = 0;
                self.practice.arrival = PracticeArrival::first(arrival, self.motion);
                self.schedule_practice_arrival(self.practice_letters(), context);
                if old.is_some_and(|old| old.phase == PracticePhase::Done) {
                    self.practice.focus_timer =
                        Some(context.set_timeout(ENTER_DELAY, SetupMessage::FocusPractice));
                }
            }
            PracticeChange::Finished if self.motion == Motion::Animated => {
                self.practice.key_down_at = None;
                self.practice.check = CheckLanding::Waiting;
                self.practice.check_timer =
                    Some(context.set_timeout(ENTER_DELAY, SetupMessage::PracticeCheckLands));
                self.practice.nod = LogoNod::Up;
                self.practice.nod_timer =
                    Some(context.set_timeout(NOD_TIME, SetupMessage::LogoNod(LogoNod::Down)));
            }
            PracticeChange::Finished | PracticeChange::Hidden => self.practice.key_down_at = None,
            PracticeChange::Restored | PracticeChange::Grew | PracticeChange::Shrank => {}
        }
        self.restart_idle(context);
    }

    fn schedule_practice_arrival(&mut self, letters: usize, context: &ComponentContext<Self>) {
        self.practice.arrival_timer = self
            .practice
            .arrival
            .wait(letters)
            .map(|wait| context.set_timeout(wait, SetupMessage::PracticeTick));
    }

    /// Starts the wait of the idle hint again, while a suggestion shows.
    fn restart_idle(&mut self, context: &ComponentContext<Self>) {
        self.practice.is_glowing = false;
        self.practice.idle_timer = self
            .takes_tab()
            .then(|| idle_hint_wait(self.practice.idle_played))
            .flatten()
            .map(|wait| context.set_timeout(wait, SetupMessage::IdleHint));
    }

    fn practice_letters(&self) -> usize {
        self.view
            .as_ref()
            .and_then(|view| view.practice.as_ref())
            .map_or(0, |practice| last_word_letters(&practice.text))
    }

    fn takes_tab(&self) -> bool {
        self.view
            .as_ref()
            .and_then(|view| view.practice.as_ref())
            .is_some_and(|practice| practice.takes_tab)
    }

    /// Handles a message of the practice field, its key cap or its idle hint.
    fn on_practice_message(&mut self, message: &SetupMessage, context: &ComponentContext<Self>) {
        match message {
            SetupMessage::PracticeTick => {
                let letters = self.practice_letters();
                self.practice.arrival = self.practice.arrival.next(letters);
                self.schedule_practice_arrival(letters, context);
            }
            SetupMessage::FieldFocused => self.practice.is_focused = true,
            SetupMessage::FieldUnfocused => {
                self.practice.is_focused = false;
                self.release_key_cap();
            }
            SetupMessage::KeyCapDown => {
                self.practice.key_down_at.get_or_insert_with(Instant::now);
                self.practice.key_timer =
                    Some(context.set_timeout(KEY_PRESS_TIMEOUT, SetupMessage::KeyCapRelease));
            }
            SetupMessage::KeyCapUp => {
                let Some(pressed_at) = self.practice.key_down_at else {
                    return;
                };
                let delay = key_release_delay(pressed_at.elapsed());
                if delay.is_zero() {
                    self.release_key_cap();
                } else {
                    self.practice.key_timer = Some(context.set_timeout(delay, SetupMessage::KeyCapRelease));
                }
            }
            SetupMessage::KeyCapRelease => self.release_key_cap(),
            SetupMessage::PracticeCheckLands => {
                self.practice.check = CheckLanding::Landed;
                self.practice.check_timer = None;
            }
            &SetupMessage::LogoNod(nod) => {
                self.practice.nod = nod;
                self.practice.nod_timer = (nod == LogoNod::Down)
                    .then(|| context.set_timeout(NOD_TIME, SetupMessage::LogoNod(LogoNod::Rest)));
            }
            SetupMessage::FocusPractice => {
                self.practice.focus_timer = None;
                if !self.practice.field.request_focus() {
                    tracing::warn!("the practice field could not take the focus");
                }
            }
            SetupMessage::FocusNext => {
                if !self.practice.next.request_focus() {
                    tracing::warn!("the default button could not take the focus");
                }
            }
            SetupMessage::IdleHint => {
                self.practice.idle_played += 1;
                self.practice.glows_left = IDLE_GLOWS;
                self.on_practice_message(&SetupMessage::IdleGlowStart, context);
            }
            SetupMessage::IdleGlowStart => {
                self.practice.is_glowing = true;
                self.practice.idle_timer =
                    Some(context.set_timeout(IDLE_GLOW_TIME, SetupMessage::IdleGlowEnd));
            }
            SetupMessage::IdleGlowEnd => {
                self.practice.is_glowing = false;
                self.practice.glows_left = self.practice.glows_left.saturating_sub(1);
                self.practice.idle_timer = if self.practice.glows_left > 0 {
                    Some(context.set_timeout(IDLE_GLOW_TIME, SetupMessage::IdleGlowStart))
                } else {
                    idle_hint_wait(self.practice.idle_played)
                        .map(|wait| context.set_timeout(wait, SetupMessage::IdleHint))
                };
            }
            _ => {}
        }
    }

    fn release_key_cap(&mut self) {
        self.practice.key_down_at = None;
        self.practice.key_timer = None;
    }

    /// The number of parts that the entrance shows one after the other. The intro shows the
    /// footer last.
    fn reveal_count(&self) -> usize {
        let parts = self.view.as_ref().map_or(0, part_count);
        match self.reveal.timing {
            RevealTiming::Intro => parts + 1,
            RevealTiming::Step => parts,
        }
    }

    fn schedule_reveal(&mut self, context: &ComponentContext<Self>) {
        self.reveal_timer = self
            .reveal
            .wait(self.reveal_count())
            .map(|wait| context.set_timeout(wait, SetupMessage::RevealTick));
    }

    /// `content`, the part of `view` at `index`, which fades in and rises to its place when the
    /// entrance reaches it. The picture of the intro, and the check of the last step when the model
    /// is ready, grow from a smaller size instead. The picture of the intro also rises.
    fn part(&self, index: usize, content: View, view: &SetupView) -> Border {
        let timing = self.reveal.timing;
        let is_picture = index == 0;
        let is_shown = self.reveal.shows(index) && !(is_picture && self.check == CheckLanding::Waiting);
        let lands = is_picture && (timing == RevealTiming::Intro || view.ready == Some(ReadyState::Ready));
        let (landing_scale, landing_rise, landing_time) = timing.landing();
        let part = Border::new()
            .opacity(if is_shown { 1.0 } else { 0.0 })
            .content(content);
        let part = match (lands, is_shown) {
            (true, true) => part
                .horizontal_alignment(picture_alignment(view.step))
                .scale(1.0)
                .translation(0.0, 0.0),
            (true, false) => part
                .horizontal_alignment(picture_alignment(view.step))
                .scale(landing_scale)
                .translation(0.0, landing_rise),
            (false, true) => part.translation(0.0, 0.0),
            (false, false) => part.translation(0.0, timing.rise()),
        };
        let move_time = if lands { landing_time } else { timing.part_time() };
        match self.motion {
            Motion::Animated => part
                .opacity_transition(timing.part_time())
                .translation_transition(move_time)
                .scale_transition(landing_time),
            Motion::Still => part,
        }
    }

    /// The scrolling content of the step, which slides in from where its entrance says. The welcome
    /// step has larger texts in the center, in the middle of the window.
    fn step(&self, renderer: &Renderer<'_, '_, Self>, view: &SetupView) -> View {
        let is_welcome = view.step == SetupStep::Welcome;
        let title_margin = match (&view.chapter, is_welcome) {
            (Some(_), _) => TITLE_AFTER_CAPTION_MARGIN,
            (None, true) => WELCOME_TITLE_MARGIN,
            (None, false) => TITLE_MARGIN,
        };
        let (title_size, body_size, text_alignment, practice_margin) = if is_welcome {
            (
                WELCOME_TITLE_SIZE,
                WELCOME_BODY_SIZE,
                TextAlignment::Center,
                WELCOME_PRACTICE_MARGIN,
            )
        } else {
            (TITLE_SIZE, BODY_SIZE, TextAlignment::Left, BLOCK_MARGIN)
        };
        let title = TextBlock::new()
            .text(&view.title)
            .font_size(title_size)
            .font_weight(FontWeight::SEMI_BOLD)
            .text_alignment(text_alignment)
            .text_wrapping(TextWrapping::Wrap)
            .automation_heading_level(AutomationHeadingLevel::Level1)
            .margin(title_margin);
        let caption = view
            .chapter
            .as_ref()
            .map(|chapter| ("caption", secondary_text(chapter).margin(CAPTION_MARGIN).into()));
        let body = view.body.as_ref().map(|body| {
            let body = TextBlock::new()
                .text(body)
                .font_size(body_size)
                .opacity(BODY_OPACITY)
                .text_alignment(text_alignment)
                .text_wrapping(TextWrapping::Wrap);
            ("body", body.into())
        });
        let practice = view.practice.as_ref().map(|practice| {
            let practice = Border::new().margin(practice_margin).content(self.practice_view(
                renderer,
                practice,
                &view.next.id,
            ));
            ("practice", practice.into())
        });
        let sections = (!view.sections.is_empty()).then(|| {
            let sections = StackPanel::new().spacing(CARD_GAP).keyed_children(
                view.sections
                    .iter()
                    .enumerate()
                    .flat_map(|(index, section)| spaced_section(renderer, index, section)),
            );
            ("sections", sections.into())
        });
        let footnote = view
            .footnote
            .as_ref()
            .map(|footnote| ("footnote", secondary_text(footnote).margin(BLOCK_MARGIN).into()));
        let parts: Vec<(&str, View)> = [
            Some(("picture", self.picture(view))),
            caption,
            Some(("title", title.into())),
        ]
        .into_iter()
        .chain([body, practice, sections, footnote])
        .flatten()
        .collect();
        let column = StackPanel::new()
            .spacing(CARD_GAP)
            .max_width(CONTENT_MAX_WIDTH)
            .keyed_children(
                parts
                    .into_iter()
                    .enumerate()
                    .map(|(index, (key, part))| keyed(key, self.part(index, part, view))),
            );
        let content = Border::new().padding(CONTENT_MARGIN).content(column);
        let content = if is_welcome {
            content.vertical_alignment(VerticalAlignment::Center)
        } else {
            content
        };
        let scroll = ScrollViewer::new()
            .horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled)
            .content(content);
        let offset = match self.entrance {
            Entrance::FromEnd => SLIDE_DISTANCE,
            Entrance::FromStart => -SLIDE_DISTANCE,
            Entrance::Entered => 0.0,
        };
        let slide = Border::new().translation(offset, 0.0).content(scroll);
        match self.motion {
            Motion::Animated => slide
                .translation_transition(SLIDE_TIME)
                .exit_fade(FADE_TIME)
                .into(),
            Motion::Still => slide.into(),
        }
    }

    /// The picture of the step for the contrast of the window. The picture of a step of a chapter
    /// is smaller, so the chapter name fits above the title. The logo of the welcome step is the
    /// largest, and it nods when the user finishes the practice.
    fn picture(&self, view: &SetupView) -> View {
        let picture = self.plain_picture(view);
        if view.step != SetupStep::Welcome {
            return picture;
        }
        let scale = if self.practice.nod == LogoNod::Up {
            LOGO_NOD_SCALE
        } else {
            1.0
        };
        let nodding = Border::new()
            .horizontal_alignment(HorizontalAlignment::Center)
            .scale(scale)
            .content(picture);
        match self.motion {
            Motion::Animated => nodding.scale_transition(NOD_TIME).into(),
            Motion::Still => nodding.into(),
        }
    }

    fn plain_picture(&self, view: &SetupView) -> View {
        let (picture_size, glyph_size) = match (&view.chapter, view.step) {
            (Some(_), _) => (CHAPTER_PICTURE_SIZE, CHAPTER_GLYPH_SIZE),
            (None, SetupStep::Welcome) => (WELCOME_PICTURE_SIZE, GLYPH_SIZE),
            (None, _) => (PICTURE_SIZE, GLYPH_SIZE),
        };
        let alignment = picture_alignment(view.step);
        match setup_picture(picture_step(view), self.contrast) {
            SetupPicture::Bitmap(bitmap) => Image::new()
                .source_data(EncodedImage::from_static(bitmap))
                .width(picture_size)
                .height(picture_size)
                .horizontal_alignment(alignment)
                .into(),
            SetupPicture::Glyph(glyph) => FontIcon::new()
                .glyph(glyph)
                .font_size(glyph_size)
                .horizontal_alignment(alignment)
                .into(),
        }
    }

    /// The practice of Tab: a field with the start text, the suggestion after it in gray and the
    /// key cap, then the hint and the button that starts the practice again. The gray suggestion is
    /// the whole text at half opacity under the typed text, so the typed text covers its own part.
    /// The field takes each key: Tab while a suggestion shows, Backspace and the typed characters
    /// go to core, Return presses the button `next`, and Escape moves the focus to it.
    fn practice_view(
        &self,
        renderer: &Renderer<'_, '_, Self>,
        practice: &Practice,
        next: &ControlId,
    ) -> View {
        let card = Border::new()
            .width(PRACTICE_WIDTH)
            .height(PRACTICE_HEIGHT)
            .horizontal_alignment(HorizontalAlignment::Center)
            .background(ThemeBrush::CardBackground)
            .border_brush(if self.practice.is_focused {
                ThemeBrush::Accent
            } else {
                ThemeBrush::CardStroke
            })
            .border_thickness(if self.practice.is_focused {
                FOCUS_STROKE
            } else {
                STROKE
            })
            .corner_radius(PRACTICE_RADIUS)
            .padding(PRACTICE_PADDING)
            .is_tab_stop(true)
            .element_ref(&self.practice.field)
            .automation_name(&practice.label)
            .on_got_focus(
                renderer
                    .context
                    .callback(|_: FocusEventInfo| SetupMessage::FieldFocused),
            )
            .on_lost_focus(
                renderer
                    .context
                    .callback(|_: FocusEventInfo| SetupMessage::FieldUnfocused),
            )
            .on_preview_key_down(practice_keys(renderer, practice, next))
            .on_key_up(key_cap_release(renderer))
            .on_character_received(practice_characters(renderer, &practice.id))
            .content(
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .column_spacing(PRACTICE_COLUMN_GAP)
                    .keyed_children(
                        [keyed("text", self.practice_text(practice))]
                            .into_iter()
                            .chain(self.key_column(practice)),
                    ),
            );
        let hint = TextBlock::new()
            .text(&practice.hint)
            .font_size(HINT_SIZE)
            .opacity(BODY_OPACITY)
            .text_alignment(TextAlignment::Center)
            .text_wrapping(TextWrapping::Wrap)
            .exit_fade(HINT_EXIT_TIME);
        let again = practice.try_again.as_ref().map(|button| {
            keyed(
                "again",
                Border::new()
                    .horizontal_alignment(HorizontalAlignment::Center)
                    .content(renderer.link(button)),
            )
        });
        let hint_block = StackPanel::new()
            .margin(HINT_MARGIN)
            .height(HINT_BLOCK_HEIGHT)
            .keyed_children(
                [keyed(
                    "hint",
                    Grid::new().keyed_children([keyed(practice.hint.clone(), hint)]),
                )]
                .into_iter()
                .chain(again),
            );
        StackPanel::new()
            .keyed_children([keyed("card", card), keyed("hint block", hint_block)])
            .into()
    }

    /// The text of the field: the typed text over the gray suggestion. The last word of the start
    /// text types itself in the intro.
    fn practice_text(&self, practice: &Practice) -> Grid {
        let hidden = self
            .practice
            .arrival
            .hidden_letters(last_word_letters(&practice.text));
        let typed: String = practice
            .text
            .chars()
            .take(practice.text.chars().count().saturating_sub(hidden))
            .collect();
        let shows_suggestion =
            practice.suggestion.is_some() && self.practice.arrival == PracticeArrival::Shown;
        let whole = format!(
            "{}{}",
            practice.text,
            practice.suggestion.as_deref().unwrap_or_default()
        );
        let gray = Border::new()
            .opacity(if shows_suggestion { GHOST_OPACITY } else { 0.0 })
            .content(practice_text_block(&whole));
        let gray = match self.motion {
            Motion::Animated => gray.opacity_transition(SUGGESTION_FADE),
            Motion::Still => gray,
        };
        Grid::new()
            .grid_column(0)
            .vertical_alignment(VerticalAlignment::Top)
            .children((gray, practice_text_block(&typed)))
    }

    /// The key cap while a suggestion shows, or the check after the user finished the practice.
    /// The key cap goes down with the real key, and lights up for the idle hint.
    fn key_column(&self, practice: &Practice) -> Option<KeyedView> {
        if practice.phase == PracticePhase::Done {
            let is_landed = self.practice.check == CheckLanding::Landed;
            let check = Border::new()
                .grid_column(1)
                .vertical_alignment(VerticalAlignment::Center)
                .opacity(if is_landed { 1.0 } else { 0.0 })
                .scale(if is_landed { 1.0 } else { CHECK_START_SCALE })
                .content(
                    FontIcon::new()
                        .glyph(CHECK_GLYPH)
                        .font_size(CHECK_SIZE)
                        .foreground(ThemeBrush::Accent),
                );
            let check = match self.motion {
                Motion::Animated => check
                    .scale_transition(CHECK_SCALE_TIME)
                    .opacity_transition(CHECK_FADE_TIME),
                Motion::Still => check,
            };
            return Some(keyed("check", check));
        }
        practice.suggestion.as_ref()?;
        let is_down = self.practice.key_down_at.is_some();
        let is_lit = is_down || self.practice.is_glowing;
        let is_shown = self.practice.arrival == PracticeArrival::Shown;
        let scale = match (is_shown, is_down, self.practice.is_glowing) {
            (false, ..) => KEY_ARRIVAL_SCALE,
            (true, true, _) => KEY_PRESSED_SCALE,
            (true, false, true) => KEY_IDLE_SCALE,
            (true, false, false) => 1.0,
        };
        let key = Border::new()
            .grid_column(1)
            .vertical_alignment(VerticalAlignment::Center)
            .background(ThemeBrush::CardBackground)
            .border_brush(if is_lit {
                ThemeBrush::Accent
            } else {
                ThemeBrush::CardStroke
            })
            .border_thickness(if is_lit { PRESSED_KEY_STROKE } else { KEY_STROKE })
            .corner_radius(KEY_RADIUS)
            .padding(KEY_PADDING)
            .opacity(if is_shown { 1.0 } else { 0.0 })
            .scale(scale)
            .content(
                TextBlock::new()
                    .text(&practice.key)
                    .font_size(KEY_TEXT_SIZE)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(if is_down {
                        ThemeBrush::AccentText
                    } else {
                        ThemeBrush::PrimaryText
                    }),
            );
        let key = match self.motion {
            Motion::Animated => key
                .scale_transition(if is_down { KEY_DOWN_TIME } else { KEY_UP_TIME })
                .opacity_transition(SUGGESTION_FADE)
                .exit_fade(KEY_EXIT_TIME),
            Motion::Still => key,
        };
        Some(keyed("key", key))
    }

    /// The bar at the bottom: the language menu or the progress, the status of the model download,
    /// then the back and the next buttons. A step without progress shows no dots. The tooltip of
    /// the language menu is its description. The intro shows the bar last, and its controls work
    /// while it is hidden.
    fn footer(&self, renderer: &Renderer<'_, '_, Self>, view: &SetupView) -> View {
        let back = view.back.as_ref().map(|back| {
            keyed(
                "back",
                Border::new()
                    .grid_column(2)
                    .content(renderer.button(back, ButtonStyle::Default)),
            )
        });
        let next = keyed(
            "next",
            Border::new().grid_column(3).content(
                renderer
                    .button_control(&view.next, ButtonStyle::Accent)
                    .element_ref(&self.practice.next),
            ),
        );
        let progress = view
            .progress
            .as_ref()
            .map(|progress| keyed("progress", self.progress(progress).grid_column(0)));
        let language = view.language_menu.as_ref().map(|menu| {
            let control = renderer
                .picker_menu(&menu.id, &menu.choices, menu.selected)
                .is_enabled(menu.is_enabled)
                .automation_name(&menu.label)
                .tooltip(&menu.description);
            keyed(
                "language",
                Border::new()
                    .grid_column(0)
                    .vertical_alignment(VerticalAlignment::Center)
                    .content(control),
            )
        });
        let line = view
            .download
            .as_ref()
            .map(|line| keyed(line_key(line.state), download_line(line).grid_column(1)));
        let bar = Grid::new()
            .columns([
                GridLength::Auto,
                GridLength::STAR,
                GridLength::Auto,
                GridLength::Auto,
            ])
            .column_spacing(FOOTER_GAP)
            .keyed_children(
                progress
                    .into_iter()
                    .chain(language)
                    .chain(line)
                    .chain(back)
                    .chain([next]),
            );
        let is_shown = self.reveal.timing == RevealTiming::Step || self.reveal.shows(part_count(view));
        let footer = Border::new()
            .background(ThemeBrush::CardBackground)
            .border_brush(ThemeBrush::CardStroke)
            .border_thickness(Thickness::new(0.0, STROKE, 0.0, 0.0))
            .padding(FOOTER_PADDING)
            .opacity(if is_shown { 1.0 } else { 0.0 })
            .content(bar);
        match self.motion {
            Motion::Animated => footer.opacity_transition(self.reveal.timing.part_time()).into(),
            Motion::Still => footer.into(),
        }
    }
}

/// Where the picture of `step` stands: in the center on the welcome step, at the leading edge on
/// the other steps.
fn picture_alignment(step: SetupStep) -> HorizontalAlignment {
    match step {
        SetupStep::Welcome => HorizontalAlignment::Center,
        _ => HorizontalAlignment::Left,
    }
}

fn is_press(message: &RowMessage) -> bool {
    matches!(message, RowMessage::Input(SettingsInput::Pressed(_)))
}

/// The key of the download line in `state`. A new state makes a new line, so the old one fades out.
fn line_key(state: DownloadState) -> &'static str {
    match state {
        DownloadState::Running(_) => "line-running",
        DownloadState::Finished => "line-finished",
        DownloadState::Failed => "line-failed",
    }
}

/// The status of the model download: a symbol and the text of core, which tells the state, so the
/// symbol has no name for screen readers. A failure shows in the critical color.
fn download_line(line: &DownloadLine) -> Border {
    let glyph = match line.state {
        DownloadState::Running(_) => DOWNLOAD_GLYPH,
        DownloadState::Finished => FINISHED_GLYPH,
        DownloadState::Failed => FAILED_GLYPH,
    };
    let icon = FontIcon::new()
        .glyph(glyph)
        .font_size(LINE_GLYPH_SIZE)
        .grid_column(0)
        .vertical_alignment(VerticalAlignment::Center);
    let text = secondary_text(&line.text)
        .grid_column(1)
        .vertical_alignment(VerticalAlignment::Center);
    let (icon, text) = match line.state {
        DownloadState::Failed => (
            icon.foreground(ThemeBrush::SystemCritical),
            text.foreground(ThemeBrush::SystemCritical).opacity(1.0),
        ),
        DownloadState::Running(_) | DownloadState::Finished => (icon, text),
    };
    Border::new()
        .vertical_alignment(VerticalAlignment::Center)
        .exit_fade(LINE_EXIT_TIME)
        .content(
            Grid::new()
                .columns([GridLength::Auto, GridLength::STAR])
                .column_spacing(LINE_GAP)
                .children((icon, text)),
        )
}

impl SetupPage {
    /// A gray dot for each step, and an accent pill over the dot of the step that shows. The dots
    /// after that step move away by the width that the pill adds, so the gaps between the dots
    /// stay the same. When the step changes, the pill and the dots slide to their new places,
    /// unless the animation effects are off.
    fn progress(&self, progress: &StepProgress) -> Border {
        let shown = progress.number;
        let dots = (1..=progress.count).map(|number| {
            keyed(
                number,
                self.slide(
                    Border::new()
                        .width(DOT_SIZE)
                        .background(ThemeBrush::PrimaryText)
                        .opacity(DOT_OPACITY)
                        .translation(slot_offset(number, shown), 0.0),
                ),
            )
        });
        let pill = keyed(
            "pill",
            self.slide(
                Border::new()
                    .width(PILL_WIDTH)
                    .background(ThemeBrush::Accent)
                    .translation(slot_offset(shown, shown), 0.0),
            ),
        );
        Border::new()
            .width(progress_width(progress.count))
            .vertical_alignment(VerticalAlignment::Center)
            .automation_name(&progress.text)
            .content(Grid::new().keyed_children(dots.chain([pill])))
    }

    /// `shape`, a dot or the pill, at the leading edge, which slides to each new place.
    fn slide(&self, shape: Border) -> Border {
        let shape = shape
            .height(DOT_SIZE)
            .corner_radius(DOT_SIZE / 2.0)
            .horizontal_alignment(HorizontalAlignment::Left)
            .vertical_alignment(VerticalAlignment::Center);
        match self.motion {
            Motion::Animated => shape.translation_transition(SLIDE_TIME),
            Motion::Still => shape,
        }
    }
}

/// The distance from the leading edge of the progress to the dot of the step with the `number`,
/// from 1, while the step with the `shown` number shows. The pill covers the dot of that step, and
/// the dots after it move away by the width that the pill adds.
fn slot_offset(number: usize, shown: usize) -> f64 {
    let steps_before = f64::from(u32::try_from(number.saturating_sub(1)).unwrap_or(u32::MAX));
    let room_for_the_pill = if number > shown {
        PILL_WIDTH - DOT_SIZE
    } else {
        0.0
    };
    steps_before * (DOT_SIZE + DOT_GAP) + room_for_the_pill
}

/// The width of the progress of `count` steps: the last dot when its step shows, under the pill.
fn progress_width(count: usize) -> f64 {
    slot_offset(count, count) + PILL_WIDTH
}

/// The views of `section`, below a gap.
fn spaced_section(
    renderer: &Renderer<'_, '_, SetupPage>,
    index: usize,
    section: &typealike_core::settings_window::view::Section,
) -> Vec<KeyedView> {
    let gap = keyed(format!("{index} gap"), Border::new().margin(SECTION_MARGIN));
    std::iter::once(gap)
        .chain(renderer.section(&index.to_string(), section))
        .collect()
}

fn practice_text_block(text: &str) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_size(PRACTICE_TEXT_SIZE)
        .text_wrapping(TextWrapping::Wrap)
}

/// The handler of the keys that go down in the practice field. A handled key keeps the focus in
/// the field.
fn practice_keys(
    renderer: &Renderer<'_, '_, SetupPage>,
    practice: &Practice,
    next: &ControlId,
) -> RoutedCallback<KeyEventInfo> {
    let sender = renderer.context.sender();
    let tab = TabTarget::of(practice);
    let id = practice.id.clone();
    let next = next.clone();
    RoutedCallback::new(move |event: KeyEventInfo| {
        let press = if event.status.was_down {
            Press::Repeat
        } else {
            Press::First
        };
        let message = match practice_route(event.key, event.modifiers, tab) {
            PracticeRoute::Send(key) => {
                if key == Key::Tab {
                    // A closed page has no key cap, so a failed send needs nothing.
                    let _ = sender.send(SetupMessage::KeyCapDown);
                }
                SetupMessage::Row(RowMessage::Input(SettingsInput::KeyPressed {
                    id: id.clone(),
                    key,
                    press,
                }))
            }
            PracticeRoute::PressNext => {
                SetupMessage::Row(RowMessage::Input(SettingsInput::Pressed(next.clone())))
            }
            PracticeRoute::FocusNext => SetupMessage::FocusNext,
            PracticeRoute::Pass => return false,
        };
        sender.send(message)
    })
}

/// The handler of the characters that the practice field receives. The keys that are no character,
/// such as Tab, come through [`practice_keys`].
fn practice_characters(
    renderer: &Renderer<'_, '_, SetupPage>,
    id: &ControlId,
) -> RoutedCallback<CharacterEventInfo> {
    let sender = renderer.context.sender();
    let id = id.clone();
    RoutedCallback::new(move |event: CharacterEventInfo| {
        let Some(key) = typed_key(event.character)
            .filter(|key| !matches!(key, Key::Char(character) if character.is_control()))
        else {
            return false;
        };
        let press = if event.status.was_down {
            Press::Repeat
        } else {
            Press::First
        };
        sender.send(SetupMessage::Row(RowMessage::Input(SettingsInput::KeyPressed {
            id: id.clone(),
            key,
            press,
        })))
    })
}

/// The handler that puts the key cap up when Tab goes up.
fn key_cap_release(renderer: &Renderer<'_, '_, SetupPage>) -> RoutedCallback<KeyEventInfo> {
    let sender = renderer.context.sender();
    RoutedCallback::new(move |event: KeyEventInfo| {
        event.key == VirtualKey::TAB && sender.send(SetupMessage::KeyCapUp)
    })
}

impl Component for SetupPage {
    type Input = ();
    type Message = SetupMessage;

    fn create(_input: &(), context: &ComponentContext<Self>) -> Self {
        let motion = Motion::of_system();
        let mut page = Self {
            view: None,
            place: WindowPlace::centered(WINDOW_SIZE),
            typed: TypedTexts::default(),
            app_icons: HashMap::new(),
            contrast: SystemTheme::read().contrast,
            motion,
            entrance: Entrance::Entered,
            reveal: Reveal::all(RevealTiming::Step),
            check: CheckLanding::Landed,
            entrance_timer: None,
            reveal_timer: None,
            check_timer: None,
            turn_timer: None,
            practice: PracticeState::new(),
        };
        if let Some(view) = setup_opened(context.sender()) {
            page.show(view, context);
        }
        if !context.run_window(|window| SetupMessage::Fixed(fix_size(&window))) {
            tracing::warn!("failed to ask for the fixed size of the setup window");
        }
        if !context.run_window(|window| SetupMessage::IconShown(show_app_icon(&window))) {
            tracing::warn!("failed to ask for the icon of the setup window");
        }
        page
    }

    fn update(&mut self, message: SetupMessage, context: &ComponentContext<Self>) {
        match message {
            SetupMessage::Show(view) => self.show(*view, context),
            SetupMessage::Activate => {
                if !context.activate_window() {
                    tracing::warn!("failed to bring the setup window to the front");
                }
            }
            SetupMessage::Close => {
                if !context.close_window() {
                    tracing::warn!("failed to close the setup window");
                }
            }
            SetupMessage::Contrast(contrast) => self.contrast = contrast,
            SetupMessage::Row(message) if self.turn_timer.is_some() && is_press(&message) => {}
            SetupMessage::Row(message) => on_row_message(&mut self.typed, message),
            SetupMessage::Turned => self.turn_timer = None,
            SetupMessage::Fixed(Ok(())) | SetupMessage::IconShown(Ok(())) => {}
            SetupMessage::Fixed(Err(error)) => {
                tracing::warn!(%error, "failed to fix the size of the setup window");
            }
            SetupMessage::IconShown(Err(error)) => {
                tracing::warn!(%error, "failed to show the app icon on the setup window");
            }
            SetupMessage::Enter => {
                self.entrance = Entrance::Entered;
                self.entrance_timer = None;
            }
            SetupMessage::RevealTick => {
                self.reveal = self.reveal.next();
                self.schedule_reveal(context);
            }
            SetupMessage::SkipIntro => {
                self.reveal_timer = None;
                self.reveal = Reveal::all(self.reveal.timing);
                self.practice.arrival_timer = None;
                self.practice.arrival = PracticeArrival::Shown;
                self.restart_idle(context);
            }
            SetupMessage::CheckLands => {
                self.check = CheckLanding::Landed;
                self.check_timer = None;
            }
            message => self.on_practice_message(&message, context),
        }
    }

    fn view(&self, _input: &(), context: &mut ViewContext<'_, Self>) -> View {
        context.window_visuals(
            self.place
                .applied_to(WindowVisuals::new().backdrop(WindowBackdrop::Mica)),
        );
        let Some(view) = &self.view else {
            return context.window_frame("", Grid::new());
        };
        let renderer = Renderer {
            context,
            typed: &self.typed,
            app_icons: &self.app_icons,
        };
        let step = keyed(step_key(view.step), self.step(&renderer, view));
        let footer = keyed(
            "footer",
            Border::new().grid_row(1).content(self.footer(&renderer, view)),
        );
        let grid = Grid::new()
            .rows([GridLength::STAR, GridLength::Auto])
            .keyed_children([
                keyed("step", Grid::new().grid_row(0).keyed_children([step])),
                footer,
            ]);
        let sender = context.sender();
        let skip_on_key = RoutedCallback::new(move |_: KeyEventInfo| {
            // A closed page has nothing to skip, so a failed send needs nothing.
            let _ = sender.send(SetupMessage::SkipIntro);
            false
        });
        let root = Border::new()
            .on_preview_key_down(skip_on_key)
            .on_pointer_pressed(context.callback(|_: PointerEventInfo| SetupMessage::SkipIntro))
            .content(grid);
        context.window_frame(view.window_title.as_str(), root)
    }
}

impl Drop for SetupPage {
    fn drop(&mut self) {
        setup_dropped();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view_at(step: SetupStep, number: usize) -> SetupView {
        SetupView {
            window_title: String::new(),
            step,
            progress: Some(StepProgress {
                number,
                count: 4,
                text: String::new(),
            }),
            title: String::new(),
            body: None,
            practice: None,
            sections: Vec::new(),
            language_menu: None,
            footnote: None,
            back: None,
            next: typealike_core::settings_window::view::Button {
                id: ControlId::new("next"),
                label: String::new(),
                is_enabled: true,
            },
            language: typealike_core::localization::UiLanguage::English,
            opening: Opening::Plain,
            chapter: None,
            download: None,
            ready: None,
        }
    }

    #[test]
    fn next_step_slides_in_from_the_end_and_the_step_before_from_the_start() {
        let welcome = view_at(SetupStep::Welcome, 1);
        let model = view_at(SetupStep::Model, 2);

        let entrances = [
            entrance(Some(&welcome), &model, Motion::Animated),
            entrance(Some(&model), &welcome, Motion::Animated),
        ];

        assert_eq!(entrances, [Some(Entrance::FromEnd), Some(Entrance::FromStart)]);
    }

    #[test]
    fn same_step_keeps_its_place() {
        let model = view_at(SetupStep::Model, 2);

        assert_eq!(entrance(Some(&model), &model, Motion::Animated), None);
    }

    #[test]
    fn first_step_and_still_windows_show_the_step_in_its_place() {
        let welcome = view_at(SetupStep::Welcome, 1);
        let model = view_at(SetupStep::Model, 2);

        let entrances = [
            entrance(None, &welcome, Motion::Animated),
            entrance(Some(&welcome), &model, Motion::Still),
        ];

        assert_eq!(entrances, [Some(Entrance::Entered), Some(Entrance::Entered)]);
    }

    fn practice(text: &str, suggestion: Option<&str>, phase: PracticePhase) -> Practice {
        Practice {
            id: ControlId::new("setup-practice"),
            label: String::new(),
            text: text.to_owned(),
            suggestion: suggestion.map(str::to_owned),
            takes_tab: suggestion.is_some(),
            key: "Tab".to_owned(),
            phase,
            hint: String::new(),
            announcement: String::new(),
            try_again: None,
        }
    }

    fn start() -> Practice {
        practice(
            "I will send you the",
            Some(" report by Friday"),
            PracticePhase::Start,
        )
    }

    #[test]
    fn identical_practice_starts_no_animation() {
        assert_eq!(
            practice_change(Some(&start()), &start(), LanguageChange::Kept),
            PracticeChange::Unchanged
        );
    }

    #[test]
    fn practice_change_arrives_in_a_new_page_a_new_language_and_after_try_again() {
        let done = practice("I will send you the report by Friday", None, PracticePhase::Done);

        let changes = [
            practice_change(None, &start(), LanguageChange::Kept),
            practice_change(Some(&start()), &start(), LanguageChange::Changed),
            practice_change(Some(&done), &start(), LanguageChange::Kept),
        ];

        assert_eq!(
            changes,
            [
                PracticeChange::Arrived,
                PracticeChange::Arrived,
                PracticeChange::Arrived
            ]
        );
    }

    #[test]
    fn practice_change_finishes_on_the_last_word() {
        let partway = practice(
            "I will send you the report by",
            Some(" Friday"),
            PracticePhase::Partway,
        );
        let done = practice("I will send you the report by Friday", None, PracticePhase::Done);

        assert_eq!(
            practice_change(Some(&partway), &done, LanguageChange::Kept),
            PracticeChange::Finished
        );
    }

    #[test]
    fn practice_change_hides_and_restores_the_suggestion() {
        let off = practice("I will send you thex", None, PracticePhase::Off);

        let changes = [
            practice_change(Some(&start()), &off, LanguageChange::Kept),
            practice_change(Some(&off), &start(), LanguageChange::Kept),
        ];

        assert_eq!(changes, [PracticeChange::Hidden, PracticeChange::Restored]);
    }

    #[test]
    fn practice_change_grows_and_shrinks_with_the_text() {
        let partway = practice(
            "I will send you the report",
            Some(" by Friday"),
            PracticePhase::Partway,
        );

        let changes = [
            practice_change(Some(&start()), &partway, LanguageChange::Kept),
            practice_change(Some(&partway), &start(), LanguageChange::Kept),
        ];

        assert_eq!(changes, [PracticeChange::Grew, PracticeChange::Shrank]);
    }

    #[test]
    fn tab_goes_to_the_practice_while_it_takes_tab() {
        let routes = [TabTarget::Practice, TabTarget::NextControl]
            .map(|tab| practice_route(VirtualKey::TAB, InputModifiers::NONE, tab));

        assert_eq!(routes, [PracticeRoute::Send(Key::Tab), PracticeRoute::Pass]);
    }

    #[test]
    fn shift_tab_moves_the_focus_back() {
        assert_eq!(
            practice_route(VirtualKey::TAB, InputModifiers::SHIFT, TabTarget::Practice),
            PracticeRoute::Pass
        );
    }

    #[test]
    fn return_presses_the_default_button() {
        assert_eq!(
            practice_route(VirtualKey::ENTER, InputModifiers::NONE, TabTarget::Practice),
            PracticeRoute::PressNext
        );
    }

    #[test]
    fn escape_moves_the_focus_to_the_default_button() {
        assert_eq!(
            practice_route(VirtualKey::ESCAPE, InputModifiers::NONE, TabTarget::NextControl),
            PracticeRoute::FocusNext
        );
    }

    #[test]
    fn backspace_goes_to_the_practice_and_letters_come_as_characters() {
        let routes = [VirtualKey::BACK, VirtualKey::A]
            .map(|key| practice_route(key, InputModifiers::NONE, TabTarget::Practice));

        assert_eq!(routes, [PracticeRoute::Send(Key::Backspace), PracticeRoute::Pass]);
    }

    #[test]
    fn half_of_a_character_of_two_units_types_nothing() {
        let keys = [0x0078, 0xD83D].map(typed_key);

        assert_eq!(keys, [Some(Key::Char('x')), None]);
    }

    #[test]
    fn intro_types_the_last_word_then_shows_the_suggestion() {
        let mut arrival = PracticeArrival::first(Opening::Intro, Motion::Animated);

        let frames = [(); 4].map(|()| {
            let wait = arrival.wait(2);
            arrival = arrival.next(2);
            (wait, arrival)
        });

        assert_eq!(
            frames,
            [
                (Some(INTRO_TYPING_WAIT), PracticeArrival::Typing(1)),
                (Some(TYPING_LETTER_WAIT), PracticeArrival::Typing(2)),
                (Some(SUGGESTION_WAIT), PracticeArrival::Shown),
                (None, PracticeArrival::Shown),
            ]
        );
    }

    #[test]
    fn later_arrival_only_fades_in_the_suggestion_and_a_still_window_shows_it_at_once() {
        let arrivals =
            [Motion::Animated, Motion::Still].map(|motion| PracticeArrival::first(Opening::Plain, motion));

        assert_eq!(arrivals, [PracticeArrival::Revealing, PracticeArrival::Shown]);
    }

    #[test]
    fn intro_suggestion_shows_in_full_by_1_2_s() {
        let mut arrival = PracticeArrival::first(Opening::Intro, Motion::Animated);

        let waits = [(); 5].map(|()| {
            let wait = arrival.wait(3);
            arrival = arrival.next(3);
            wait.unwrap_or_default()
        });

        assert!(waits.into_iter().sum::<Duration>() + SUGGESTION_FADE <= Duration::from_millis(1200));
    }

    #[test]
    fn key_cap_stays_down_at_least_90_ms() {
        let delays = [30, 90, 200].map(|pressed| key_release_delay(Duration::from_millis(pressed)));

        assert_eq!(delays, [60, 0, 0].map(Duration::from_millis));
    }

    #[test]
    fn idle_hint_plays_at_most_twice() {
        let waits = [0, 1, 2].map(idle_hint_wait);

        assert_eq!(
            waits,
            [Some(Duration::from_secs(4)), Some(Duration::from_secs(14)), None]
        );
    }

    #[test]
    fn only_a_button_press_waits_for_the_change_of_the_step() {
        let messages = [
            RowMessage::Input(SettingsInput::Pressed(ControlId::new("next"))),
            RowMessage::Input(SettingsInput::Toggled {
                id: ControlId::new("switch"),
                is_on: true,
            }),
            RowMessage::Ignore,
        ];

        let presses = messages.map(|message| is_press(&message));

        assert_eq!(presses, [true, false, false]);
    }

    #[test]
    fn dots_after_the_shown_step_make_room_for_the_pill() {
        let offsets = [1, 2, 3, 4].map(|number| slot_offset(number, 2));

        assert_eq!(offsets, [0.0, 16.0, 44.0, 60.0]);
    }

    #[test]
    fn progress_is_as_wide_as_its_dots_its_gaps_and_the_pill() {
        assert!((progress_width(5) - 82.0).abs() < f64::EPSILON);
    }

    #[test]
    fn revealed_parts_grow_one_at_each_tick() {
        let mut reveal = Reveal::first(RevealTiming::Step, Motion::Animated);

        let waits = [(); 4].map(|()| {
            let wait = reveal.wait(3);
            reveal = reveal.next();
            wait
        });

        assert_eq!(
            (waits, reveal.shows(2)),
            ([Some(ENTER_DELAY), Some(PART_GAP), Some(PART_GAP), None], true)
        );
    }

    #[test]
    fn intro_waits_for_the_window_then_shows_the_title_after_the_picture() {
        let waits = [0, 1, 2].map(|index| RevealTiming::Intro.wait_before(index, 5));

        assert_eq!(waits, [INTRO_START, INTRO_TITLE_WAIT, INTRO_PART_GAP]);
    }

    #[test]
    fn intro_parts_start_in_reading_order() {
        let waits = [0, 1, 2, 3, 4].map(|index| RevealTiming::Intro.wait_before(index, 5));

        let starts = [1, 2, 3, 4, 5].map(|count| waits[..count].iter().sum::<Duration>());

        assert_eq!(starts, [150, 260, 330, 400, 1100].map(Duration::from_millis));
    }

    #[test]
    fn intro_ends_at_1_4_s() {
        let waits = [0, 1, 2, 3, 4].map(|index| RevealTiming::Intro.wait_before(index, 5));

        let end = waits.into_iter().sum::<Duration>() + RevealTiming::Intro.part_time();

        assert_eq!(end, Duration::from_millis(1400));
    }

    #[test]
    fn welcome_picture_stands_in_the_center_and_the_others_at_the_leading_edge() {
        let alignments = [SetupStep::Welcome, SetupStep::Model, SetupStep::Ready].map(picture_alignment);

        assert_eq!(
            alignments,
            [
                HorizontalAlignment::Center,
                HorizontalAlignment::Left,
                HorizontalAlignment::Left
            ]
        );
    }

    #[test]
    fn still_window_reveals_all_parts_at_once() {
        let reveal = Reveal::first(RevealTiming::Intro, Motion::Still);

        assert_eq!((reveal.wait(8), reveal.shows(7)), (None, true));
    }

    #[test]
    fn ready_step_shows_the_model_picture_until_the_model_is_ready() {
        let views = [
            ReadyState::Downloading,
            ReadyState::ModelMissing,
            ReadyState::Ready,
        ]
        .map(|ready| SetupView {
            ready: Some(ready),
            ..view_at(SetupStep::Ready, 5)
        });

        let steps = views.each_ref().map(picture_step);

        assert_eq!(steps, [SetupStep::Model, SetupStep::Model, SetupStep::Ready]);
    }

    #[test]
    fn check_lands_only_when_the_model_becomes_ready_on_the_ready_step() {
        let downloading = SetupView {
            ready: Some(ReadyState::Downloading),
            ..view_at(SetupStep::Ready, 5)
        };
        let ready = SetupView {
            ready: Some(ReadyState::Ready),
            ..view_at(SetupStep::Ready, 5)
        };

        let lands = [
            lands_check(Some(&downloading), &ready, Motion::Animated),
            lands_check(Some(&ready), &ready, Motion::Animated),
            lands_check(Some(&downloading), &ready, Motion::Still),
        ];

        assert_eq!(lands, [true, false, false]);
    }

    #[test]
    fn each_step_has_its_own_key() {
        let keys = [
            SetupStep::Welcome,
            SetupStep::Sources,
            SetupStep::Permission,
            SetupStep::Model,
            SetupStep::Languages,
            SetupStep::About,
            SetupStep::Suggestions,
            SetupStep::Ready,
        ]
        .map(step_key);

        assert_eq!(
            keys,
            [
                "Welcome",
                "Sources",
                "Permission",
                "Model",
                "Languages",
                "About",
                "Suggestions",
                "Ready"
            ]
            .map(str::to_owned)
        );
    }

    #[test]
    fn last_word_counts_its_letters() {
        let letters = ["I will send you the", "Te envío el", "Vou enviar o"].map(last_word_letters);

        assert_eq!(letters, [3, 2, 1]);
    }
}
