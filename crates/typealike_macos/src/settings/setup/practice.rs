//! The practice of Tab on the welcome step: a card with a text field and the key cap of Tab, and a
//! hint below it. The field shows the start text, the caret and the gray suggestion, and the user
//! presses Tab to type the suggestion word by word. Core owns the text and the phase. This view
//! only renders them, and picks the effects of each render from the change between the view
//! before and the new one: the arrival of the suggestion, each accepted word, a suggestion that
//! hides or comes back, the success and the idle hint. A render that changes nothing starts no
//! effect and stops none.

mod field;
mod key_column;
mod letters;
mod timeline;

use std::cell::Cell;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2_app_kit::{
    NSAccessibility as _, NSAccessibilityAnnouncementKey, NSAccessibilityAnnouncementRequestedNotification,
    NSAccessibilityPostNotificationWithUserInfo, NSAccessibilityPriorityKey, NSAccessibilityPriorityLevel,
    NSBorderType, NSBox, NSBoxType, NSButton, NSColor, NSFont, NSLayoutConstraint, NSScrollView,
    NSTextAlignment, NSTextField, NSTitlePosition, NSView,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSRange, NSSize, NSString, NSTimer};
use objc2_quartz_core::{
    CACurrentMediaTime, CAMediaTiming as _, CATransition, kCAFillModeBackwards, kCATransitionFade,
};
use typealike_core::key::{Key, Press};
use typealike_core::localization::UiLanguage;
use typealike_core::setup::{Practice, PracticePhase};

use crate::color::dynamic_color;
use crate::settings::controls::{push_button, secondary_wrapping_label, show_push_button};
use crate::settings::setup::motion::{
    INTRO_TYPING_START, Motion, OPACITY_KEY_PATH, RISE_KEY_PATH, below, ease_out, ease_out_animation,
    intro_suggestion_start, start_later,
};
use crate::settings::setup::practice::field::{PracticeField, TabTarget};
use crate::settings::setup::practice::key_column::{KeyCap, KeyColumn, KeyExit};
use crate::settings::setup::practice::letters::{
    LetterEffect, LetterLook, ScheduledEffect, Tail, letter_looks, letters_left_to_type,
};
use crate::settings::setup::practice::timeline::{ghost_opacity, idle_hint_due, idle_hint_wait, reveal_time};
use crate::settings::{ActionTarget, Binder};

/// The time between two frames of the letter effects, about one frame of the display.
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const CARD_WIDTH: CGFloat = 480.0;
/// Three lines of the text of the field and the insets of the card.
const CARD_HEIGHT: CGFloat = 98.0;
const CARD_CORNER_RADIUS: CGFloat = 12.0;
const CARD_BORDER_WIDTH: CGFloat = 1.0;
const CARD_INSET: CGFloat = 16.0;
const COLUMN_SPACING: CGFloat = 14.0;
const COLUMN_WIDTH: CGFloat = 56.0;
/// The size of the field: the card inside its insets, without the key column.
const FIELD_SIZE: NSSize = NSSize::new(
    CARD_WIDTH - CARD_INSET * 2.0 - COLUMN_SPACING - COLUMN_WIDTH,
    CARD_HEIGHT - CARD_INSET * 2.0,
);
const TEXT_FONT_SIZE: CGFloat = 18.0;
const HINT_SPACING: CGFloat = 12.0;
/// The hint of at most two lines and the button below it, so that the card stays in place when
/// the hint changes.
const HINT_BLOCK_HEIGHT: CGFloat = 56.0;
const HINT_FONT_SIZE: CGFloat = 13.0;
const HINT_MAX_LINES: isize = 2;
const HINT_BUTTON_SPACING: CGFloat = 2.0;
const HINT_RISE: CGFloat = 6.0;

const PLAIN_ARRIVAL_FADE: Duration = Duration::from_millis(200);
const RESTORE_FADE: Duration = Duration::from_millis(160);
const HIDE_FADE: Duration = Duration::from_millis(120);
const TYPED_LETTER_FADE: Duration = Duration::from_millis(80);
const WORD_LETTER_GAP: Duration = Duration::from_millis(20);
const WORD_LETTER_FADE: Duration = Duration::from_millis(120);
const AGAIN_FADE: Duration = Duration::from_millis(160);
const AGAIN_SUGGESTION_DELAY: Duration = Duration::from_millis(200);
const AGAIN_KEY_DELAY: Duration = Duration::from_millis(260);
const INTRO_KEY_DELAY: Duration = Duration::from_millis(60);
const INTRO_HINT_DELAY: Duration = Duration::from_millis(120);
const INTRO_HINT_SECONDS: f64 = 0.3;
const INTRO_SHIMMER_DELAY: Duration = Duration::from_millis(480);
const HINT_FADE_SECONDS: f64 = 0.2;
const DONE_HINT_DELAY: Duration = Duration::from_millis(300);
const DONE_HINT_SECONDS: f64 = 0.24;
const HINT_ARRIVAL_KEYS: [&str; 2] = ["setupHint.opacity", "setupHint.rise"];

/// What changed from the practice that the view showed to the new one, in the order of the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PracticeChange {
    /// A new practice: the first one of the window, one in a new language, or one after "Try
    /// again".
    Arrived,
    /// The user typed the whole suggestion.
    Finished,
    /// The suggestion hid after a letter that is not in it.
    Hidden,
    /// The suggestion came back after Backspace.
    Restored,
    /// The text got these letters at its end.
    Grew(Range<usize>),
    /// The text got shorter.
    Shrank,
    /// Nothing that shows changed.
    Unchanged,
}

/// Whether the language of the UI changed since the practice before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LanguageChange {
    Kept,
    Changed,
}

/// The change from `old`, the practice that the view showed, to `new`. A new language of the UI
/// gives a new practice.
pub(super) fn practice_change(
    old: Option<&Practice>,
    new: &Practice,
    language: LanguageChange,
) -> PracticeChange {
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
        PracticeChange::Grew(old_letters..new_letters)
    } else if new_letters < old_letters {
        PracticeChange::Shrank
    } else {
        PracticeChange::Unchanged
    }
}

/// How the first practice of a showing of the window comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Arrival {
    /// The intro of the first opening: the last word of the start text types itself, then the
    /// suggestion arrives letter by letter.
    Intro,
    /// The suggestion and the key cap fade in.
    Plain,
}

/// The key presses and the clicks in the window, which the monitor of the window reports: each
/// one ends the entrance effects, and starts the wait of the idle hint again.
#[derive(Debug, Default)]
pub(super) struct PracticeInput {
    skip: Cell<bool>,
    last_input: Cell<Option<Instant>>,
}

impl PracticeInput {
    /// Notes a key press or a click now.
    pub(super) fn on_input(&self) {
        self.skip.set(true);
        self.last_input.set(Some(Instant::now()));
    }
}

/// The actions of the timers and the field of the practice.
#[derive(Debug, Clone, Copy)]
pub(super) struct PracticeActions {
    /// Sent by the field for each key that goes to core.
    pub(super) key: Sel,
    /// Sent with its timer at each frame of the letter effects.
    pub(super) frame: Sel,
    /// Sent with its timer when the idle hint can play.
    pub(super) idle: Sel,
}

/// What the render of a practice needs from the window.
pub(super) struct PracticeContext<'binder, 'target> {
    pub(super) motion: Motion,
    pub(super) language: UiLanguage,
    pub(super) arrival: Arrival,
    pub(super) binder: &'binder mut Binder<'target>,
}

impl fmt::Debug for PracticeContext<'_, '_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PracticeContext")
            .field("motion", &self.motion)
            .field("language", &self.language)
            .field("arrival", &self.arrival)
            .finish_non_exhaustive()
    }
}

/// The practice that the view shows, in the language of its texts.
#[derive(Debug)]
struct ShownPractice {
    practice: Practice,
    language: UiLanguage,
}

/// Letters after the text that fade out, until `end`.
#[derive(Debug)]
struct FadingTail {
    text: String,
    end: Instant,
}

/// The idle hint: when the suggestion showed in full, how often the hint played in this showing,
/// and the timer of the next one.
#[derive(Debug, Default)]
struct IdleHint {
    shown_at: Option<Instant>,
    played: usize,
    timer: Option<Retained<NSTimer>>,
}

/// What the field shows now.
#[derive(Debug, Default)]
struct ShownText {
    string: String,
    caret: Option<usize>,
    looks: Vec<LetterLook>,
}

/// The practice card and its hint, and their effects while they play.
#[derive(Debug)]
pub(super) struct PracticeView {
    pub(super) root: Retained<NSView>,
    field: Retained<PracticeField>,
    column: KeyColumn,
    hint: Retained<NSTextField>,
    try_again: Retained<NSButton>,
    shown: Option<ShownPractice>,
    /// The number of letters of the start text, from the last practice at its start.
    start_letters: Option<usize>,
    effects: Vec<ScheduledEffect>,
    fading: Option<FadingTail>,
    text: ShownText,
    frame_timer: Option<Retained<NSTimer>>,
    idle: IdleHint,
    input: Rc<PracticeInput>,
    target: Retained<NSObject>,
    actions: PracticeActions,
}

impl PracticeView {
    /// Builds the card and the hint. The field sends `actions.key` to the target of `target`, and
    /// the button "Try again" sends its press action.
    pub(super) fn new(
        target: &ActionTarget,
        actions: PracticeActions,
        main_thread: MainThreadMarker,
    ) -> Self {
        let card = practice_card(main_thread);
        let column = KeyColumn::new(main_thread);
        let field = PracticeField::new(
            card.clone(),
            Rc::clone(&column.key_cap),
            target.target.clone(),
            actions.key,
            FIELD_SIZE,
            main_thread,
        );
        let field_scroll = field_scroll_view(&field, main_thread);
        let content = NSView::new(main_thread);
        let card_parts: [&NSView; 2] = [&field_scroll, &column.root];
        for part in card_parts {
            content.addSubview(part);
            part.setTranslatesAutoresizingMaskIntoConstraints(false);
        }
        card.setContentView(Some(&content));
        let hint = hint_label(main_thread);
        let try_again = push_button(target, main_thread);
        try_again.setBordered(false);
        try_again.setContentTintColor(Some(&NSColor::linkColor()));
        let root = NSView::new(main_thread);
        let parts: [&NSView; 3] = [&card, &hint, &try_again];
        for part in parts {
            root.addSubview(part);
            part.setTranslatesAutoresizingMaskIntoConstraints(false);
        }
        layout_card(&card, &content, &field_scroll, &column.root);
        layout_practice(&root, &card, &hint, &try_again);
        root.setWantsLayer(true);
        hint.setWantsLayer(true);
        Self {
            root,
            field,
            column,
            hint,
            try_again,
            shown: None,
            start_letters: None,
            effects: Vec::new(),
            fading: None,
            text: ShownText::default(),
            frame_timer: None,
            idle: IdleHint::default(),
            input: Rc::default(),
            target: target.target.clone(),
            actions,
        }
    }

    /// The keys and the clicks that the monitor of the window reports.
    pub(super) fn input(&self) -> Rc<PracticeInput> {
        Rc::clone(&self.input)
    }

    /// Takes the key that the field sent last, with the id of the field.
    pub(super) fn take_key(&self) -> Option<(Key, Press)> {
        self.field.take_key()
    }

    /// Gives the field the keyboard focus.
    fn take_focus(&self) {
        if let Some(window) = self.field.window() {
            window.makeFirstResponder(Some(&self.field));
        }
    }

    /// Gives the field the keyboard focus when the welcome step shows anew, and starts the wait of
    /// the idle hint of this showing, unless the arrival of the practice started it.
    pub(super) fn on_step_shown(&mut self) {
        self.take_focus();
        let takes_tab = self.shown.as_ref().is_some_and(|shown| shown.practice.takes_tab);
        if takes_tab && self.idle.timer.is_none() {
            self.idle.played = 0;
            self.idle.shown_at = Some(Instant::now());
            self.schedule_idle();
        }
    }

    /// Shows `practice`, or hides the card for `None`, and starts the effects of the change from
    /// the practice before. Returns the change.
    pub(super) fn render(
        &mut self,
        practice: Option<&Practice>,
        context: &mut PracticeContext<'_, '_>,
    ) -> PracticeChange {
        self.root.setHidden(practice.is_none());
        let Some(practice) = practice else {
            self.settle();
            return PracticeChange::Unchanged;
        };
        if self.input.skip.take() {
            self.end_entrance();
        }
        let old = self.shown.take();
        let language = match &old {
            Some(old) if old.language != context.language => LanguageChange::Changed,
            _ => LanguageChange::Kept,
        };
        let old = old.map(|old| old.practice);
        let change = practice_change(old.as_ref(), practice, language);
        self.show_texts(practice, context.binder);
        if practice.phase == PracticePhase::Start {
            self.start_letters = Some(practice.text.chars().count());
        }
        self.shown = Some(ShownPractice {
            practice: practice.clone(),
            language: context.language,
        });
        if change == PracticeChange::Unchanged {
            return change;
        }
        let now = Instant::now();
        self.column.key_cap.clear_reminder();
        self.forget_effects(&change);
        let motion = context.motion;
        match &change {
            PracticeChange::Arrived => {
                self.arrive(practice, old.as_ref(), context.arrival, language, motion, now);
            }
            PracticeChange::Finished => self.finish(practice, old.as_ref(), motion, now),
            PracticeChange::Hidden => self.hide_suggestion(practice, old.as_ref(), motion, now),
            PracticeChange::Restored => self.restore_suggestion(practice, motion, now),
            PracticeChange::Grew(letters) => {
                self.accept(letters.clone(), start_opacity(old.as_ref()), motion, now);
                self.restart_idle_if_shown(practice, now);
            }
            PracticeChange::Shrank => self.restart_idle_if_shown(practice, now),
            PracticeChange::Unchanged => {}
        }
        self.column.show_phase(practice);
        self.show_hint(practice, old.as_ref(), &change, motion);
        if let Some(old) = &old
            && old.announcement != practice.announcement
        {
            self.announce(&practice.announcement);
        }
        self.show_frame(now);
        self.run_frames(now);
        change
    }

    /// Shows the next frame of the letter effects, and stops the timer when no effect runs.
    pub(super) fn advance(&mut self) {
        if self.input.skip.take() {
            self.end_entrance();
        }
        let now = Instant::now();
        self.show_frame(now);
        if !self.has_running_effects(now) {
            self.stop_frames();
            self.effects.retain(|effect| now < effect.end());
        }
    }

    /// Plays the idle hint when the user waited long enough, and waits for the next one.
    pub(super) fn on_idle(&mut self) {
        self.idle.timer = None;
        let Some(shown) = &self.shown else {
            return;
        };
        if !shown.practice.takes_tab {
            return;
        }
        let Some(base) = self.idle_base() else {
            return;
        };
        let now = Instant::now();
        if idle_hint_due(now.saturating_duration_since(base), self.idle.played) {
            self.play_idle_hint(now);
            self.idle.played += 1;
        }
        self.schedule_idle();
    }

    /// Ends the effects of the window that closed, and forgets the practice, so that the next
    /// opening shows a new one.
    pub(super) fn stop(&mut self) {
        self.settle();
        self.shown = None;
        self.text = ShownText::default();
    }

    /// Ends each effect at once and stops the timers, such as when another step shows.
    fn settle(&mut self) {
        self.effects.clear();
        self.fading = None;
        self.cancel_idle();
        self.column.key_cap.release();
        if self.shown.is_some() {
            self.show_frame(Instant::now());
        }
        self.stop_frames();
    }

    /// Ends the arrival of the suggestion at once, after a key press or a click.
    fn end_entrance(&mut self) {
        let had_entrance = self.effects.iter().any(|effect| effect.effect.is_entrance());
        self.effects.retain(|effect| !effect.effect.is_entrance());
        self.column.key_cap.end_arrival();
        if let Some(layer) = self.hint.layer() {
            for key in HINT_ARRIVAL_KEYS {
                layer.removeAnimationForKey(&NSString::from_str(key));
            }
        }
        if had_entrance {
            let now = Instant::now();
            if let Some(shown) = &self.shown
                && shown.practice.takes_tab
            {
                self.idle.shown_at = Some(now);
                self.schedule_idle();
            }
            self.show_frame(now);
        }
    }

    /// Keeps the effects on typed text that a key leaves in place, and forgets the others.
    fn forget_effects(&mut self, change: &PracticeChange) {
        self.fading = None;
        let Some(shown) = &self.shown else {
            return;
        };
        let typed = shown.practice.text.chars().count();
        match change {
            PracticeChange::Arrived => self.effects.clear(),
            _ => self
                .effects
                .retain(|effect| effect.effect.outlives_a_key() && effect.letters.end <= typed),
        }
    }

    fn arrive(
        &mut self,
        practice: &Practice,
        old: Option<&Practice>,
        arrival: Arrival,
        language: LanguageChange,
        motion: Motion,
        now: Instant,
    ) {
        self.idle.played = 0;
        let was_done = old.is_some_and(|old| old.phase == PracticePhase::Done);
        if was_done {
            self.column.check.leave();
        }
        let typed = practice.text.chars().count();
        let suggestion = suggestion_range(practice);
        match (arrival, old) {
            (Arrival::Intro, None) if motion == Motion::Full => {
                let word = last_word(&practice.text);
                let word = typed.saturating_sub(word)..typed;
                self.schedule(LetterEffect::Typing, word.clone(), now + INTRO_TYPING_START);
                let reveal_start = now + intro_suggestion_start(word.len());
                self.schedule(LetterEffect::Reveal, suggestion.clone(), reveal_start);
                self.schedule(
                    LetterEffect::Shimmer,
                    suggestion.clone(),
                    reveal_start + INTRO_SHIMMER_DELAY,
                );
                let delay = reveal_start.saturating_duration_since(now);
                self.column.key_cap.arrive(delay + INTRO_KEY_DELAY, Motion::Full);
                self.arrive_hint(delay + INTRO_HINT_DELAY);
                self.idle.shown_at = Some(reveal_start + reveal_time(suggestion.len()));
            }
            (_, Some(old)) if was_done && language == LanguageChange::Kept => {
                let added = old.text.strip_prefix(practice.text.as_str()).unwrap_or_default();
                let added_letters = typed..typed + added.chars().count();
                self.fading = Some(FadingTail {
                    text: added.to_owned(),
                    end: now + AGAIN_FADE,
                });
                self.schedule(
                    LetterEffect::FadeOut {
                        from: 1.0,
                        time: AGAIN_FADE,
                    },
                    added_letters,
                    now,
                );
                let reveal_start = now + AGAIN_SUGGESTION_DELAY;
                let (effect, shown_after) = match motion {
                    Motion::Full => (LetterEffect::Reveal, reveal_time(suggestion.len())),
                    Motion::Reduced => (LetterEffect::FadeIn(PLAIN_ARRIVAL_FADE), PLAIN_ARRIVAL_FADE),
                };
                self.schedule(effect, suggestion, reveal_start);
                let key_delay = match motion {
                    Motion::Full => AGAIN_KEY_DELAY,
                    Motion::Reduced => AGAIN_SUGGESTION_DELAY,
                };
                self.column.key_cap.arrive(key_delay, motion);
                self.idle.shown_at = Some(reveal_start + shown_after);
                self.take_focus();
            }
            _ => {
                self.schedule(LetterEffect::FadeIn(PLAIN_ARRIVAL_FADE), suggestion, now);
                self.column.key_cap.arrive(Duration::ZERO, Motion::Reduced);
                self.idle.shown_at = Some(now + PLAIN_ARRIVAL_FADE);
            }
        }
        self.schedule_idle();
    }

    fn finish(&mut self, practice: &Practice, old: Option<&Practice>, motion: Motion, now: Instant) {
        self.cancel_idle();
        let typed = practice.text.chars().count();
        let old_typed = old.map_or(typed, |old| old.text.chars().count());
        self.accept(old_typed.min(typed)..typed, ghost_opacity(), motion, now);
        self.column.key_cap.leave(KeyExit::Finished, motion);
        self.column.check.arrive(motion);
        if motion == Motion::Full {
            let start = self.start_letters.unwrap_or(old_typed).min(typed);
            self.schedule(LetterEffect::Wave, start..typed, now);
        }
    }

    fn hide_suggestion(&mut self, practice: &Practice, old: Option<&Practice>, motion: Motion, now: Instant) {
        self.cancel_idle();
        let typed = practice.text.chars().count();
        if let Some(old) = old {
            let old_typed = old.text.chars().count();
            if typed > old_typed && practice.text.starts_with(&old.text) {
                self.accept(old_typed..typed, 0.0, motion, now);
            }
            if let Some(suggestion) = &old.suggestion {
                self.fading = Some(FadingTail {
                    text: suggestion.clone(),
                    end: now + HIDE_FADE,
                });
                let letters = typed..typed + suggestion.chars().count();
                self.schedule(
                    LetterEffect::FadeOut {
                        from: ghost_opacity(),
                        time: HIDE_FADE,
                    },
                    letters,
                    now,
                );
            }
        }
        self.column.key_cap.leave(KeyExit::SuggestionHidden, motion);
    }

    fn restore_suggestion(&mut self, practice: &Practice, motion: Motion, now: Instant) {
        self.schedule(
            LetterEffect::FadeIn(RESTORE_FADE),
            suggestion_range(practice),
            now,
        );
        self.column.key_cap.arrive(Duration::ZERO, motion);
        self.idle.shown_at = Some(now + RESTORE_FADE);
        self.schedule_idle();
    }

    /// Turns the `letters` into typed text from the opacity `from`. A word changes letter by
    /// letter, a typed letter fades in.
    fn accept(&mut self, letters: Range<usize>, from: f64, motion: Motion, now: Instant) {
        if letters.is_empty() {
            return;
        }
        let (gap, fade) = match (letters.len(), motion) {
            (1, _) => (Duration::ZERO, TYPED_LETTER_FADE),
            (_, Motion::Full) => (WORD_LETTER_GAP, WORD_LETTER_FADE),
            (_, Motion::Reduced) => (Duration::ZERO, WORD_LETTER_FADE),
        };
        self.schedule(LetterEffect::Accept { from, gap, fade }, letters, now);
    }

    fn schedule(&mut self, effect: LetterEffect, letters: Range<usize>, start: Instant) {
        if !letters.is_empty() {
            self.effects.push(ScheduledEffect {
                effect,
                letters,
                start,
            });
        }
    }

    /// Shows the texts of `practice` that change with no effect: the key name, the button, and
    /// what assistive technology reads.
    fn show_texts(&self, practice: &Practice, binder: &mut Binder<'_>) {
        self.column.key_cap.set_label(&practice.key);
        self.field.set_tab_target(TabTarget::of(practice));
        self.field.set_spoken_value(&practice.text);
        self.field
            .setAccessibilityLabel(Some(&NSString::from_str(&practice.label)));
        self.field
            .setAccessibilityHelp(Some(&NSString::from_str(&practice.hint)));
        match &practice.try_again {
            Some(button) => show_push_button(&self.try_again, button, None, binder),
            None => self.try_again.setHidden(true),
        }
    }

    /// Shows the hint of `practice`: it cross-fades when its text changes, and after the success
    /// it waits for the check.
    fn show_hint(
        &self,
        practice: &Practice,
        old: Option<&Practice>,
        change: &PracticeChange,
        motion: Motion,
    ) {
        let is_new_hint = old.is_some_and(|old| old.hint != practice.hint);
        let (delay, seconds) = match (change, motion) {
            (PracticeChange::Finished, Motion::Full) => (DONE_HINT_DELAY, DONE_HINT_SECONDS),
            _ => (Duration::ZERO, HINT_FADE_SECONDS),
        };
        if is_new_hint {
            cross_fade(&self.hint, delay, seconds);
        }
        self.hint.setStringValue(&NSString::from_str(&practice.hint));
        if *change == PracticeChange::Finished {
            fade_in_later(&self.try_again, delay, seconds);
        }
    }

    /// Brings the hint in from `delay` after now: it fades in and rises.
    fn arrive_hint(&self, delay: Duration) {
        let Some(layer) = self.hint.layer() else {
            return;
        };
        let begin = CACurrentMediaTime() + delay.as_secs_f64();
        for (key, animation) in [
            (
                HINT_ARRIVAL_KEYS[0],
                ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0),
            ),
            (
                HINT_ARRIVAL_KEYS[1],
                ease_out_animation(RISE_KEY_PATH, below(&self.hint, HINT_RISE), 0.0),
            ),
        ] {
            animation.setDuration(INTRO_HINT_SECONDS);
            start_later(&animation, begin);
            layer.addAnimation_forKey(&animation, Some(&NSString::from_str(key)));
        }
    }

    /// Shows the text and the letters of the field at `now`, and the caret after the typed text.
    fn show_frame(&mut self, now: Instant) {
        let Some(shown) = &self.shown else {
            return;
        };
        let practice = &shown.practice;
        if self.fading.as_ref().is_some_and(|fading| now >= fading.end) {
            self.fading = None;
        }
        let (tail, tail_kind) = match &self.fading {
            Some(fading) => (fading.text.as_str(), Tail::Fading),
            None => (
                practice.suggestion.as_deref().unwrap_or_default(),
                Tail::Suggestion,
            ),
        };
        let string = format!("{}{tail}", practice.text);
        if string != self.text.string {
            self.field.setString(&NSString::from_str(&string));
            self.field
                .setFont(Some(&NSFont::systemFontOfSize(TEXT_FONT_SIZE)));
            self.text = ShownText {
                string,
                caret: None,
                looks: Vec::new(),
            };
        }
        let typed = practice.text.chars().count();
        let caret_letters = typed.saturating_sub(letters_left_to_type(&self.effects, now));
        let caret = utf16_length(practice.text.chars().take(caret_letters));
        if self.text.caret != Some(caret) {
            let caret_range = NSRange::new(caret, 0);
            self.field.setSelectedRange(caret_range);
            self.field.scrollRangeToVisible(caret_range);
            self.text.caret = Some(caret);
        }
        let count = self.text.string.chars().count();
        let looks: Vec<LetterLook> = letter_looks(count, typed, tail_kind, &self.effects, now)
            .into_iter()
            .map(rounded)
            .collect();
        self.show_letters(&looks);
        self.text.looks = looks;
    }

    /// Colors each run of letters whose look changed since the last frame.
    fn show_letters(&self, looks: &[LetterLook]) {
        let offsets: Vec<usize> = self
            .text
            .string
            .chars()
            .scan(0, |offset, character| {
                let start = *offset;
                *offset += character.len_utf16();
                Some(start)
            })
            .chain([utf16_length(self.text.string.chars())])
            .collect();
        let mut index = 0;
        while index < looks.len() {
            let look = looks[index];
            let run_end = (index..looks.len())
                .find(|&next| looks[next] != look)
                .unwrap_or(looks.len());
            let is_same = self
                .text
                .looks
                .get(index..run_end)
                .is_some_and(|old| old.iter().all(|old| *old == look));
            if !is_same {
                let start = offsets[index];
                let range = NSRange::new(start, offsets[run_end] - start);
                self.field.setTextColor_range(Some(&letter_color(look)), range);
            }
            index = run_end;
        }
    }

    fn has_running_effects(&self, now: Instant) -> bool {
        self.fading.is_some() || self.effects.iter().any(|effect| now < effect.end())
    }

    /// Starts the frame timer while an effect runs.
    fn run_frames(&mut self, now: Instant) {
        if self.frame_timer.is_some() || !self.has_running_effects(now) {
            return;
        }
        self.frame_timer = Some(repeating_timer(&self.target, self.actions.frame, FRAME_INTERVAL));
    }

    fn stop_frames(&mut self) {
        if let Some(timer) = self.frame_timer.take() {
            timer.invalidate();
        }
    }

    /// Starts the wait of the idle hint again now, while a suggestion shows.
    fn restart_idle_if_shown(&mut self, practice: &Practice, now: Instant) {
        if practice.takes_tab {
            self.idle.shown_at = Some(now);
            self.schedule_idle();
        } else {
            self.cancel_idle();
        }
    }

    /// The start of the wait of the idle hint: the later of the time when the suggestion showed
    /// in full and the last key or click.
    fn idle_base(&self) -> Option<Instant> {
        let shown_at = self.idle.shown_at?;
        Some(
            self.input
                .last_input
                .get()
                .map_or(shown_at, |input| input.max(shown_at)),
        )
    }

    fn schedule_idle(&mut self) {
        self.cancel_idle();
        let (Some(base), Some(wait)) = (self.idle_base(), idle_hint_wait(self.idle.played)) else {
            return;
        };
        let delay = (base + wait).saturating_duration_since(Instant::now());
        self.idle.timer = Some(one_shot_timer(&self.target, self.actions.idle, delay));
    }

    fn cancel_idle(&mut self) {
        if let Some(timer) = self.idle.timer.take() {
            timer.invalidate();
        }
    }

    /// Breathes the key cap twice, and passes the bright band over the suggestion in the second
    /// breath.
    fn play_idle_hint(&mut self, now: Instant) {
        let motion = Motion::of_system();
        self.column.key_cap.breathe(motion);
        if motion == Motion::Reduced {
            return;
        }
        let Some(shown) = &self.shown else {
            return;
        };
        let suggestion = suggestion_range(&shown.practice);
        self.schedule(LetterEffect::Shimmer, suggestion, now + KeyCap::breath_time());
        self.run_frames(now);
    }

    /// Asks assistive technology to read `text` at once.
    fn announce(&self, text: &str) {
        let text = NSString::from_str(text);
        let priority = NSNumber::new_isize(NSAccessibilityPriorityLevel::High.0);
        // SAFETY: the keys are constants of AppKit.
        let (announcement_key, priority_key) =
            unsafe { (NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey) };
        let values: [&AnyObject; 2] = [&text, &priority];
        let info = NSDictionary::from_slices(&[announcement_key, priority_key], &values);
        // SAFETY: the element is a view of the window, the notification is a constant of AppKit,
        // and the info holds a string and a number for the keys of an announcement.
        unsafe {
            NSAccessibilityPostNotificationWithUserInfo(
                &self.field,
                NSAccessibilityAnnouncementRequestedNotification,
                Some(&info),
            );
        }
    }
}

/// The opacity from which the letters that the user added after `old` turn into typed text: the
/// gray of the suggestion when one showed over them, else hidden.
fn start_opacity(old: Option<&Practice>) -> f64 {
    if old.is_some_and(|old| old.suggestion.is_some()) {
        ghost_opacity()
    } else {
        0.0
    }
}

/// The letters of the suggestion of `practice` in the field.
fn suggestion_range(practice: &Practice) -> Range<usize> {
    let typed = practice.text.chars().count();
    typed
        ..typed
            + practice
                .suggestion
                .as_deref()
                .map_or(0, |suggestion| suggestion.chars().count())
}

/// The number of letters of the last word of `text`.
fn last_word(text: &str) -> usize {
    text.rsplit(char::is_whitespace)
        .next()
        .map_or(0, |word| word.chars().count())
}

fn utf16_length(characters: impl Iterator<Item = char>) -> usize {
    characters.map(char::len_utf16).sum()
}

/// `look` in steps that the eye cannot tell apart, so that the runs of letters stay long.
fn rounded(look: LetterLook) -> LetterLook {
    const STEPS: f64 = 255.0;
    LetterLook {
        opacity: (look.opacity * STEPS).round() / STEPS,
        accent: (look.accent * STEPS).round() / STEPS,
    }
}

/// The color of a letter that looks as `look`: the text color, blended into the accent color and
/// made lighter. It follows a switch between the light and the dark appearance.
fn letter_color(look: LetterLook) -> Retained<NSColor> {
    let is_plain_text = look.opacity >= 1.0 && look.accent <= 0.0;
    if is_plain_text {
        return NSColor::labelColor();
    }
    dynamic_color(move |_| mixed_letter_color(look))
}

/// The color of `look` in the appearance that draws it.
fn mixed_letter_color(look: LetterLook) -> Retained<NSColor> {
    let text = NSColor::labelColor();
    let color = if look.accent > 0.0 {
        text.blendedColorWithFraction_ofColor(look.accent, &NSColor::controlAccentColor())
            .unwrap_or(text)
    } else {
        text
    };
    if look.opacity >= 1.0 {
        color
    } else {
        color.colorWithAlphaComponent(look.opacity)
    }
}

/// The card: a rounded box in the color of a text background, with a thin border.
fn practice_card(main_thread: MainThreadMarker) -> Retained<NSBox> {
    let card = NSBox::new(main_thread);
    card.setBoxType(NSBoxType::Custom);
    card.setTitlePosition(NSTitlePosition::NoTitle);
    card.setContentViewMargins(NSSize::ZERO);
    card.setCornerRadius(CARD_CORNER_RADIUS);
    card.setBorderWidth(CARD_BORDER_WIDTH);
    card.setBorderColor(&NSColor::separatorColor());
    card.setFillColor(&NSColor::textBackgroundColor());
    card
}

/// The hint below the card: small secondary text in the center, at most two lines.
fn hint_label(main_thread: MainThreadMarker) -> Retained<NSTextField> {
    let hint = secondary_wrapping_label(main_thread);
    hint.setFont(Some(&NSFont::systemFontOfSize(HINT_FONT_SIZE)));
    hint.setAlignment(NSTextAlignment::Center);
    hint.setSelectable(false);
    hint.setMaximumNumberOfLines(HINT_MAX_LINES);
    hint
}

/// A scroll view without scroll bars around `field`, so that the line of the caret stays in view
/// when the text takes more than three lines.
fn field_scroll_view(field: &NSView, main_thread: MainThreadMarker) -> Retained<NSScrollView> {
    let scroll_view = NSScrollView::new(main_thread);
    scroll_view.setDrawsBackground(false);
    scroll_view.setBorderType(NSBorderType::NoBorder);
    scroll_view.setHasVerticalScroller(false);
    scroll_view.setHasHorizontalScroller(false);
    scroll_view.setDocumentView(Some(field));
    scroll_view
}

/// Puts the field and the key column in the card: the field fills three lines inside the insets,
/// and the column stands after it in the middle.
fn layout_card(card: &NSBox, content: &NSView, field: &NSView, column: &NSView) {
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        content
            .leadingAnchor()
            .constraintEqualToAnchor(&card.leadingAnchor()),
        content
            .trailingAnchor()
            .constraintEqualToAnchor(&card.trailingAnchor()),
        content.topAnchor().constraintEqualToAnchor(&card.topAnchor()),
        content
            .bottomAnchor()
            .constraintEqualToAnchor(&card.bottomAnchor()),
        card.widthAnchor().constraintEqualToConstant(CARD_WIDTH),
        card.heightAnchor().constraintEqualToConstant(CARD_HEIGHT),
        field
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&content.leadingAnchor(), CARD_INSET),
        field
            .topAnchor()
            .constraintEqualToAnchor_constant(&content.topAnchor(), CARD_INSET),
        field
            .bottomAnchor()
            .constraintEqualToAnchor_constant(&content.bottomAnchor(), -CARD_INSET),
        column
            .leadingAnchor()
            .constraintEqualToAnchor_constant(&field.trailingAnchor(), COLUMN_SPACING),
        column
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&content.trailingAnchor(), -CARD_INSET),
        column.widthAnchor().constraintEqualToConstant(COLUMN_WIDTH),
        column.topAnchor().constraintEqualToAnchor(&content.topAnchor()),
        column
            .bottomAnchor()
            .constraintEqualToAnchor(&content.bottomAnchor()),
    ]));
}

/// Puts the hint and the button below the card, in a block of a fixed height, so that the card
/// stays in place when the hint takes a second line or the button hides.
fn layout_practice(root: &NSView, card: &NSView, hint: &NSView, try_again: &NSView) {
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        card.topAnchor().constraintEqualToAnchor(&root.topAnchor()),
        card.centerXAnchor()
            .constraintEqualToAnchor(&root.centerXAnchor()),
        hint.topAnchor()
            .constraintEqualToAnchor_constant(&card.bottomAnchor(), HINT_SPACING),
        hint.leadingAnchor()
            .constraintEqualToAnchor(&root.leadingAnchor()),
        hint.trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        try_again
            .topAnchor()
            .constraintEqualToAnchor_constant(&hint.bottomAnchor(), HINT_BUTTON_SPACING),
        try_again
            .centerXAnchor()
            .constraintEqualToAnchor(&root.centerXAnchor()),
        root.bottomAnchor()
            .constraintEqualToAnchor_constant(&card.bottomAnchor(), HINT_SPACING + HINT_BLOCK_HEIGHT),
    ]));
}

/// Cross-fades the content of `view` from `delay` after now over `seconds`, for a change of its
/// text in this pass of the run loop.
fn cross_fade(view: &NSView, delay: Duration, seconds: f64) {
    let Some(layer) = view.layer() else {
        return;
    };
    let transition = CATransition::new();
    // SAFETY: Core Animation defines the type and the fill mode before any code runs.
    unsafe {
        transition.setType(kCATransitionFade);
        transition.setFillMode(kCAFillModeBackwards);
    }
    transition.setDuration(seconds);
    transition.setTimingFunction(Some(&ease_out()));
    transition.setBeginTime(CACurrentMediaTime() + delay.as_secs_f64());
    layer.addAnimation_forKey(&transition, Some(&NSString::from_str("setupHint.change")));
}

/// Fades in `view` from `delay` after now over `seconds`.
fn fade_in_later(view: &NSView, delay: Duration, seconds: f64) {
    let Some(layer) = view.layer() else {
        return;
    };
    let fade = ease_out_animation(OPACITY_KEY_PATH, 0.0, 1.0);
    fade.setDuration(seconds);
    start_later(&fade, CACurrentMediaTime() + delay.as_secs_f64());
    layer.addAnimation_forKey(&fade, Some(&NSString::from_str("setupHint.button")));
}

/// A timer that sends `action` to `target` each `interval`.
fn repeating_timer(target: &NSObject, action: Sel, interval: Duration) -> Retained<NSTimer> {
    // SAFETY: the target implements the action, taking the timer, and the app keeps the target
    // alive while it runs.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            interval.as_secs_f64(),
            target,
            action,
            None,
            true,
        )
    }
}

/// A timer that sends `action` to `target` once after `delay`.
fn one_shot_timer(target: &NSObject, action: Sel, delay: Duration) -> Retained<NSTimer> {
    // SAFETY: the target implements the action, taking the timer, and the app keeps the target
    // alive while it runs.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
            delay.as_secs_f64(),
            target,
            action,
            None,
            false,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::test_support::rounded_reds_in_light_and_dark;
    use typealike_core::settings_window::view::ControlId;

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
        let change = practice_change(Some(&start()), &start(), LanguageChange::Kept);

        assert_eq!(change, PracticeChange::Unchanged);
    }

    #[test]
    fn practice_change_arrives_in_a_new_window() {
        assert_eq!(
            practice_change(None, &start(), LanguageChange::Kept),
            PracticeChange::Arrived
        );
    }

    #[test]
    fn practice_change_arrives_in_a_new_language() {
        assert_eq!(
            practice_change(Some(&start()), &start(), LanguageChange::Changed),
            PracticeChange::Arrived
        );
    }

    #[test]
    fn practice_change_arrives_after_try_again() {
        let done = practice("I will send you the report by Friday", None, PracticePhase::Done);

        assert_eq!(
            practice_change(Some(&done), &start(), LanguageChange::Kept),
            PracticeChange::Arrived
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
    fn practice_change_hides_the_suggestion_after_another_letter() {
        let off = practice("I will send you thex", None, PracticePhase::Off);

        assert_eq!(
            practice_change(Some(&start()), &off, LanguageChange::Kept),
            PracticeChange::Hidden
        );
    }

    #[test]
    fn practice_change_restores_the_suggestion_after_backspace() {
        let off = practice("I will send you thex", None, PracticePhase::Off);

        assert_eq!(
            practice_change(Some(&off), &start(), LanguageChange::Kept),
            PracticeChange::Restored
        );
    }

    #[test]
    fn practice_change_grows_by_the_typed_word() {
        let partway = practice(
            "I will send you the report",
            Some(" by Friday"),
            PracticePhase::Partway,
        );

        assert_eq!(
            practice_change(Some(&start()), &partway, LanguageChange::Kept),
            PracticeChange::Grew(19..26)
        );
    }

    #[test]
    fn practice_change_shrinks_after_backspace() {
        let partway = practice(
            "I will send you the r",
            Some("eport by Friday"),
            PracticePhase::Partway,
        );

        assert_eq!(
            practice_change(Some(&partway), &start(), LanguageChange::Kept),
            PracticeChange::Shrank
        );
    }

    #[test]
    fn last_word_counts_its_letters() {
        let words = ["I will send you the", "Te envío el", "Vou enviar o"].map(last_word);

        assert_eq!(words, [3, 2, 1]);
    }

    #[test]
    fn letter_color_keeps_the_text_color_of_a_typed_letter() {
        let look = LetterLook {
            opacity: 1.0,
            accent: 0.0,
        };

        assert_eq!(letter_color(look), NSColor::labelColor());
    }

    #[test]
    fn faded_letter_follows_a_switch_between_light_and_dark() {
        let look = LetterLook {
            opacity: 0.5,
            accent: 0.0,
        };

        let reds = rounded_reds_in_light_and_dark(&letter_color(look));

        assert_eq!(reds, [0.0, 1.0]);
    }
}
