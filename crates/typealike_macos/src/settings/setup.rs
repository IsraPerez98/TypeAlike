//! The setup window, which shows the steps of the core setup view: a scrolled step with the
//! picture, the chapter name, the title and the body of the step, the practice of Tab, its rows as
//! in the settings window and its footnote, above a fixed footer with the progress, the status of
//! the model download and the buttons.
//!
//! The window has a transparent title bar without a title and only a close button, like the
//! assistants of macOS. The first opening of the setup while TypeAlike runs plays an intro. A new
//! step slides in and its parts come in one after the other. A key press or a click in the window
//! ends these entrance animations at once, and then does its normal action, so a key in the
//! practice field also counts. The practice field takes the keyboard focus each time the welcome
//! step shows.

mod footer;
mod motion;
mod practice;
mod step;

use std::mem;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, Message as _};
use objc2_app_kit::{
    NSApplication, NSBackingStoreType, NSButton, NSControl, NSControlStateValueOn, NSEvent, NSEventMask,
    NSLayoutConstraint, NSPopUpButton, NSSwitch, NSView, NSWindow, NSWindowButton, NSWindowStyleMask,
    NSWindowTabbingMode, NSWindowTitleVisibility, NSWindowWillCloseNotification,
};
use objc2_foundation::{NSArray, NSNotification, NSNotificationCenter, NSPoint, NSRect, NSSize, NSString};
use typealike_core::settings_window::view::{ControlId, SettingsInput};
use typealike_core::setup::{Opening, ReadyState, SetupStep, SetupView};

use crate::labels::menu_label;
use crate::settings::setup::footer::Footer;
use crate::settings::setup::motion::{
    BUTTON_NOD, HeroEntrance, ICON_NOD, Motion, animate, end_entrance, nod, play_intro, reveal,
    step_transition,
};
use crate::settings::setup::practice::{
    Arrival, PracticeActions, PracticeChange, PracticeContext, PracticeInput,
};
use crate::settings::setup::step::StepView;
use crate::settings::{ActionTarget, Binder, observe_text_changes};

const WINDOW_SIZE: NSSize = NSSize::new(620.0, 580.0);
/// The time of a change of the step, in which a press of a button does not count, so that a double
/// click goes one step.
const TURN_TIME: Duration = Duration::from_millis(350);

/// The actions of the setup window that no control sends.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SetupActions {
    /// Sent with the notification when the user closes the window, see
    /// [`SetupWindow::on_closed`].
    pub(crate) close: Sel,
    /// Sent by the practice field for each key that goes to core, see
    /// [`SetupWindow::key_pressed`].
    pub(crate) practice_key: Sel,
    /// Sent with its timer at each frame of the effects of the practice, see
    /// [`SetupWindow::advance_practice`].
    pub(crate) practice_frame: Sel,
    /// Sent with its timer when the idle hint of the practice can play, see
    /// [`SetupWindow::on_practice_idle`].
    pub(crate) practice_idle: Sel,
}

/// The setup window, kept alive and reused after it closes.
#[derive(Debug)]
pub(crate) struct SetupWindow {
    window: Retained<NSWindow>,
    step: StepView,
    footer: Footer,
    control_ids: Vec<ControlId>,
    target: ActionTarget,
    /// The id of the practice field from the last render.
    practice_id: Option<ControlId>,
    /// The step that the window shows, or `None` until the first render after the window opens.
    shown_step: Option<SetupStep>,
    /// Whether the model was ready on the step that the window showed.
    shown_ready: Option<ReadyState>,
    /// When the step changed last.
    turned_at: Option<Instant>,
    /// Whether [`Self::show`] starts the intro.
    is_intro_pending: bool,
    /// The monitor of the key presses and the clicks that end the entrance animations. The
    /// window and its monitor live as long as the app.
    _skip_monitor: Option<Retained<AnyObject>>,
    main_thread: MainThreadMarker,
}

impl SetupWindow {
    /// Builds the window, hidden until [`Self::show`].
    ///
    /// Its controls send the actions of `target` as the controls of the settings window do. When
    /// the user closes the window, the window sends `actions.close`.
    pub(crate) fn new(target: ActionTarget, actions: SetupActions, main_thread: MainThreadMarker) -> Self {
        let practice_actions = PracticeActions {
            key: actions.practice_key,
            frame: actions.practice_frame,
            idle: actions.practice_idle,
        };
        let step = StepView::new(&target, practice_actions, main_thread);
        let footer = Footer::new(&target, main_thread);
        let window = setup_window(&step.root, &footer.root, main_thread);
        let mut animated = step.animated_views();
        animated.push(Retained::into_super(footer.root.clone()));
        let skip_monitor = skip_monitor(&window, animated, step.practice.input());
        observe_text_changes(&target);
        // SAFETY: AppKit defines the notification name before any code runs. The target implements
        // the close action, taking the notification, and the app keeps the target alive while it
        // runs.
        unsafe {
            NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
                &target.target,
                actions.close,
                Some(NSWindowWillCloseNotification),
                Some(&window),
            );
        }
        Self {
            window,
            step,
            footer,
            control_ids: Vec::new(),
            target,
            practice_id: None,
            shown_step: None,
            shown_ready: None,
            turned_at: None,
            is_intro_pending: false,
            _skip_monitor: skip_monitor,
            main_thread,
        }
    }

    /// Brings the window and the app to the front, and starts the intro after the first render
    /// that asks for it.
    pub(crate) fn show(&mut self) {
        NSApplication::sharedApplication(self.main_thread).activate();
        self.window.makeKeyAndOrderFront(None);
        if mem::take(&mut self.is_intro_pending) {
            self.window.layoutIfNeeded();
            play_intro(&self.step.intro_parts(&self.footer.root));
        }
    }

    /// Shows `view`. When the step changes, the new step slides in, from the top of its content,
    /// and its parts come in one after the other. The check of the last step lands when the model
    /// is ready, also when the model becomes ready while the step shows. The practice plays the
    /// effects of its change, and the app icon and the default button nod when the user finishes
    /// it. The first render after the window opens asks for the intro when the view plays it and
    /// the system allows full motion.
    pub(crate) fn render(&mut self, view: &SetupView) {
        let motion = Motion::of_system();
        let is_new_step = self.shown_step != Some(view.step);
        if self.shown_step.is_none() {
            self.is_intro_pending = view.opening == Opening::Intro && motion == Motion::Full;
        }
        let transition = step_transition(self.shown_step, view.step, motion);
        let title = menu_label(&view.window_title, view.language);
        self.window.setTitle(&NSString::from_str(&title));
        self.control_ids.clear();
        let mut binder = Binder {
            target: &self.target,
            ids: &mut self.control_ids,
            language: view.language,
            main_thread: self.main_thread,
        };
        self.step.render(view, &mut binder);
        self.footer.render(view, motion, &mut binder);
        if let Some(transition) = transition {
            animate(self.step.animated_view(), transition);
            self.turned_at = Some(Instant::now());
        }
        let is_ready = view.ready == Some(ReadyState::Ready);
        if transition.is_some() && motion == Motion::Full {
            let hero = if is_ready {
                HeroEntrance::Land
            } else {
                HeroEntrance::Rise
            };
            self.reveal_parts(hero);
        }
        let becomes_ready = is_ready && !is_new_step && self.shown_ready != view.ready;
        if becomes_ready && motion == Motion::Full {
            self.land_hero();
        }
        if is_new_step {
            self.step.scroll_to_top();
        }
        self.render_practice(view, motion);
        self.shown_step = Some(view.step);
        self.shown_ready = view.ready;
    }

    /// Shows the practice of `view` after the layout of this render, nods when the user finished
    /// it, and gives its field the focus when the welcome step shows anew.
    fn render_practice(&mut self, view: &SetupView, motion: Motion) {
        let is_new_step = self.shown_step != Some(view.step);
        self.window.layoutIfNeeded();
        let mut binder = Binder {
            target: &self.target,
            ids: &mut self.control_ids,
            language: view.language,
            main_thread: self.main_thread,
        };
        let mut context = PracticeContext {
            motion,
            language: view.language,
            arrival: if self.is_intro_pending {
                Arrival::Intro
            } else {
                Arrival::Plain
            },
            binder: &mut binder,
        };
        let change = self.step.practice.render(view.practice.as_ref(), &mut context);
        self.practice_id = view.practice.as_ref().map(|practice| practice.id.clone());
        if change == PracticeChange::Finished && motion == Motion::Full {
            nod(self.step.hero(), ICON_NOD);
            nod(self.footer.default_button(), BUTTON_NOD);
        }
        if is_new_step && view.practice.is_some() {
            self.step.practice.on_step_shown();
        }
    }

    /// Reveals the parts of the step at their places after the layout of this render.
    fn reveal_parts(&self, hero: HeroEntrance) {
        self.window.layoutIfNeeded();
        reveal(&self.step.parts(), hero);
    }

    /// Lands the picture of the step at its place after the layout of this render.
    fn land_hero(&self) {
        self.window.layoutIfNeeded();
        let parts = self.step.parts();
        reveal(parts.get(..1).unwrap_or_default(), HeroEntrance::Land);
    }

    /// Closes the window, without the close action.
    pub(crate) fn close(&mut self) {
        self.window.orderOut(None);
        self.on_closed();
    }

    /// Forgets the step and the practice that the window showed, after the window closed, so that
    /// the next render shows its step without a transition and a new practice.
    pub(crate) fn on_closed(&mut self) {
        self.step.practice.stop();
        self.shown_step = None;
    }

    /// Shows the next frame of the effects of the practice.
    pub(crate) fn advance_practice(&mut self) {
        self.step.practice.advance();
    }

    /// Plays the idle hint of the practice when the user waited long enough.
    pub(crate) fn on_practice_idle(&mut self) {
        self.step.practice.on_idle();
    }

    /// Reads the key that the practice field sent with its action.
    pub(crate) fn key_pressed(&self) -> Option<SettingsInput> {
        let (key, press) = self.step.practice.take_key()?;
        Some(SettingsInput::KeyPressed {
            id: self.practice_id.clone()?,
            key,
            press,
        })
    }

    /// Reads the input of `switch`, a switch of the window.
    pub(crate) fn toggled(&self, switch: &NSSwitch) -> Option<SettingsInput> {
        Some(SettingsInput::Toggled {
            id: self.control_id(switch)?,
            is_on: switch.state() == NSControlStateValueOn,
        })
    }

    /// Reads the input of `menu`, a menu of the window.
    pub(crate) fn picked(&self, menu: &NSPopUpButton) -> Option<SettingsInput> {
        Some(SettingsInput::Picked {
            id: self.control_id(menu)?,
            index: usize::try_from(menu.indexOfSelectedItem()).ok()?,
        })
    }

    /// Reads the input of `button`, a button of the window. A press in the time of a change of the
    /// step does not count.
    pub(crate) fn pressed(&self, button: &NSButton) -> Option<SettingsInput> {
        if is_turning(self.turned_at, Instant::now()) {
            return None;
        }
        self.control_id(button).map(SettingsInput::Pressed)
    }

    /// Reads the input of `control`: a text field of the window, or the button that submits its
    /// text.
    pub(crate) fn submitted(&self, control: &NSControl) -> Option<SettingsInput> {
        let id = self.control_id(control)?;
        let text = self.step.field_text(&id)?;
        Some(SettingsInput::Submitted { id, text })
    }

    /// Reads the input of a change of the text in a text view or a text field, when it is a text
    /// area or a line of text of the window.
    pub(crate) fn edited(&self, notification: &NSNotification) -> Option<SettingsInput> {
        let object = notification.object()?;
        self.step.edited(&object)
    }

    /// The id that `control` carries in its tag since the last render.
    fn control_id(&self, control: &NSControl) -> Option<ControlId> {
        let index = usize::try_from(control.tag()).ok()?;
        self.control_ids.get(index).cloned()
    }
}

/// Whether `now` is in the time of the change of the step at `turned_at`.
fn is_turning(turned_at: Option<Instant>, now: Instant) -> bool {
    turned_at.is_some_and(|turned_at| now.saturating_duration_since(turned_at) < TURN_TIME)
}

/// A monitor of the key presses and the clicks in `window` that ends each entrance animation of
/// `views` at once, and tells the practice through `practice_input`. The event then does its normal
/// action.
fn skip_monitor(
    window: &NSWindow,
    views: Vec<Retained<NSView>>,
    practice_input: Rc<PracticeInput>,
) -> Option<Retained<AnyObject>> {
    let window = window.retain();
    let handler = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
        // SAFETY: AppKit gives the handler a valid event for the length of the call.
        let event_window = unsafe { event.as_ref() }.window(window.mtm());
        if event_window.is_some_and(|event_window| event_window == window) {
            end_entrance(&views);
            practice_input.on_input();
        }
        event.as_ptr()
    });
    // SAFETY: the handler returns the event that it gets, so AppKit dispatches it as before.
    unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown | NSEventMask::LeftMouseDown,
            &handler,
        )
    }
}

/// The window with `content` above the `footer`, centered on the screen.
fn setup_window(content: &NSView, footer: &NSView, main_thread: MainThreadMarker) -> Retained<NSWindow> {
    // SAFETY: the window is released on close by default; the next statement turns that off
    // before the window can close.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(main_thread),
            NSRect::new(NSPoint::ZERO, WINDOW_SIZE),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::FullSizeContentView,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: the window is owned by `SetupWindow`, so AppKit must not release it on close.
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitlebarAppearsTransparent(true);
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    window.setTabbingMode(NSWindowTabbingMode::Disallowed);
    for button in [NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
        if let Some(button) = window.standardWindowButton(button) {
            button.setHidden(true);
        }
    }
    window.setAutorecalculatesKeyViewLoop(true);
    window.setContentView(Some(&root_view(content, footer, main_thread)));
    window.setContentSize(WINDOW_SIZE);
    window.center();
    window
}

/// `content` from below the title bar down to the `footer`, which stays at the bottom.
fn root_view(content: &NSView, footer: &NSView, main_thread: MainThreadMarker) -> Retained<NSView> {
    let root = NSView::new(main_thread);
    for part in [content, footer] {
        root.addSubview(part);
        part.setTranslatesAutoresizingMaskIntoConstraints(false);
    }
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        content
            .topAnchor()
            .constraintEqualToAnchor(&root.safeAreaLayoutGuide().topAnchor()),
        content
            .leadingAnchor()
            .constraintEqualToAnchor(&root.leadingAnchor()),
        content
            .trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        content
            .bottomAnchor()
            .constraintEqualToAnchor(&footer.topAnchor()),
        footer
            .leadingAnchor()
            .constraintEqualToAnchor(&root.leadingAnchor()),
        footer
            .trailingAnchor()
            .constraintEqualToAnchor(&root.trailingAnchor()),
        footer
            .bottomAnchor()
            .constraintEqualToAnchor(&root.bottomAnchor()),
    ]));
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn press_in_the_time_of_a_step_change_does_not_count() {
        let turned_at = Instant::now();

        let is_turning = is_turning(Some(turned_at), turned_at + Duration::from_millis(100));

        assert!(is_turning);
    }

    #[test]
    fn press_after_the_time_of_a_step_change_counts() {
        let turned_at = Instant::now();

        let is_turning = is_turning(Some(turned_at), turned_at + TURN_TIME);

        assert!(!is_turning);
    }

    #[test]
    fn press_before_the_first_step_change_counts() {
        let is_turning = is_turning(None, Instant::now());

        assert!(!is_turning);
    }
}
