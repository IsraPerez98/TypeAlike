//! The content of the setup window: the picture, the chapter name, the title and the body of the
//! step, the demo of a suggestion, the sections of the step as on a settings page, a footnote, and
//! a footer with the language menu or the progress, the status of the model download and the
//! buttons. The welcome step is a hero screen: a large logo, a large title and the demo, in the
//! middle of the window. The first opening of the setup while TypeAlike runs plays an intro of
//! about 2 s. A new step slides in, its parts come in one after the other, and the demo types its
//! text, unless the animation effects of Windows are off. A key press or a click shows all the
//! parts at once, and the demo on its last frame. The window has a fixed size in the center of the
//! main monitor, so the content of each step fits in it.

use std::collections::HashMap;
use std::time::Duration;

use typealike_core::settings_window::view::SettingsInput;
use typealike_core::setup::{
    Demo, DownloadLine, DownloadState, Opening, ReadyState, SetupStep, SetupView, StepProgress,
};
use windows_reactor::{
    AutomationHeadingLevel, Border, ButtonStyle, Component, ComponentContext, ComponentTimer, EncodedImage,
    FontIcon, FontWeight, Grid, GridLength, HorizontalAlignment, Image, KeyEventInfo, KeyedView,
    PointerEventInfo, RoutedCallback, ScrollBarVisibility, ScrollViewer, StackPanel, TextAlignment,
    TextBlock, TextWrapping, ThemeBrush, Thickness, TooltipExt, VerticalAlignment, View, ViewContext,
    WindowBackdrop, WindowVisuals, keyed,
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
const WELCOME_PICTURE_SIZE: f64 = 128.0;
/// The title large size of the type ramp of Fluent.
const WELCOME_TITLE_SIZE: f64 = 40.0;
/// The body large size of the type ramp of Fluent.
const WELCOME_BODY_SIZE: f64 = 18.0;
const WELCOME_TITLE_MARGIN: Thickness = Thickness::new(0.0, 24.0, 0.0, 8.0);
const WELCOME_DEMO_MARGIN: Thickness = Thickness::new(0.0, 28.0, 0.0, 0.0);
const BODY_OPACITY: f64 = 0.8;
const CONTENT_MAX_WIDTH: f64 = 560.0;
const CONTENT_MARGIN: Thickness = Thickness::new(40.0, 32.0, 40.0, 32.0);
const TITLE_MARGIN: Thickness = Thickness::new(0.0, 20.0, 0.0, 8.0);
const CAPTION_MARGIN: Thickness = Thickness::new(0.0, 12.0, 0.0, 0.0);
const TITLE_AFTER_CAPTION_MARGIN: Thickness = Thickness::new(0.0, 4.0, 0.0, 8.0);
const BLOCK_MARGIN: Thickness = Thickness::new(0.0, 16.0, 0.0, 0.0);
const SECTION_MARGIN: Thickness = Thickness::new(0.0, 12.0, 0.0, 0.0);
const CARD_GAP: f64 = 4.0;
const DEMO_PADDING: Thickness = Thickness::xy(24.0, 20.0);
const DEMO_RADIUS: f64 = 8.0;
const DEMO_TEXT_SIZE: f64 = 20.0;
const GHOST_OPACITY: f64 = 0.5;
const KEY_PADDING: Thickness = Thickness::xy(10.0, 3.0);
const KEY_RADIUS: f64 = 4.0;
const KEY_STROKE: f64 = 1.0;
const PRESSED_KEY_STROKE: f64 = 2.0;
const KEY_TEXT_SIZE: f64 = 14.0;
const STROKE: f64 = 1.0;
const DEMO_COLUMN_GAP: f64 = 12.0;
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
const INTRO_TITLE_WAIT: Duration = Duration::from_millis(400);
const INTRO_PART_GAP: Duration = Duration::from_millis(120);
/// The footer fades in last, while the demo types, and its fade ends the intro 2 s after the
/// window opens.
const INTRO_FOOTER_WAIT: Duration = Duration::from_millis(760);
const INTRO_PART_TIME: Duration = Duration::from_millis(450);
const INTRO_RISE: f64 = 16.0;
/// The demo of the intro types after its box shows, as its last beat.
const INTRO_DEMO_WAIT: Duration = Duration::from_millis(1300);
const INTRO_LANDING_SCALE: f64 = 0.6;
const INTRO_LANDING_RISE: f64 = 24.0;
const INTRO_LANDING_TIME: Duration = Duration::from_millis(750);
const LANDING_SCALE: f64 = 0.8;
const LANDING_TIME: Duration = Duration::from_millis(333);
const DEMO_START_WAIT: Duration = Duration::from_millis(600);
const LETTER_WAIT: Duration = Duration::from_millis(35);
const TYPED_WAIT: Duration = Duration::from_millis(400);
const SUGGESTED_WAIT: Duration = Duration::from_millis(1000);
const PRESSED_WAIT: Duration = Duration::from_millis(200);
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
    /// The demo shows its next frame.
    DemoTick,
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

/// The key of the content of `step`, so that each step gets a new scroll viewer that starts at
/// its top.
fn step_key(step: SetupStep) -> String {
    format!("{step:?}")
}

/// The number of parts of `view` that show one after the other: the picture, the chapter name,
/// the title, the body, the demo, the sections and the footnote, when the step has them.
fn part_count(view: &SetupView) -> usize {
    [
        true,
        view.chapter.is_some(),
        true,
        view.body.is_some(),
        view.demo.is_some(),
        !view.sections.is_empty(),
        view.footnote.is_some(),
    ]
    .into_iter()
    .filter(|&has_part| has_part)
    .count()
}

/// A frame of the demo of a suggestion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DemoFrame {
    /// Before the first letter.
    Waiting,
    /// This many letters of the typed text show.
    Typing(usize),
    /// The suggestion shows in gray after the typed text.
    Suggested,
    /// The key that types the next part of the suggestion shows as pressed.
    Pressed,
    /// The next part of the suggestion shows as typed text, and the rest stays gray. The demo
    /// stops here.
    Accepted,
}

impl DemoFrame {
    fn first(motion: Motion) -> Self {
        match motion {
            Motion::Animated => Self::Waiting,
            Motion::Still => Self::Accepted,
        }
    }

    /// How long the frame shows before the next frame of a typed text of `letters` letters, or
    /// `None` for the last frame.
    fn wait(self, letters: usize) -> Option<Duration> {
        match self {
            Self::Waiting => Some(DEMO_START_WAIT),
            Self::Typing(count) if count < letters => Some(LETTER_WAIT),
            Self::Typing(_) => Some(TYPED_WAIT),
            Self::Suggested => Some(SUGGESTED_WAIT),
            Self::Pressed => Some(PRESSED_WAIT),
            Self::Accepted => None,
        }
    }

    /// The frame after this one, for a typed text of `letters` letters.
    fn next(self, letters: usize) -> Self {
        match self {
            Self::Waiting => Self::Typing(letters.min(1)),
            Self::Typing(count) if count < letters => Self::Typing(count + 1),
            Self::Typing(_) => Self::Suggested,
            Self::Suggested => Self::Pressed,
            Self::Pressed | Self::Accepted => Self::Accepted,
        }
    }

    /// How many letters of a typed text of `letters` letters show.
    fn typed_letters(self, letters: usize) -> usize {
        match self {
            Self::Waiting => 0,
            Self::Typing(count) => count,
            Self::Suggested | Self::Pressed | Self::Accepted => letters,
        }
    }

    fn shows_gray_suggestion(self) -> bool {
        matches!(self, Self::Suggested | Self::Pressed | Self::Accepted)
    }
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
    demo: DemoFrame,
    entrance_timer: Option<ComponentTimer>,
    reveal_timer: Option<ComponentTimer>,
    check_timer: Option<ComponentTimer>,
    demo_timer: Option<ComponentTimer>,
    /// Runs while the step changes. Until it ends, the presses of buttons do not count.
    turn_timer: Option<ComponentTimer>,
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
        let has_demo = view.demo.is_some();
        let is_new_demo = self.view.as_ref().is_none_or(|old| old.demo != view.demo);
        let opening = view.opening;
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
        if is_new_step || is_new_demo {
            self.demo = DemoFrame::first(self.motion);
            self.demo_timer = None;
            if has_demo {
                self.schedule_demo(context);
            }
        }
    }

    fn demo_letters(&self) -> usize {
        self.view
            .as_ref()
            .and_then(|view| view.demo.as_ref())
            .map_or(0, |demo| demo.typed.chars().count())
    }

    fn schedule_demo(&mut self, context: &ComponentContext<Self>) {
        let wait = demo_wait(self.demo, self.demo_letters(), self.reveal, self.reveal_count());
        self.demo_timer = wait.map(|wait| context.set_timeout(wait, SetupMessage::DemoTick));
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
        let (title_size, body_size, text_alignment, demo_margin) = if is_welcome {
            (
                WELCOME_TITLE_SIZE,
                WELCOME_BODY_SIZE,
                TextAlignment::Center,
                WELCOME_DEMO_MARGIN,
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
        let demo = view.demo.as_ref().map(|demo| {
            let demo = Border::new().margin(demo_margin).content(self.demo_view(demo));
            ("demo", demo.into())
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
        .chain([body, demo, sections, footnote])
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
    /// largest.
    fn picture(&self, view: &SetupView) -> View {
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

    /// The demo: a field with the typed text, the suggestion after it in gray, and the key that
    /// types the next part of the suggestion. The gray suggestion is the whole text at half
    /// opacity under the typed text, so the typed text covers its own part.
    fn demo_view(&self, demo: &Demo) -> View {
        let letters = demo.typed.chars().count();
        let whole = format!("{}{}{}", demo.typed, demo.next_part, demo.rest);
        let shown = if self.demo == DemoFrame::Accepted {
            format!("{}{}", demo.typed, demo.next_part)
        } else {
            demo.typed
                .chars()
                .take(self.demo.typed_letters(letters))
                .collect()
        };
        let gray_opacity = if self.demo.shows_gray_suggestion() {
            GHOST_OPACITY
        } else {
            0.0
        };
        let gray = Border::new().opacity(gray_opacity).content(demo_text(&whole));
        let gray = match self.motion {
            Motion::Animated => gray.opacity_transition(FADE_TIME),
            Motion::Still => gray,
        };
        let text = Grid::new()
            .grid_column(0)
            .vertical_alignment(VerticalAlignment::Center)
            .children((gray, demo_text(&shown)));
        let is_pressed = self.demo == DemoFrame::Pressed;
        let key = Border::new()
            .grid_column(1)
            .vertical_alignment(VerticalAlignment::Center)
            .background(ThemeBrush::CardBackground)
            .border_brush(if is_pressed {
                ThemeBrush::Accent
            } else {
                ThemeBrush::CardStroke
            })
            .border_thickness(if is_pressed {
                PRESSED_KEY_STROKE
            } else {
                KEY_STROKE
            })
            .corner_radius(KEY_RADIUS)
            .padding(KEY_PADDING)
            .content(
                TextBlock::new()
                    .text(&demo.key)
                    .font_size(KEY_TEXT_SIZE)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(if is_pressed {
                        ThemeBrush::AccentText
                    } else {
                        ThemeBrush::PrimaryText
                    }),
            );
        Border::new()
            .background(ThemeBrush::CardBackground)
            .border_brush(ThemeBrush::CardStroke)
            .border_thickness(STROKE)
            .corner_radius(DEMO_RADIUS)
            .padding(DEMO_PADDING)
            .automation_name(format!("{whole} {}", demo.key))
            .content(
                Grid::new()
                    .columns([GridLength::STAR, GridLength::Auto])
                    .column_spacing(DEMO_COLUMN_GAP)
                    .children((text, key)),
            )
            .into()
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
            Border::new()
                .grid_column(3)
                .content(renderer.button(&view.next, ButtonStyle::Accent)),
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

/// How long `frame` of a demo of `letters` letters shows, while the entrance is at `reveal` of
/// `count` parts. Only while the intro runs, the demo waits for its box before its first letter.
fn demo_wait(frame: DemoFrame, letters: usize, reveal: Reveal, count: usize) -> Option<Duration> {
    match frame {
        DemoFrame::Waiting if reveal.timing == RevealTiming::Intro && reveal.wait(count).is_some() => {
            Some(INTRO_DEMO_WAIT)
        }
        frame => frame.wait(letters),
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

fn demo_text(text: &str) -> TextBlock {
    TextBlock::new()
        .text(text)
        .font_size(DEMO_TEXT_SIZE)
        .text_wrapping(TextWrapping::Wrap)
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
            demo: DemoFrame::first(motion),
            entrance_timer: None,
            reveal_timer: None,
            check_timer: None,
            demo_timer: None,
            turn_timer: None,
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
                self.demo_timer = None;
                self.demo = DemoFrame::Accepted;
            }
            SetupMessage::CheckLands => {
                self.check = CheckLanding::Landed;
                self.check_timer = None;
            }
            SetupMessage::DemoTick => {
                self.demo = self.demo.next(self.demo_letters());
                self.schedule_demo(context);
            }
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
    use typealike_core::settings_window::view::ControlId;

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
            demo: None,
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

    #[test]
    fn demo_types_each_letter_then_shows_and_takes_the_suggestion() {
        let mut frame = DemoFrame::first(Motion::Animated);

        let frames = [(); 7].map(|()| {
            frame = frame.next(2);
            frame
        });

        assert_eq!(
            frames,
            [
                DemoFrame::Typing(1),
                DemoFrame::Typing(2),
                DemoFrame::Suggested,
                DemoFrame::Pressed,
                DemoFrame::Accepted,
                DemoFrame::Accepted,
                DemoFrame::Accepted,
            ]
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
    fn demo_stops_when_the_key_typed_the_next_part() {
        assert_eq!(DemoFrame::Accepted.wait(2), None);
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
    fn intro_footer_fade_ends_2_s_after_the_window_opens() {
        let waits = [0, 1, 2, 3, 4].map(|index| RevealTiming::Intro.wait_before(index, 5));

        let end = waits.into_iter().sum::<Duration>() + RevealTiming::Intro.part_time();

        assert_eq!(end, Duration::from_secs(2));
    }

    #[test]
    fn intro_demo_types_after_its_box_shows_and_before_the_footer_fades_in() {
        let waits = [0, 1, 2, 3, 4].map(|index| RevealTiming::Intro.wait_before(index, 5));
        let demo_shown = waits[..4].iter().sum::<Duration>() + INTRO_PART_TIME;
        let footer_start = waits.into_iter().sum::<Duration>();

        assert!(demo_shown < INTRO_DEMO_WAIT && INTRO_DEMO_WAIT < footer_start);
    }

    #[test]
    fn demo_waits_for_its_box_only_while_the_intro_runs() {
        let reveals = [
            Reveal::first(RevealTiming::Intro, Motion::Animated),
            Reveal::all(RevealTiming::Intro),
        ];

        let waits = reveals.map(|reveal| demo_wait(DemoFrame::Waiting, 5, reveal, 5));

        assert_eq!(waits, [Some(INTRO_DEMO_WAIT), Some(DEMO_START_WAIT)]);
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
    fn still_demo_shows_its_last_frame_at_once() {
        let frame = DemoFrame::first(Motion::Still);

        assert_eq!(
            (frame, frame.typed_letters(5), frame.shows_gray_suggestion()),
            (DemoFrame::Accepted, 5, true)
        );
    }
}
