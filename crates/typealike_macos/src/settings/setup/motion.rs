//! The motion of the setup window. A new step slides in from the side of the button that the user
//! pressed, and its parts fade in and rise one after the other. The first opening of the setup
//! plays an intro of 1.4 s on the welcome step: the app icon lands, the title, the body and the
//! practice card rise, and the footer fades in last. The practice of Tab plays its own effects at
//! the times of this module. The picture of the last step lands in a shorter way. With Reduce
//! Motion, a new step only fades in, with no part animation and no intro.

use std::cmp::Ordering;
use std::time::Duration;

use objc2::AllocAnyThread as _;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{NSView, NSWorkspace};
use objc2_core_foundation::{CGFloat, CGSize};
use objc2_foundation::{NSArray, NSNumber, NSString};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CAKeyframeAnimation, CAMediaTiming as _, CAMediaTimingFunction,
    CASpringAnimation, kCAFillModeBackwards, kCAMediaTimingFunctionEaseOut,
};
use typealike_core::setup::SetupStep;

const STEP_CHANGE_SECONDS: f64 = 0.3;
const SLIDE_DISTANCE: CGFloat = 24.0;
const SLIDE_KEY_PATH: &str = "transform.translation.x";
const SLIDE_ANIMATION_KEY: &str = "setupStepSlide";
pub(super) const OPACITY_KEY_PATH: &str = "opacity";
const FADE_ANIMATION_KEY: &str = "setupStepFade";
pub(super) const RISE_KEY_PATH: &str = "transform.translation.y";
pub(super) const SCALE_KEY_PATH: &str = "transform.scale";
const REVEAL_OPACITY_KEY: &str = "setupReveal.opacity";
const REVEAL_RISE_KEY: &str = "setupReveal.rise";
const LAND_SCALE_KEY: &str = "setupLand.scale";
const LAND_X_KEY: &str = "setupLand.x";
const LAND_Y_KEY: &str = "setupLand.y";
const NOD_SCALE_KEY: &str = "setupNod.scale";
const NOD_X_KEY: &str = "setupNod.x";
const NOD_Y_KEY: &str = "setupNod.y";
/// Each animation key of an entrance, so that a key press or a click can end them all.
const ENTRANCE_KEYS: [&str; 7] = [
    SLIDE_ANIMATION_KEY,
    FADE_ANIMATION_KEY,
    REVEAL_OPACITY_KEY,
    REVEAL_RISE_KEY,
    LAND_SCALE_KEY,
    LAND_X_KEY,
    LAND_Y_KEY,
];

const STEP_PART_GAP: Duration = Duration::from_millis(40);
/// The part after which the parts of a step start together, so the entrance ends in time.
const LAST_STAGGERED_PART: u32 = 5;
const STEP_RISE: CGFloat = 8.0;
const STEP_PART_SECONDS: f64 = 0.25;
const STEP_LANDING: Landing = Landing {
    scale: 0.8,
    rise: 0.0,
    spring: Spring {
        seconds: 0.6,
        bounce: 0.2,
    },
    fade_seconds: 0.3,
};

const INTRO_ICON_START: Duration = Duration::from_millis(120);
const INTRO_ICON_LANDING: Landing = Landing {
    scale: 0.7,
    rise: 16.0,
    spring: Spring {
        seconds: 0.55,
        bounce: 0.22,
    },
    fade_seconds: 0.22,
};
const INTRO_TITLE_START: Duration = Duration::from_millis(220);
const INTRO_BODY_START: Duration = Duration::from_millis(290);
const INTRO_TEXT_SECONDS: f64 = 0.36;
const INTRO_TEXT_RISE: CGFloat = 12.0;
const INTRO_CARD_START: Duration = Duration::from_millis(360);
const INTRO_CARD_FADE_SECONDS: f64 = 0.3;
const INTRO_CARD_MOVE_SECONDS: f64 = 0.42;
const INTRO_CARD_RISE: CGFloat = 12.0;
const INTRO_CARD_SCALE: CGFloat = 0.98;
/// When the last word of the start text of the practice starts to type itself, after the window
/// shows.
pub(super) const INTRO_TYPING_START: Duration = Duration::from_millis(520);
/// The time between two letters of the word that types itself.
pub(super) const TYPING_LETTER_TIME: Duration = Duration::from_millis(60);
/// The wait between the last typed letter and the first letter of the suggestion.
const SUGGESTION_WAIT: Duration = Duration::from_millis(200);
const INTRO_FOOTER_START: Duration = Duration::from_millis(1100);
const INTRO_FOOTER_SECONDS: f64 = 0.3;
/// The fade of the download line of the footer when its state changes.
pub(super) const LINE_FADE_SECONDS: f64 = 0.25;

/// The nod of the app icon when the user finishes the practice.
pub(super) const ICON_NOD: Nod = Nod {
    delay: Duration::from_millis(120),
    peak: 1.05,
    peak_time: 0.35,
    seconds: 0.52,
};
/// The nod of the default button when the user finishes the practice, so that it points to the
/// next action.
pub(super) const BUTTON_NOD: Nod = Nod {
    delay: Duration::from_millis(450),
    peak: 1.04,
    peak_time: 0.5,
    seconds: 0.42,
};

/// The control points of the ease-out curve of the welcome step: fast at the start, then a long
/// soft end.
pub(super) const EASE_OUT_POINTS: [f32; 4] = [0.2, 0.8, 0.2, 1.0];

/// Whether the user asked macOS to reduce motion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    Full,
    Reduced,
}

impl Motion {
    /// The motion that the accessibility settings of macOS allow now.
    pub(super) fn of_system() -> Self {
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            Self::Reduced
        } else {
            Self::Full
        }
    }
}

/// How the content of the setup window changes to another step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepTransition {
    /// The new step fades in.
    Fade,
    /// The new step slides in from an edge of the window, and its parts fade in one by one.
    Slide(Edge),
}

/// An edge of the window, in the reading direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Edge {
    Leading,
    Trailing,
}

/// A spring of the perceptual duration `seconds` that overshoots by `bounce`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Spring {
    pub(super) seconds: f64,
    pub(super) bounce: CGFloat,
}

/// How a picture lands: it fades in for `fade_seconds`, and grows from `scale` while it rises by
/// `rise` points, on `spring`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Landing {
    scale: CGFloat,
    rise: CGFloat,
    spring: Spring,
    fade_seconds: f64,
}

/// A short grow and shrink of a view around its center, from `delay` after now: it grows to `peak`
/// at the fraction `peak_time` of its `seconds`, and shrinks back.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Nod {
    pub(super) delay: Duration,
    pub(super) peak: CGFloat,
    pub(super) peak_time: f64,
    pub(super) seconds: f64,
}

/// How the first part of a step, its picture, comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeroEntrance {
    /// It fades in and rises as the other parts.
    Rise,
    /// It fades in and grows from a smaller size on a soft spring.
    Land,
}

/// The parts of the welcome step that the intro brings in, in reading order.
#[derive(Debug, Clone, Copy)]
pub(super) struct IntroParts<'parts> {
    pub(super) icon: &'parts NSView,
    pub(super) title: &'parts NSView,
    pub(super) body: &'parts NSView,
    pub(super) card: &'parts NSView,
    pub(super) footer: &'parts NSView,
}

/// The transition from the `shown` step to `step`, or `None` when the window shows its first step
/// or the same step again. A later step comes from the trailing edge, an earlier step from the
/// leading edge.
pub(super) fn step_transition(
    shown: Option<SetupStep>,
    step: SetupStep,
    motion: Motion,
) -> Option<StepTransition> {
    let edge = match step.cmp(&shown?) {
        Ordering::Equal => return None,
        Ordering::Greater => Edge::Trailing,
        Ordering::Less => Edge::Leading,
    };
    Some(match motion {
        Motion::Full => StepTransition::Slide(edge),
        Motion::Reduced => StepTransition::Fade,
    })
}

/// The horizontal distance in points from where the content starts to slide in from `edge`.
fn slide_start(edge: Edge) -> CGFloat {
    match edge {
        Edge::Leading => -SLIDE_DISTANCE,
        Edge::Trailing => SLIDE_DISTANCE,
    }
}

/// The time from now to the start of the part at `index` of a new step, in reading order.
fn step_part_delay(index: usize) -> Duration {
    let index = u32::try_from(index).unwrap_or(u32::MAX);
    STEP_PART_GAP.saturating_mul(index.min(LAST_STAGGERED_PART))
}

/// When the suggestion of the practice starts to arrive in the intro, after the window shows,
/// when the last word of the start text has `typed_letters` letters.
pub(super) fn intro_suggestion_start(typed_letters: usize) -> Duration {
    let letters = u32::try_from(typed_letters).unwrap_or(u32::MAX);
    INTRO_TYPING_START
        .saturating_add(TYPING_LETTER_TIME.saturating_mul(letters))
        .saturating_add(SUGGESTION_WAIT)
}

/// The intro parts in the order of their start times, with each start time.
fn intro_starts() -> [Duration; 5] {
    [
        INTRO_ICON_START,
        INTRO_TITLE_START,
        INTRO_BODY_START,
        INTRO_CARD_START,
        INTRO_FOOTER_START,
    ]
}

/// Animates the entrance of the new step in the layer-backed `view`, whose changes come in the same
/// pass of the run loop. The step before goes at once, so the two steps never show together.
pub(super) fn animate(view: &NSView, transition: StepTransition) {
    let Some(layer) = view.layer() else {
        return;
    };
    let (key, animation) = match transition {
        StepTransition::Fade => (
            FADE_ANIMATION_KEY,
            system_ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0),
        ),
        StepTransition::Slide(edge) => (
            SLIDE_ANIMATION_KEY,
            system_ease_out_animation(SLIDE_KEY_PATH, slide_start(edge), 0.0),
        ),
    };
    animation.setDuration(STEP_CHANGE_SECONDS);
    layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
}

/// Fades in and raises each of the `parts` of a new step in reading order. The first part comes in
/// as `hero` says. A part stays hidden until its start.
pub(super) fn reveal(parts: &[&NSView], hero: HeroEntrance) {
    let now = CACurrentMediaTime();
    for (index, part) in parts.iter().enumerate() {
        let begin = now + step_part_delay(index).as_secs_f64();
        if index == 0 && hero == HeroEntrance::Land {
            land(part, begin, STEP_LANDING);
        } else {
            rise(part, begin, STEP_RISE, STEP_PART_SECONDS);
        }
    }
}

/// Plays the intro of the welcome step on `parts`, from now. Each part stays hidden until its
/// start, but the controls work from the first frame.
pub(super) fn play_intro(parts: &IntroParts<'_>) {
    let now = CACurrentMediaTime();
    let [icon, title, body, card, footer] = intro_starts().map(|start| now + start.as_secs_f64());
    land(parts.icon, icon, INTRO_ICON_LANDING);
    rise(parts.title, title, INTRO_TEXT_RISE, INTRO_TEXT_SECONDS);
    rise(parts.body, body, INTRO_TEXT_RISE, INTRO_TEXT_SECONDS);
    rise_and_grow(parts.card, card);
    fade_in_at(parts.footer, footer, INTRO_FOOTER_SECONDS);
}

/// Fades in `view` from `delay` after now for `seconds`. It stays hidden until its start.
pub(super) fn fade_in(view: &NSView, delay: Duration, seconds: f64) {
    fade_in_at(view, CACurrentMediaTime() + delay.as_secs_f64(), seconds);
}

fn fade_in_at(view: &NSView, begin: f64, seconds: f64) {
    let Some(layer) = view.layer() else {
        return;
    };
    let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
    fade.setDuration(seconds);
    start_later(&fade, begin);
    layer.addAnimation_forKey(&fade, Some(&NSString::from_str(REVEAL_OPACITY_KEY)));
}

/// Ends each entrance animation of `views` at once, so that they show their final frame.
pub(super) fn end_entrance(views: &[Retained<NSView>]) {
    for layer in views.iter().filter_map(|view| view.layer()) {
        for key in ENTRANCE_KEYS {
            layer.removeAnimationForKey(&NSString::from_str(key));
        }
    }
}

/// Grows `view` to `nod.peak` around its center and back.
pub(super) fn nod(view: &NSView, nod: Nod) {
    let Some(layer) = view.layer() else {
        return;
    };
    let size = view.bounds().size;
    let begin = CACurrentMediaTime() + nod.delay.as_secs_f64();
    let offset = landing_offset(size, nod.peak);
    for (key, key_path, peak) in [
        (NOD_SCALE_KEY, SCALE_KEY_PATH, nod.peak),
        (NOD_X_KEY, SLIDE_KEY_PATH, offset.width),
        (NOD_Y_KEY, RISE_KEY_PATH, offset.height),
    ] {
        let rest = if key == NOD_SCALE_KEY { 1.0 } else { 0.0 };
        let animation = keyframes(key_path, &[rest, peak, rest], &[0.0, nod.peak_time, 1.0]);
        animation.setDuration(nod.seconds);
        animation.setBeginTime(begin);
        layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
    }
}

/// A keyframe animation of the number at `key_path` through `values` at the fractions `times` of
/// its duration, with the ease-out curve between two values.
pub(super) fn keyframes(key_path: &str, values: &[f64], times: &[f64]) -> Retained<CAKeyframeAnimation> {
    let animation = CAKeyframeAnimation::animationWithKeyPath(Some(&NSString::from_str(key_path)));
    let values: Vec<Retained<AnyObject>> = values
        .iter()
        .map(|&value| {
            Retained::into_super(Retained::into_super(Retained::into_super(NSNumber::new_f64(
                value,
            ))))
        })
        .collect();
    let times: Vec<Retained<NSNumber>> = times.iter().map(|&time| NSNumber::new_f64(time)).collect();
    let curves: Vec<Retained<CAMediaTimingFunction>> = times.iter().skip(1).map(|_| ease_out()).collect();
    // SAFETY: a number is a valid value for the opacity, the scale and a translation.
    unsafe { animation.setValues(Some(&NSArray::from_retained_slice(&values))) };
    animation.setKeyTimes(Some(&NSArray::from_retained_slice(&times)));
    animation.setTimingFunctions(Some(&NSArray::from_retained_slice(&curves)));
    animation
}

fn rise(part: &NSView, begin: f64, distance: CGFloat, seconds: f64) {
    let Some(layer) = part.layer() else {
        return;
    };
    for (key, animation) in [
        (REVEAL_OPACITY_KEY, ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0)),
        (
            REVEAL_RISE_KEY,
            ease_out_animation(RISE_KEY_PATH, below(part, distance), 0.0),
        ),
    ] {
        animation.setDuration(seconds);
        start_later(&animation, begin);
        layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
    }
}

/// Fades in the practice card, and raises it while it grows to its size around its center.
fn rise_and_grow(card: &NSView, begin: f64) {
    let Some(layer) = card.layer() else {
        return;
    };
    let offset = landing_offset(card.bounds().size, INTRO_CARD_SCALE);
    let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
    fade.setDuration(INTRO_CARD_FADE_SECONDS);
    for (key, animation) in [
        (REVEAL_OPACITY_KEY, fade),
        (
            LAND_SCALE_KEY,
            ease_out_animation(SCALE_KEY_PATH, INTRO_CARD_SCALE, 1.0),
        ),
        (LAND_X_KEY, ease_out_animation(SLIDE_KEY_PATH, offset.width, 0.0)),
        (
            LAND_Y_KEY,
            ease_out_animation(RISE_KEY_PATH, offset.height + below(card, INTRO_CARD_RISE), 0.0),
        ),
    ] {
        if key != REVEAL_OPACITY_KEY {
            animation.setDuration(INTRO_CARD_MOVE_SECONDS);
        }
        start_later(&animation, begin);
        layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
    }
}

/// The vertical offset in points of `part` at `distance` below its place. A superview that counts
/// its y axis down gives a positive offset.
pub(super) fn below(part: &NSView, distance: CGFloat) -> CGFloat {
    // SAFETY: the part is in the view tree of the setup window, which keeps its superview alive.
    let is_flipped = unsafe { part.superview() }.is_some_and(|superview| superview.isFlipped());
    if is_flipped { distance } else { -distance }
}

/// Grows `view` around its center on a spring as `landing` says, and fades it in, from the media
/// time `begin`.
fn land(view: &NSView, begin: f64, landing: Landing) {
    let Some(layer) = view.layer() else {
        return;
    };
    let offset = landing_offset(view.bounds().size, landing.scale);
    for (key, key_path, start, end) in [
        (LAND_SCALE_KEY, SCALE_KEY_PATH, landing.scale, 1.0),
        (LAND_X_KEY, SLIDE_KEY_PATH, offset.width, 0.0),
        (
            LAND_Y_KEY,
            RISE_KEY_PATH,
            offset.height + below(view, landing.rise),
            0.0,
        ),
    ] {
        let spring = spring_animation(key_path, start, end, landing.spring);
        start_later(&spring, begin);
        layer.addAnimation_forKey(&spring, Some(&NSString::from_str(key)));
    }
    let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
    fade.setDuration(landing.fade_seconds);
    start_later(&fade, begin);
    layer.addAnimation_forKey(&fade, Some(&NSString::from_str(REVEAL_OPACITY_KEY)));
}

/// A spring animation of the number at `key_path` from `start` to `end`, as long as the spring
/// takes to settle.
pub(super) fn spring_animation(
    key_path: &str,
    start: f64,
    end: f64,
    spring: Spring,
) -> Retained<CASpringAnimation> {
    let animation = CASpringAnimation::initWithPerceptualDuration_bounce(
        CASpringAnimation::alloc(),
        spring.seconds,
        spring.bounce,
    );
    animation.setKeyPath(Some(&NSString::from_str(key_path)));
    set_range(&animation, start, end);
    animation.setDuration(animation.settlingDuration());
    animation
}

/// The translation that keeps the center of a layer of `size` in place at a scale of `scale`. The
/// anchor of the layer of a view is a corner, so a scale alone moves the center.
pub(super) fn landing_offset(size: CGSize, scale: CGFloat) -> CGSize {
    let share = (1.0 - scale) / 2.0;
    CGSize::new(size.width * share, size.height * share)
}

/// An animation of the number at `key_path` from `start` to `end`, on the ease-out curve of the
/// welcome step.
pub(super) fn ease_out_animation(key_path: &str, start: f64, end: f64) -> Retained<CABasicAnimation> {
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(key_path)));
    set_range(&animation, start, end);
    animation.setTimingFunction(Some(&ease_out()));
    animation
}

/// An animation of the number at `key_path` from `start` to `end`, on the ease-out curve of the
/// system, as the other steps use.
fn system_ease_out_animation(key_path: &str, start: f64, end: f64) -> Retained<CABasicAnimation> {
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(key_path)));
    set_range(&animation, start, end);
    // SAFETY: Core Animation defines the name before any code runs.
    animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
        kCAMediaTimingFunctionEaseOut
    })));
    animation
}

pub(super) fn set_range(animation: &CABasicAnimation, start: f64, end: f64) {
    let start = NSNumber::new_f64(start);
    let end = NSNumber::new_f64(end);
    // SAFETY: the opacity, the scale and a translation of the transform take a number.
    unsafe {
        animation.setFromValue(Some(&start));
        animation.setToValue(Some(&end));
    }
}

/// Starts `animation` at the media time `begin`, and keeps its first frame until then.
pub(super) fn start_later(animation: &CABasicAnimation, begin: f64) {
    animation.setBeginTime(begin);
    // SAFETY: Core Animation defines the fill mode before any code runs.
    animation.setFillMode(unsafe { kCAFillModeBackwards });
}

/// The ease-out curve of the welcome step.
pub(super) fn ease_out() -> Retained<CAMediaTimingFunction> {
    let [first_x, first_y, second_x, second_y] = EASE_OUT_POINTS;
    CAMediaTimingFunction::functionWithControlPoints(first_x, first_y, second_x, second_y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_step_of_the_window_shows_without_a_transition() {
        let transition = step_transition(None, SetupStep::Welcome, Motion::Full);

        assert_eq!(transition, None);
    }

    #[test]
    fn same_step_again_shows_without_a_transition() {
        let transition = step_transition(Some(SetupStep::Model), SetupStep::Model, Motion::Full);

        assert_eq!(transition, None);
    }

    #[test]
    fn next_step_slides_in_from_the_trailing_edge() {
        let transition = step_transition(Some(SetupStep::Sources), SetupStep::Permission, Motion::Full);

        assert_eq!(transition, Some(StepTransition::Slide(Edge::Trailing)));
    }

    #[test]
    fn step_before_slides_in_from_the_leading_edge() {
        let transition = step_transition(Some(SetupStep::Model), SetupStep::Sources, Motion::Full);

        assert_eq!(transition, Some(StepTransition::Slide(Edge::Leading)));
    }

    #[test]
    fn reduced_motion_only_fades_to_the_next_step() {
        let transition = step_transition(Some(SetupStep::Welcome), SetupStep::Model, Motion::Reduced);

        assert_eq!(transition, Some(StepTransition::Fade));
    }

    #[test]
    fn slide_from_the_trailing_edge_starts_to_the_right() {
        assert!(slide_start(Edge::Trailing) > 0.0);
    }

    #[test]
    fn slide_from_the_leading_edge_starts_to_the_left() {
        assert!(slide_start(Edge::Leading) < 0.0);
    }

    #[test]
    fn part_delays_stop_growing_after_the_fifth_part() {
        let delays = [4, 5, 9].map(step_part_delay);

        assert_eq!(delays, [160, 200, 200].map(Duration::from_millis));
    }

    #[test]
    fn intro_parts_start_in_reading_order() {
        let starts = [
            INTRO_ICON_START,
            INTRO_TITLE_START,
            INTRO_BODY_START,
            INTRO_CARD_START,
            INTRO_TYPING_START,
            INTRO_FOOTER_START,
        ];

        assert_eq!(starts, [120, 220, 290, 360, 520, 1100].map(Duration::from_millis));
    }

    #[test]
    fn intro_ends_at_1_4_s() {
        let end = INTRO_FOOTER_START + Duration::from_secs_f64(INTRO_FOOTER_SECONDS);

        assert_eq!(end, Duration::from_millis(1400));
    }

    #[test]
    fn intro_suggestion_waits_for_the_typed_word() {
        let starts = [0, 3].map(intro_suggestion_start);

        assert_eq!(starts, [720, 900].map(Duration::from_millis));
    }

    #[test]
    fn landing_translation_keeps_the_center() {
        let offset = landing_offset(CGSize::new(64.0, 40.0), 0.8);

        assert!((offset.width - 6.4).abs() < 1e-9 && (offset.height - 4.0).abs() < 1e-9);
    }

    #[test]
    fn nod_of_the_icon_comes_before_the_nod_of_the_button() {
        assert!(ICON_NOD.delay < BUTTON_NOD.delay);
    }
}
