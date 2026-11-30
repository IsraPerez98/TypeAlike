//! The motion of the setup window. A new step slides in from the side of the button that the user
//! pressed, and its parts fade in and rise one after the other. The first opening of the setup
//! plays an intro of about 2 s: the app icon lands, the title, the body and the demo rise, the demo
//! types, and the footer fades in last. The picture of the last step lands in a shorter way. With
//! Reduce Motion, a new step only fades in, with no part animation and no intro.

use std::cmp::Ordering;
use std::time::Duration;

use objc2::AllocAnyThread as _;
use objc2::rc::Retained;
use objc2_app_kit::{NSView, NSWorkspace};
use objc2_core_foundation::{CGFloat, CGSize};
use objc2_foundation::{NSNumber, NSString};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CAMediaTiming as _, CAMediaTimingFunction, CASpringAnimation,
    kCAFillModeBackwards, kCAMediaTimingFunctionEaseOut,
};
use typealike_core::setup::SetupStep;

const STEP_CHANGE_SECONDS: f64 = 0.3;
const SLIDE_DISTANCE: CGFloat = 24.0;
const SLIDE_KEY_PATH: &str = "transform.translation.x";
const SLIDE_ANIMATION_KEY: &str = "setupStepSlide";
const OPACITY_KEY_PATH: &str = "opacity";
const FADE_ANIMATION_KEY: &str = "setupStepFade";
const RISE_KEY_PATH: &str = "transform.translation.y";
const REVEAL_OPACITY_KEY: &str = "setupReveal.opacity";
const REVEAL_RISE_KEY: &str = "setupReveal.rise";
const LAND_SCALE_KEY: &str = "setupLand.scale";
const LAND_X_KEY: &str = "setupLand.x";
const LAND_Y_KEY: &str = "setupLand.y";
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

/// The wait for the open animation of the window before the intro starts.
const INTRO_START: Duration = Duration::from_millis(150);
const INTRO_TEXT_DELAY: Duration = Duration::from_millis(400);
const INTRO_PART_GAP: Duration = Duration::from_millis(120);
const INTRO_RISE: CGFloat = 16.0;
const INTRO_PART_SECONDS: f64 = 0.45;
const STEP_PART_GAP: Duration = Duration::from_millis(40);
/// The part after which the parts of a step start together, so the entrance ends in time.
const LAST_STAGGERED_PART: u32 = 5;
const STEP_RISE: CGFloat = 8.0;
const STEP_PART_SECONDS: f64 = 0.25;
const LANDING_BOUNCE: CGFloat = 0.2;
const INTRO_LANDING: Landing = Landing {
    scale: 0.6,
    rise: 24.0,
    seconds: 0.75,
    fade_seconds: 0.4,
};
const STEP_LANDING: Landing = Landing {
    scale: 0.8,
    rise: 0.0,
    seconds: 0.6,
    fade_seconds: 0.3,
};

/// When the demo of the intro types its first letter, after the window shows.
pub(super) const INTRO_TYPING_DELAY: Duration = INTRO_START.saturating_add(Duration::from_millis(1150));
/// When the footer of the intro fades in, after the window shows, while the demo types. Its fade
/// ends the intro, 2 s after the window shows.
pub(super) const INTRO_FOOTER_DELAY: Duration = INTRO_START.saturating_add(Duration::from_millis(1400));
pub(super) const INTRO_FOOTER_SECONDS: f64 = 0.45;
/// The fade of the download line of the footer when its state changes.
pub(super) const LINE_FADE_SECONDS: f64 = 0.25;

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

/// The pace of the entrance of the parts of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RevealTiming {
    /// The first opening of the setup while TypeAlike runs: slower, with a longer rise.
    Intro,
    /// A change of the step.
    Step,
}

impl RevealTiming {
    /// The time from now to the start of the part at `index`, in reading order.
    fn delay(self, index: usize) -> Duration {
        let index = u32::try_from(index).unwrap_or(u32::MAX);
        match (self, index) {
            (Self::Intro, 0) => INTRO_START,
            (Self::Intro, _) => INTRO_START
                .saturating_add(INTRO_TEXT_DELAY)
                .saturating_add(INTRO_PART_GAP.saturating_mul(index - 1)),
            (Self::Step, _) => STEP_PART_GAP.saturating_mul(index.min(LAST_STAGGERED_PART)),
        }
    }

    fn rise(self) -> CGFloat {
        match self {
            Self::Intro => INTRO_RISE,
            Self::Step => STEP_RISE,
        }
    }

    fn seconds(self) -> f64 {
        match self {
            Self::Intro => INTRO_PART_SECONDS,
            Self::Step => STEP_PART_SECONDS,
        }
    }

    fn landing(self) -> Landing {
        match self {
            Self::Intro => INTRO_LANDING,
            Self::Step => STEP_LANDING,
        }
    }
}

/// How a picture lands: it fades in, and grows from `scale` while it rises by `rise` points, on a
/// spring of the perceptual duration `seconds`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Landing {
    scale: CGFloat,
    rise: CGFloat,
    seconds: f64,
    fade_seconds: f64,
}

/// How the first part of a step, its picture, comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeroEntrance {
    /// It fades in and rises as the other parts.
    Rise,
    /// It fades in and grows from a smaller size on a soft spring. In the intro, it also rises.
    Land,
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

/// Animates the entrance of the new step in the layer-backed `view`, whose changes come in the same
/// pass of the run loop. The step before goes at once, so the two steps never show together.
pub(super) fn animate(view: &NSView, transition: StepTransition) {
    let Some(layer) = view.layer() else {
        return;
    };
    let (key, animation) = match transition {
        StepTransition::Fade => (FADE_ANIMATION_KEY, ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0)),
        StepTransition::Slide(edge) => (
            SLIDE_ANIMATION_KEY,
            ease_out_animation(SLIDE_KEY_PATH, slide_start(edge), 0.0),
        ),
    };
    animation.setDuration(STEP_CHANGE_SECONDS);
    layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
}

/// Fades in and raises each of the `parts` in reading order, at the pace of `timing`. The first
/// part comes in as `hero` says. A part stays hidden until its start.
pub(super) fn reveal(parts: &[&NSView], timing: RevealTiming, hero: HeroEntrance) {
    let now = CACurrentMediaTime();
    for (index, part) in parts.iter().enumerate() {
        let begin = now + timing.delay(index).as_secs_f64();
        if index == 0 && hero == HeroEntrance::Land {
            land(part, begin, timing.landing());
        } else {
            rise(part, begin, timing);
        }
    }
}

/// Fades in `view` from `delay` after now for `seconds`. It stays hidden until its start.
pub(super) fn fade_in(view: &NSView, delay: Duration, seconds: f64) {
    let Some(layer) = view.layer() else {
        return;
    };
    let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
    fade.setDuration(seconds);
    start_later(&fade, CACurrentMediaTime() + delay.as_secs_f64());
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

fn rise(part: &NSView, begin: f64, timing: RevealTiming) {
    let Some(layer) = part.layer() else {
        return;
    };
    for (key, animation) in [
        (REVEAL_OPACITY_KEY, ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0)),
        (
            REVEAL_RISE_KEY,
            ease_out_animation(RISE_KEY_PATH, below(part, timing.rise()), 0.0),
        ),
    ] {
        animation.setDuration(timing.seconds());
        start_later(&animation, begin);
        layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
    }
}

/// The vertical offset in points of `part` at `distance` below its place. A superview that counts
/// its y axis down gives a positive offset.
fn below(part: &NSView, distance: CGFloat) -> CGFloat {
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
        (LAND_SCALE_KEY, "transform.scale", landing.scale, 1.0),
        (LAND_X_KEY, SLIDE_KEY_PATH, offset.width, 0.0),
        (
            LAND_Y_KEY,
            RISE_KEY_PATH,
            offset.height + below(view, landing.rise),
            0.0,
        ),
    ] {
        let spring = CASpringAnimation::initWithPerceptualDuration_bounce(
            CASpringAnimation::alloc(),
            landing.seconds,
            LANDING_BOUNCE,
        );
        spring.setKeyPath(Some(&NSString::from_str(key_path)));
        set_range(&spring, start, end);
        spring.setDuration(spring.settlingDuration());
        start_later(&spring, begin);
        layer.addAnimation_forKey(&spring, Some(&NSString::from_str(key)));
    }
    let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
    fade.setDuration(landing.fade_seconds);
    start_later(&fade, begin);
    layer.addAnimation_forKey(&fade, Some(&NSString::from_str(REVEAL_OPACITY_KEY)));
}

/// The translation that keeps the center of a layer of `size` in place at the start of a landing
/// from `scale`. The anchor of the layer of a view is a corner, so a scale alone moves the center.
fn landing_offset(size: CGSize, scale: CGFloat) -> CGSize {
    let share = (1.0 - scale) / 2.0;
    CGSize::new(size.width * share, size.height * share)
}

/// An animation of the number at `key_path` from `start` to `end`, which starts fast and ends slow.
fn ease_out_animation(key_path: &str, start: f64, end: f64) -> Retained<CABasicAnimation> {
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(key_path)));
    set_range(&animation, start, end);
    animation.setTimingFunction(Some(&ease_out()));
    animation
}

fn set_range(animation: &CABasicAnimation, start: f64, end: f64) {
    let start = NSNumber::new_f64(start);
    let end = NSNumber::new_f64(end);
    // SAFETY: the opacity, the scale and a translation of the transform take a number.
    unsafe {
        animation.setFromValue(Some(&start));
        animation.setToValue(Some(&end));
    }
}

/// Starts `animation` at the media time `begin`, and keeps its first frame until then.
fn start_later(animation: &CABasicAnimation, begin: f64) {
    animation.setBeginTime(begin);
    // SAFETY: Core Animation defines the fill mode before any code runs.
    animation.setFillMode(unsafe { kCAFillModeBackwards });
}

fn ease_out() -> Retained<CAMediaTimingFunction> {
    // SAFETY: Core Animation defines the name before any code runs.
    CAMediaTimingFunction::functionWithName(unsafe { kCAMediaTimingFunctionEaseOut })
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
        let delays = [4, 5, 9].map(|index| RevealTiming::Step.delay(index));

        assert_eq!(delays, [160, 200, 200].map(Duration::from_millis));
    }

    #[test]
    fn intro_icon_title_body_and_demo_start_in_reading_order() {
        let delays = [0, 1, 2, 3].map(|index| RevealTiming::Intro.delay(index));

        assert_eq!(delays, [150, 550, 670, 790].map(Duration::from_millis));
    }

    #[test]
    fn intro_demo_types_after_its_box_shows_and_before_the_footer_fades_in() {
        let demo_shown = RevealTiming::Intro
            .delay(3)
            .saturating_add(Duration::from_secs_f64(INTRO_PART_SECONDS));

        assert!(demo_shown < INTRO_TYPING_DELAY && INTRO_TYPING_DELAY < INTRO_FOOTER_DELAY);
    }

    #[test]
    fn intro_ends_when_the_footer_fade_ends_after_2_s() {
        let end = INTRO_FOOTER_DELAY.as_secs_f64() + INTRO_FOOTER_SECONDS;

        assert!((end - 2.0).abs() < 1e-9);
    }

    #[test]
    fn intro_icon_lands_from_lower_and_smaller_than_the_check_of_the_last_step() {
        let (intro, step) = (RevealTiming::Intro.landing(), RevealTiming::Step.landing());

        assert!(intro.scale < step.scale && intro.rise > step.rise);
    }

    #[test]
    fn landing_translation_keeps_the_center() {
        let offset = landing_offset(CGSize::new(64.0, 40.0), 0.8);

        assert!((offset.width - 6.4).abs() < 1e-9 && (offset.height - 4.0).abs() < 1e-9);
    }
}
