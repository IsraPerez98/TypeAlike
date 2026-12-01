//! The column at the trailing edge of the practice card: the key cap of Tab, which goes down with
//! the real key and breathes when the user waits, and the accent check that draws itself when the
//! user finishes the practice. Assistive technology skips the column, because the hint below the
//! card tells the same.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAccessibility as _, NSBox, NSBoxType, NSColor, NSFont, NSFontWeightMedium, NSImage,
    NSImageSymbolConfiguration, NSImageView, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultHigh, NSLayoutPriorityRequired, NSStackView, NSTextField, NSTitlePosition,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_core_foundation::{CFRetained, CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGMutablePath, CGPath};
use objc2_foundation::{NSArray, NSEdgeInsets, NSSize, NSString, NSTimer};
use objc2_quartz_core::{
    CABasicAnimation, CACurrentMediaTime, CAKeyframeAnimation, CAMediaTiming as _, CAMediaTimingFunction,
    CAShapeLayer, CATransition, kCAFillModeBoth, kCALineCapRound, kCALineJoinRound,
    kCAMediaTimingFunctionEaseIn, kCAMediaTimingFunctionEaseInEaseOut, kCATransitionFade,
};

use typealike_core::setup::{Practice, PracticePhase};

use crate::settings::controls::{hide_from_accessibility, label, symbol};
use crate::settings::layout::stack;
use crate::settings::setup::motion::{
    Motion, OPACITY_KEY_PATH, RISE_KEY_PATH, SCALE_KEY_PATH, Spring, below, ease_out, ease_out_animation,
    keyframes, landing_offset, set_range, spring_animation, start_later,
};
use crate::settings::setup::practice::timeline::{is_key_release_due, key_press_timeout, key_release_delay};

const CAP_HEIGHT: CGFloat = 30.0;
const CAP_MIN_WIDTH: CGFloat = 48.0;
const CAP_CORNER_RADIUS: CGFloat = 7.0;
const CAP_BORDER_WIDTH: CGFloat = 1.0;
const CAP_INSETS: NSEdgeInsets = NSEdgeInsets {
    top: 0.0,
    left: 10.0,
    bottom: 0.0,
    right: 10.0,
};
const CAP_SPACING: CGFloat = 4.0;
const CAP_SYMBOL: &str = "arrow.right.to.line";
const CAP_SYMBOL_SIZE: CGFloat = 11.0;
const CAP_FONT_SIZE: CGFloat = 12.0;
/// The lip below the key cap, which shows that the key can go down.
const LIP_DROP: CGFloat = 1.5;
const LIP_OPACITY: CGFloat = 0.25;
const PRESSED_SCALE: CGFloat = 0.92;
const RELEASE_SPRING: Spring = Spring {
    seconds: 0.3,
    bounce: 0.35,
};
const RELEASE_COLOR_SECONDS: f64 = 0.15;
const ARRIVAL_SCALE: CGFloat = 0.85;
const ARRIVAL_SPRING: Spring = Spring {
    seconds: 0.35,
    bounce: 0.3,
};
const ARRIVAL_FADE_SECONDS: f64 = 0.16;
const STILL_FADE_SECONDS: f64 = 0.2;
const OFF_LEAVE: Leave = Leave {
    scale: 0.9,
    seconds: 0.12,
};
const DONE_LEAVE: Leave = Leave {
    scale: 0.6,
    seconds: 0.14,
};
const BREATH_SCALE: CGFloat = 1.06;
const BREATH_SECONDS: f64 = 1.2;
const BREATHS: f32 = 2.0;
const GLOW_RADIUS: CGFloat = 6.0;
const GLOW_PEAK: f64 = 0.5;
const BADGE_SIZE: CGFloat = 26.0;
const CHECK_LINE_WIDTH: CGFloat = 2.5;
/// The points of the check mark in the badge, from its start through its corner to its end, with
/// the y axis up.
const CHECK_POINTS: [(CGFloat, CGFloat); 3] = [(8.0, 13.4), (11.6, 9.8), (18.3, 16.6)];
const DISC_START_SCALE: f64 = 0.3;
const DISC_SPRING: Spring = Spring {
    seconds: 0.45,
    bounce: 0.35,
};
const DISC_DELAY: Duration = Duration::from_millis(60);
const DISC_FADE_SECONDS: f64 = 0.12;
const MARK_DELAY: Duration = Duration::from_millis(180);
const MARK_SECONDS: f64 = 0.28;
const BADGE_LEAVE_SECONDS: f64 = 0.16;
/// A hold that lasts as long as any key press.
const HOLD_SECONDS: f64 = 3600.0;
const PRESS_KEYS: [&str; 3] = ["setupKey.scale", "setupKey.x", "setupKey.y"];
const KEY_ARRIVAL_KEYS: [&str; 4] = [
    "setupKeyArrival.opacity",
    "setupKeyArrival.scale",
    "setupKeyArrival.x",
    "setupKeyArrival.y",
];

/// How the key cap leaves: it fades out while it shrinks to `scale` over `seconds`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Leave {
    scale: CGFloat,
    seconds: f64,
}

/// Why the key cap leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyExit {
    /// The suggestion hid after another letter.
    SuggestionHidden,
    /// The user finished the practice, and the check takes the place of the key cap.
    Finished,
}

/// The column of the key cap and the check, which stays as wide as its widest part.
#[derive(Debug)]
pub(super) struct KeyColumn {
    pub(super) root: Retained<NSView>,
    pub(super) key_cap: Rc<KeyCap>,
    pub(super) check: CheckBadge,
}

impl KeyColumn {
    /// Shows at once the part of the column that `practice` has: the key cap while a suggestion
    /// shows, the check after the user finished it, else nothing.
    pub(super) fn show_phase(&self, practice: &Practice) {
        let has_key_cap = practice.suggestion.is_some();
        self.key_cap
            .root
            .setAlphaValue(if has_key_cap { 1.0 } else { 0.0 });
        if practice.phase == PracticePhase::Done {
            self.check.show();
        } else {
            self.check.root.setAlphaValue(0.0);
        }
    }

    pub(super) fn new(main_thread: MainThreadMarker) -> Self {
        let root = NSView::new(main_thread);
        root.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.setWantsLayer(true);
        let key_cap = Rc::new(KeyCap::new(main_thread));
        let check = CheckBadge::new(main_thread);
        for part in [&*key_cap.root, &*check.root] {
            root.addSubview(part);
            part.setTranslatesAutoresizingMaskIntoConstraints(false);
            NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
                part.centerXAnchor()
                    .constraintEqualToAnchor(&root.centerXAnchor()),
                part.centerYAnchor()
                    .constraintEqualToAnchor(&root.centerYAnchor()),
            ]));
        }
        Self { root, key_cap, check }
    }
}

/// The key cap of Tab: a lip, the cap over it, and a glow behind them for the idle hint. The
/// press state follows the real key, so the view keeps it, not core.
#[derive(Debug)]
pub(super) struct KeyCap {
    root: Retained<NSView>,
    cap: Retained<NSBox>,
    lip: Retained<NSBox>,
    glow: Retained<NSView>,
    symbol: Retained<NSImageView>,
    label: Retained<NSTextField>,
    pressed_at: Cell<Option<Instant>>,
    release_timer: RefCell<Option<Retained<NSTimer>>>,
}

impl KeyCap {
    fn new(main_thread: MainThreadMarker) -> Self {
        let root = NSView::new(main_thread);
        root.setWantsLayer(true);
        let glow = NSView::new(main_thread);
        glow.setWantsLayer(true);
        let lip = rounded_box(main_thread);
        lip.setFillColor(&NSColor::shadowColor().colorWithAlphaComponent(LIP_OPACITY));
        let cap = rounded_box(main_thread);
        cap.setBorderWidth(CAP_BORDER_WIDTH);
        let symbol = NSImageView::new(main_thread);
        symbol.setImage(self::symbol_image().as_deref());
        symbol.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                CAP_SYMBOL_SIZE,
                // SAFETY: the weight is a constant of AppKit.
                unsafe { NSFontWeightMedium },
            ),
        ));
        symbol.setAccessibilityElement(false);
        // SAFETY: the weight is a constant of AppKit.
        let label = label(
            &NSFont::systemFontOfSize_weight(CAP_FONT_SIZE, unsafe { NSFontWeightMedium }),
            main_thread,
        );
        hide_from_accessibility(&label);
        let content = stack(
            NSUserInterfaceLayoutOrientation::Horizontal,
            CAP_SPACING,
            CAP_INSETS,
            main_thread,
        );
        content.addArrangedSubview(&symbol);
        content.addArrangedSubview(&label);
        cap.setContentView(Some(&content));
        let views: [&NSView; 3] = [&glow, &lip, &cap];
        for view in views {
            root.addSubview(view);
            view.setTranslatesAutoresizingMaskIntoConstraints(false);
        }
        layout_key_cap(&root, &cap, &lip, &glow, &content);
        root.setAccessibilityElement(false);
        let key_cap = Self {
            root,
            cap,
            lip,
            glow,
            symbol,
            label,
            pressed_at: Cell::new(None),
            release_timer: RefCell::new(None),
        };
        key_cap.show_rest_colors();
        key_cap
    }

    /// Shows `name` on the key cap.
    pub(super) fn set_label(&self, name: &str) {
        self.label.setStringValue(&NSString::from_str(name));
    }

    /// Puts the key cap down at once, as the real key goes down. It goes up after the key up, or
    /// without one after a timeout.
    pub(super) fn press(self: &Rc<Self>) {
        self.cancel_release();
        let key_cap = Rc::clone(self);
        *self.release_timer.borrow_mut() =
            Some(one_shot(key_press_timeout(), move || key_cap.release_when_due()));
        if self.pressed_at.get().is_some() {
            return;
        }
        self.pressed_at.set(Some(Instant::now()));
        self.cap.setFillColor(&NSColor::controlAccentColor());
        let pressed_text = NSColor::alternateSelectedControlTextColor();
        self.symbol.setContentTintColor(Some(&pressed_text));
        self.label.setTextColor(Some(&pressed_text));
        if Motion::of_system() == Motion::Reduced {
            return;
        }
        self.lip.setAlphaValue(0.0);
        self.hold_pressed_place();
    }

    /// Puts the key cap up after the key up of Tab, once it stayed down long enough to show.
    pub(super) fn key_up(self: &Rc<Self>) {
        let Some(pressed_at) = self.pressed_at.get() else {
            return;
        };
        let delay = key_release_delay(pressed_at.elapsed());
        if delay.is_zero() {
            self.release();
            return;
        }
        self.cancel_release();
        let key_cap = Rc::clone(self);
        *self.release_timer.borrow_mut() = Some(one_shot(delay, move || key_cap.release()));
    }

    /// Puts the key cap up when its press timed out without a key up.
    fn release_when_due(&self) {
        if self
            .pressed_at
            .get()
            .is_some_and(|pressed_at| is_key_release_due(pressed_at.elapsed()))
        {
            self.release();
        }
    }

    /// Puts the key cap up: it springs back, and its colors fade back.
    pub(super) fn release(&self) {
        self.cancel_release();
        if self.pressed_at.take().is_none() {
            return;
        }
        if let Some(layer) = self.cap.layer() {
            layer.addAnimation_forKey(
                &color_fade(RELEASE_COLOR_SECONDS),
                Some(&NSString::from_str("setupKey.colors")),
            );
        }
        self.show_rest_colors();
        if Motion::of_system() == Motion::Reduced {
            return;
        }
        self.lip.setAlphaValue(1.0);
        fade_in_now(&self.lip, RELEASE_COLOR_SECONDS);
        let Some(layer) = self.cap.layer() else {
            return;
        };
        let offset = self.pressed_offset();
        for (key, key_path, start, end) in [
            (PRESS_KEYS[0], SCALE_KEY_PATH, PRESSED_SCALE, 1.0),
            (PRESS_KEYS[1], "transform.translation.x", offset.width, 0.0),
            (PRESS_KEYS[2], RISE_KEY_PATH, offset.height, 0.0),
        ] {
            layer.addAnimation_forKey(
                &spring_animation(key_path, start, end, RELEASE_SPRING),
                Some(&NSString::from_str(key)),
            );
        }
    }

    /// Stops the press and its release at once, such as when the key cap leaves.
    fn stop_press(&self) {
        self.cancel_release();
        self.pressed_at.set(None);
        if let Some(layer) = self.cap.layer() {
            for key in PRESS_KEYS {
                layer.removeAnimationForKey(&NSString::from_str(key));
            }
        }
        self.lip.setAlphaValue(1.0);
        self.show_rest_colors();
    }

    /// Brings the key cap in from `delay` after now: it fades in, and with full motion it grows
    /// on a spring. It stays hidden until its start.
    pub(super) fn arrive(&self, delay: Duration, motion: Motion) {
        self.root.setAlphaValue(1.0);
        let Some(layer) = self.root.layer() else {
            return;
        };
        let begin = CACurrentMediaTime() + delay.as_secs_f64();
        let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
        fade.setDuration(match motion {
            Motion::Full => ARRIVAL_FADE_SECONDS,
            Motion::Reduced => STILL_FADE_SECONDS,
        });
        start_later(&fade, begin);
        layer.addAnimation_forKey(&fade, Some(&NSString::from_str(KEY_ARRIVAL_KEYS[0])));
        if motion == Motion::Reduced {
            return;
        }
        let offset = landing_offset(self.root.bounds().size, ARRIVAL_SCALE);
        for (key, key_path, start) in [
            (KEY_ARRIVAL_KEYS[1], SCALE_KEY_PATH, ARRIVAL_SCALE),
            (KEY_ARRIVAL_KEYS[2], "transform.translation.x", offset.width),
            (KEY_ARRIVAL_KEYS[3], RISE_KEY_PATH, offset.height),
        ] {
            let spring = spring_animation(
                key_path,
                start,
                if key_path == SCALE_KEY_PATH { 1.0 } else { 0.0 },
                ARRIVAL_SPRING,
            );
            start_later(&spring, begin);
            layer.addAnimation_forKey(&spring, Some(&NSString::from_str(key)));
        }
    }

    /// Ends the arrival of the key cap at once.
    pub(super) fn end_arrival(&self) {
        if let Some(layer) = self.root.layer() {
            for key in KEY_ARRIVAL_KEYS {
                layer.removeAnimationForKey(&NSString::from_str(key));
            }
        }
    }

    /// Takes the key cap away for `exit`: it fades out, and with full motion it shrinks.
    pub(super) fn leave(&self, exit: KeyExit, motion: Motion) {
        self.stop_press();
        self.end_arrival();
        self.root.setAlphaValue(0.0);
        let Some(layer) = self.root.layer() else {
            return;
        };
        let leave = match exit {
            KeyExit::SuggestionHidden => OFF_LEAVE,
            KeyExit::Finished => DONE_LEAVE,
        };
        let (scale, seconds) = match (motion, exit) {
            (Motion::Full, _) => (leave.scale, leave.seconds),
            (Motion::Reduced, KeyExit::Finished) => (1.0, STILL_FADE_SECONDS),
            (Motion::Reduced, KeyExit::SuggestionHidden) => (1.0, leave.seconds),
        };
        let offset = landing_offset(self.root.bounds().size, scale);
        for (key, key_path, start, end) in [
            ("setupKeyLeave.opacity", OPACITY_KEY_PATH, 1.0, 0.0),
            ("setupKeyLeave.scale", SCALE_KEY_PATH, 1.0, scale),
            ("setupKeyLeave.x", "transform.translation.x", 0.0, offset.width),
            ("setupKeyLeave.y", RISE_KEY_PATH, 0.0, offset.height),
        ] {
            let animation = ease_in_animation(key_path, start, end);
            animation.setDuration(seconds);
            layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
        }
    }

    /// Breathes twice to remind the user of the key: the key cap grows a little and glows in the
    /// accent color. With reduced motion, its border turns to the accent color instead.
    pub(super) fn breathe(&self, motion: Motion) {
        if motion == Motion::Reduced {
            self.cap.setBorderColor(&NSColor::controlAccentColor());
            return;
        }
        if let Some(glow) = self.glow.layer() {
            let bounds = self.glow.bounds();
            // SAFETY: the transform is null, which CGPath allows.
            let path = unsafe {
                CGPath::with_rounded_rect(bounds, CAP_CORNER_RADIUS, CAP_CORNER_RADIUS, std::ptr::null())
            };
            glow.setShadowPath(Some(&*path));
            let accent = NSColor::controlAccentColor().CGColor();
            glow.setShadowColor(Some(&*accent));
            glow.setShadowRadius(GLOW_RADIUS);
            glow.setShadowOffset(CGSize::ZERO);
            let animation = breath("shadowOpacity", &[0.0, GLOW_PEAK, 0.0]);
            glow.addAnimation_forKey(&animation, Some(&NSString::from_str("setupKeyBreath.glow")));
        }
        let Some(layer) = self.root.layer() else {
            return;
        };
        let offset = landing_offset(self.root.bounds().size, BREATH_SCALE);
        for (key, key_path, peak) in [
            ("setupKeyBreath.scale", SCALE_KEY_PATH, BREATH_SCALE),
            ("setupKeyBreath.x", "transform.translation.x", offset.width),
            ("setupKeyBreath.y", RISE_KEY_PATH, offset.height),
        ] {
            let rest = if key_path == SCALE_KEY_PATH { 1.0 } else { 0.0 };
            layer.addAnimation_forKey(
                &breath(key_path, &[rest, peak, rest]),
                Some(&NSString::from_str(key)),
            );
        }
    }

    /// Ends the reminder of reduced motion: the border of the key cap takes its color again.
    pub(super) fn clear_reminder(&self) {
        if self.pressed_at.get().is_none() {
            self.cap.setBorderColor(&NSColor::separatorColor());
        }
    }

    /// The time of one breath of the idle hint.
    pub(super) fn breath_time() -> Duration {
        Duration::from_secs_f64(BREATH_SECONDS)
    }

    /// Shows the colors of the key cap at rest, also after a reminder of reduced motion.
    fn show_rest_colors(&self) {
        self.cap.setFillColor(&NSColor::controlColor());
        self.cap.setBorderColor(&NSColor::separatorColor());
        let text = NSColor::labelColor();
        self.symbol.setContentTintColor(Some(&text));
        self.label.setTextColor(Some(&text));
    }

    /// Holds the cap smaller and lower, around its center, until the release.
    fn hold_pressed_place(&self) {
        let Some(layer) = self.cap.layer() else {
            return;
        };
        let offset = self.pressed_offset();
        for (key, key_path, value) in [
            (PRESS_KEYS[0], SCALE_KEY_PATH, PRESSED_SCALE),
            (PRESS_KEYS[1], "transform.translation.x", offset.width),
            (PRESS_KEYS[2], RISE_KEY_PATH, offset.height),
        ] {
            let hold = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(key_path)));
            set_range(&hold, value, value);
            hold.setDuration(HOLD_SECONDS);
            // SAFETY: Core Animation defines the fill mode before any code runs.
            hold.setFillMode(unsafe { kCAFillModeBoth });
            hold.setRemovedOnCompletion(false);
            layer.addAnimation_forKey(&hold, Some(&NSString::from_str(key)));
        }
    }

    /// The translation of the pressed cap: the scale around its center, and the drop onto its lip.
    fn pressed_offset(&self) -> CGSize {
        let offset = landing_offset(self.cap.bounds().size, PRESSED_SCALE);
        CGSize::new(offset.width, offset.height + below(&self.cap, LIP_DROP))
    }

    fn cancel_release(&self) {
        if let Some(timer) = self.release_timer.borrow_mut().take() {
            timer.invalidate();
        }
    }
}

/// The accent check that takes the place of the key cap when the user finishes the practice: a
/// disc that grows in, and a check mark that draws itself.
#[derive(Debug)]
pub(super) struct CheckBadge {
    root: Retained<NSView>,
    disc: Retained<CAShapeLayer>,
    mark: Retained<CAShapeLayer>,
}

impl CheckBadge {
    fn new(main_thread: MainThreadMarker) -> Self {
        let root = NSView::new(main_thread);
        root.setWantsLayer(true);
        root.setAccessibilityElement(false);
        NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
            root.widthAnchor().constraintEqualToConstant(BADGE_SIZE),
            root.heightAnchor().constraintEqualToConstant(BADGE_SIZE),
        ]));
        let bounds = CGRect::new(CGPoint::ZERO, CGSize::new(BADGE_SIZE, BADGE_SIZE));
        let disc = CAShapeLayer::new();
        disc.setFrame(bounds);
        // SAFETY: the transform is null, which CGPath allows.
        let disc_path = unsafe { CGPath::with_ellipse_in_rect(bounds, std::ptr::null()) };
        disc.setPath(Some(&*disc_path));
        let mark = CAShapeLayer::new();
        mark.setFrame(bounds);
        let mark_path = check_path();
        mark.setPath(Some(&**mark_path));
        mark.setFillColor(None);
        mark.setLineWidth(CHECK_LINE_WIDTH);
        // SAFETY: Core Animation defines the names before any code runs.
        unsafe {
            mark.setLineCap(kCALineCapRound);
            mark.setLineJoin(kCALineJoinRound);
        }
        if let Some(layer) = root.layer() {
            layer.addSublayer(&disc);
            layer.addSublayer(&mark);
        }
        root.setAlphaValue(0.0);
        Self { root, disc, mark }
    }

    /// Shows the check at once, in the accent color of now.
    fn show(&self) {
        let accent = NSColor::controlAccentColor().CGColor();
        let check = NSColor::alternateSelectedControlTextColor().CGColor();
        self.disc.setFillColor(Some(&*accent));
        self.mark.setStrokeColor(Some(&*check));
        self.root.setAlphaValue(1.0);
    }

    /// Brings the check in: with full motion, the disc grows on a spring and the check mark draws
    /// itself. With reduced motion, the check fades in.
    pub(super) fn arrive(&self, motion: Motion) {
        self.show();
        if motion == Motion::Reduced {
            fade_in_now(&self.root, STILL_FADE_SECONDS);
            return;
        }
        let now = CACurrentMediaTime();
        let disc_begin = now + DISC_DELAY.as_secs_f64();
        let grow = spring_animation(SCALE_KEY_PATH, DISC_START_SCALE, 1.0, DISC_SPRING);
        start_later(&grow, disc_begin);
        self.disc
            .addAnimation_forKey(&grow, Some(&NSString::from_str("setupCheck.grow")));
        let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
        fade.setDuration(DISC_FADE_SECONDS);
        start_later(&fade, disc_begin);
        self.disc
            .addAnimation_forKey(&fade, Some(&NSString::from_str("setupCheck.fade")));
        let draw = ease_out_animation("strokeEnd", 0.0, 1.0);
        draw.setDuration(MARK_SECONDS);
        start_later(&draw, now + MARK_DELAY.as_secs_f64());
        self.mark
            .addAnimation_forKey(&draw, Some(&NSString::from_str("setupCheck.draw")));
    }

    /// Takes the check away: it fades out.
    pub(super) fn leave(&self) {
        self.root.setAlphaValue(0.0);
        let Some(layer) = self.root.layer() else {
            return;
        };
        let fade = ease_in_animation(OPACITY_KEY_PATH, 1.0, 0.0);
        fade.setDuration(BADGE_LEAVE_SECONDS);
        layer.addAnimation_forKey(&fade, Some(&NSString::from_str("setupCheck.leave")));
    }
}

/// The check mark through `CHECK_POINTS`.
fn check_path() -> CFRetained<CGMutablePath> {
    let path = CGMutablePath::new();
    let [(start_x, start_y), (corner_x, corner_y), (end_x, end_y)] = CHECK_POINTS;
    // SAFETY: the transforms are null, which CGPath allows.
    unsafe {
        CGMutablePath::move_to_point(Some(&path), std::ptr::null(), start_x, start_y);
        CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), corner_x, corner_y);
        CGMutablePath::add_line_to_point(Some(&path), std::ptr::null(), end_x, end_y);
    }
    path
}

/// A rounded box without a title, for the cap and its lip.
fn rounded_box(main_thread: MainThreadMarker) -> Retained<NSBox> {
    let rounded = NSBox::new(main_thread);
    rounded.setBoxType(NSBoxType::Custom);
    rounded.setTitlePosition(NSTitlePosition::NoTitle);
    rounded.setBorderWidth(0.0);
    rounded.setContentViewMargins(NSSize::ZERO);
    rounded.setCornerRadius(CAP_CORNER_RADIUS);
    rounded.setAccessibilityElement(false);
    rounded
}

/// Puts the cap at the top of `root`, the lip and the glow at the place of the cap, the lip a
/// little lower, and the content in the middle of the cap.
fn layout_key_cap(root: &NSView, cap: &NSBox, lip: &NSBox, glow: &NSView, content: &NSStackView) {
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    for orientation in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        content.setContentHuggingPriority_forOrientation(NSLayoutPriorityDefaultHigh, orientation);
        content.setContentCompressionResistancePriority_forOrientation(NSLayoutPriorityRequired, orientation);
    }
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        cap.topAnchor().constraintEqualToAnchor(&root.topAnchor()),
        cap.leadingAnchor().constraintEqualToAnchor(&root.leadingAnchor()),
        cap.trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        cap.heightAnchor().constraintEqualToConstant(CAP_HEIGHT),
        cap.widthAnchor()
            .constraintGreaterThanOrEqualToConstant(CAP_MIN_WIDTH),
        root.bottomAnchor()
            .constraintEqualToAnchor_constant(&cap.bottomAnchor(), LIP_DROP),
        content
            .centerXAnchor()
            .constraintEqualToAnchor(&cap.centerXAnchor()),
        content
            .centerYAnchor()
            .constraintEqualToAnchor(&cap.centerYAnchor()),
        content
            .widthAnchor()
            .constraintLessThanOrEqualToAnchor(&cap.widthAnchor()),
        cap.widthAnchor()
            .constraintGreaterThanOrEqualToAnchor(&content.widthAnchor()),
        lip.leadingAnchor().constraintEqualToAnchor(&cap.leadingAnchor()),
        lip.trailingAnchor()
            .constraintEqualToAnchor(&cap.trailingAnchor()),
        lip.heightAnchor().constraintEqualToAnchor(&cap.heightAnchor()),
        lip.bottomAnchor().constraintEqualToAnchor(&root.bottomAnchor()),
        glow.leadingAnchor().constraintEqualToAnchor(&cap.leadingAnchor()),
        glow.trailingAnchor()
            .constraintEqualToAnchor(&cap.trailingAnchor()),
        glow.topAnchor().constraintEqualToAnchor(&cap.topAnchor()),
        glow.bottomAnchor().constraintEqualToAnchor(&cap.bottomAnchor()),
    ]));
}

fn symbol_image() -> Option<Retained<NSImage>> {
    symbol(CAP_SYMBOL, "")
}

/// A keyframe animation of one breath of the idle hint through `values`, twice.
fn breath(key_path: &str, values: &[f64]) -> Retained<CAKeyframeAnimation> {
    let animation = keyframes(key_path, values, &[0.0, 0.5, 1.0]);
    // SAFETY: Core Animation defines the name before any code runs.
    let curve = CAMediaTimingFunction::functionWithName(unsafe { kCAMediaTimingFunctionEaseInEaseOut });
    animation.setTimingFunctions(Some(&NSArray::from_retained_slice(&[curve.clone(), curve])));
    animation.setDuration(BREATH_SECONDS);
    animation.setRepeatCount(BREATHS);
    animation
}

/// A cross-fade of the content of a layer over `seconds`, for a change of its colors.
fn color_fade(seconds: f64) -> Retained<CATransition> {
    let transition = CATransition::new();
    // SAFETY: Core Animation defines the type before any code runs.
    transition.setType(unsafe { kCATransitionFade });
    transition.setDuration(seconds);
    transition.setTimingFunction(Some(&ease_out()));
    transition
}

/// Fades in `view` from now over `seconds`.
fn fade_in_now(view: &NSView, seconds: f64) {
    let Some(layer) = view.layer() else {
        return;
    };
    let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
    fade.setDuration(seconds);
    layer.addAnimation_forKey(&fade, Some(&NSString::from_str("setupKey.fadeIn")));
}

/// An animation of the number at `key_path` from `start` to `end` that starts slow, for a part
/// that leaves.
fn ease_in_animation(key_path: &str, start: f64, end: f64) -> Retained<CABasicAnimation> {
    let animation = CABasicAnimation::animationWithKeyPath(Some(&NSString::from_str(key_path)));
    set_range(&animation, start, end);
    // SAFETY: Core Animation defines the name before any code runs.
    animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
        kCAMediaTimingFunctionEaseIn
    })));
    animation
}

/// A timer that runs `action` once after `delay`.
fn one_shot(delay: Duration, action: impl Fn() + 'static) -> Retained<NSTimer> {
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| action());
    // SAFETY: the timer runs the block on the run loop of the main thread, where the block was
    // made, so the block never crosses a thread.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(delay.as_secs_f64(), false, &block) }
}
