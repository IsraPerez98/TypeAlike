//! The text field of the practice: a text view that takes each key itself and never edits its
//! text. Core decides what each key does, and the render shows the result. Tab goes to the field
//! only while a suggestion shows, so the keyboard can always leave it: Shift-Tab and Escape move
//! the focus, and Return presses the default button of the window.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{DefinedClass as _, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSApplication, NSAutoresizingMaskOptions, NSBox, NSColor, NSEvent, NSMenu, NSResponder, NSText,
    NSTextView, NSView,
};
use objc2_core_foundation::CGFloat;
use objc2_core_graphics::CGEvent;
use objc2_foundation::{NSPoint, NSRange, NSRect, NSSize, NSString};
use typealike_core::key::{Chord, Key, KeyKind, Press, Typed};
use typealike_core::setup::Practice;

use crate::keyboard_layout::DeadKeyState;
use crate::keys;
use crate::settings::setup::practice::key_column::KeyCap;

const BORDER_WIDTH: f64 = 1.0;
const FOCUS_BORDER_WIDTH: f64 = 2.5;

/// Where a key in the field goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyRoute {
    /// To core, which decides what the key does in the practice.
    Practice,
    /// The focus moves to the next control.
    NextControl,
    /// The focus moves to the control before.
    PreviousControl,
    /// Up to the window, which presses its default button for Return and runs its shortcuts.
    Window,
}

/// Where Tab without modifiers goes from the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TabTarget {
    /// To core, which types the next word of the suggestion.
    Practice,
    /// The focus moves to the next control.
    NextControl,
}

impl TabTarget {
    /// Where Tab goes for `practice`: to the practice exactly while a suggestion shows.
    pub(super) fn of(practice: &Practice) -> Self {
        if practice.takes_tab {
            Self::Practice
        } else {
            Self::NextControl
        }
    }
}

/// Where a key of `kind`, with the modifiers of `chord`, goes while Tab goes to `tab`.
pub(super) fn key_route(kind: KeyKind, chord: Chord, tab: TabTarget) -> KeyRoute {
    match (kind, chord) {
        (KeyKind::Tab, Chord::Shift) => KeyRoute::PreviousControl,
        (KeyKind::Tab, Chord::Plain) if tab == TabTarget::Practice => KeyRoute::Practice,
        (KeyKind::Enter, _) | (_, Chord::Shortcut) => KeyRoute::Window,
        (KeyKind::Tab | KeyKind::Escape, _) => KeyRoute::NextControl,
        (KeyKind::Backspace | KeyKind::Other, _) => KeyRoute::Practice,
    }
}

/// The state of the field between a key and its render.
#[derive(Debug)]
pub(super) struct FieldIvars {
    /// The key that the field sent with its action, until the window reads it.
    pressed: Cell<Option<(Key, Press)>>,
    /// Where Tab goes, from the last render.
    tab: Cell<TabTarget>,
    /// The dead key that waits for the next key in the field.
    dead_key: RefCell<DeadKeyState>,
    /// The text that assistive technology reads as the value: the text without the suggestion.
    spoken_value: RefCell<Retained<NSString>>,
    key_cap: Rc<KeyCap>,
    /// The card around the field, whose border shows the focus.
    card: Retained<NSBox>,
    /// The target of the action that tells the window about a key.
    target: Retained<NSObject>,
    action: Sel,
}

define_class!(
    // SAFETY: NSTextView has no subclassing requirements, and this class does not implement Drop.
    #[unsafe(super(NSTextView, NSText, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TypeAlikePracticeTextView"]
    #[ivars = FieldIvars]
    /// The text view of the practice of Tab.
    pub(super) struct PracticeField;

    impl PracticeField {
        // SAFETY: matches the NSResponder method signature.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let Some(cg_event) = event.CGEvent() else {
                return;
            };
            let code = keys::key_code(&cg_event);
            let chord = keys::chord_from_flags(CGEvent::flags(Some(&cg_event)));
            let kind = code.map_or(KeyKind::Other, keys::kind_of);
            match key_route(kind, chord, self.ivars().tab.get()) {
                KeyRoute::Practice => {
                    let typed = code.map_or(Typed::NoSingleChar, |code| {
                        keys::typed(&cg_event, code, &mut self.ivars().dead_key.borrow_mut())
                    });
                    let press = if event.isARepeat() { Press::Repeat } else { Press::First };
                    self.send_key(Key::from_press(kind, chord, typed), press);
                }
                KeyRoute::NextControl => self.leave(KeyRoute::NextControl),
                KeyRoute::PreviousControl => self.leave(KeyRoute::PreviousControl),
                KeyRoute::Window => self.pass_up(event),
            }
        }

        // SAFETY: matches the NSResponder method signature.
        #[unsafe(method(keyUp:))]
        fn key_up(&self, event: &NSEvent) {
            let is_tab = event
                .CGEvent()
                .and_then(|cg_event| keys::key_code(&cg_event))
                .is_some_and(|code| keys::kind_of(code) == KeyKind::Tab);
            if is_tab {
                self.ivars().key_cap.key_up();
            }
        }

        // SAFETY: matches the NSResponder method signature.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
        }

        // SAFETY: matches the NSView method signature.
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            None
        }

        // SAFETY: matches the NSResponder method signature.
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: calls the NSTextView method that this method overrides.
            let became: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if became {
                show_focus(&self.ivars().card, Focus::In);
            }
            became
        }

        // SAFETY: matches the NSResponder method signature.
        #[unsafe(method(resignFirstResponder))]
        fn resign_first_responder(&self) -> bool {
            // SAFETY: calls the NSTextView method that this method overrides.
            let resigned: bool = unsafe { msg_send![super(self), resignFirstResponder] };
            if resigned {
                self.ivars().key_cap.release();
                show_focus(&self.ivars().card, Focus::Out);
            }
            resigned
        }

        // SAFETY: matches the NSTextView method signature.
        #[unsafe(method(shouldChangeTextInRange:replacementString:))]
        fn should_change_text(&self, _range: NSRange, _replacement: Option<&NSString>) -> bool {
            false
        }

        // SAFETY: matches the NSAccessibility method signature.
        #[unsafe(method_id(accessibilityValue))]
        fn accessibility_value(&self) -> Option<Retained<AnyObject>> {
            let value = self.ivars().spoken_value.borrow().clone();
            Some(Retained::into_super(Retained::into_super(value)))
        }

        // SAFETY: matches the NSAccessibility method signature.
        #[unsafe(method(setAccessibilityValue:))]
        fn set_accessibility_value(&self, _value: Option<&AnyObject>) {}
    }
);

impl fmt::Debug for PracticeField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PracticeField")
            .field("tab", &self.ivars().tab.get())
            .finish_non_exhaustive()
    }
}

impl PracticeField {
    /// A field of `size` in `card`, whose keys press `key_cap`, and which sends `action` to
    /// `target` for each key that goes to core.
    pub(super) fn new(
        card: Retained<NSBox>,
        key_cap: Rc<KeyCap>,
        target: Retained<NSObject>,
        action: Sel,
        size: NSSize,
        main_thread: MainThreadMarker,
    ) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(FieldIvars {
            pressed: Cell::new(None),
            tab: Cell::new(TabTarget::NextControl),
            dead_key: RefCell::new(DeadKeyState::default()),
            spoken_value: RefCell::new(NSString::new()),
            key_cap,
            card,
            target,
            action,
        });
        // SAFETY: NSTextView's initWithFrame takes a frame and returns an initialized text view.
        let field: Retained<Self> =
            unsafe { msg_send![super(this), initWithFrame: NSRect::new(NSPoint::ZERO, size)] };
        field.setRichText(true);
        field.setEditable(true);
        field.setSelectable(true);
        field.setFieldEditor(false);
        field.setAllowsUndo(false);
        field.setUsesFontPanel(false);
        field.setUsesRuler(false);
        field.setUsesFindBar(false);
        field.setDrawsBackground(false);
        field.setContinuousSpellCheckingEnabled(false);
        field.setGrammarCheckingEnabled(false);
        field.setAutomaticQuoteSubstitutionEnabled(false);
        field.setAutomaticTextCompletionEnabled(false);
        field.setHorizontallyResizable(false);
        field.setVerticallyResizable(true);
        field.setMinSize(size);
        field.setMaxSize(NSSize::new(size.width, CGFloat::MAX));
        field.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        field.unregisterDraggedTypes();
        field
    }

    /// Takes the key that the field sent last, for the action of the window.
    pub(super) fn take_key(&self) -> Option<(Key, Press)> {
        self.ivars().pressed.take()
    }

    /// Sends Tab to `tab`.
    pub(super) fn set_tab_target(&self, tab: TabTarget) {
        self.ivars().tab.set(tab);
    }

    /// Gives assistive technology `text` as the value of the field.
    pub(super) fn set_spoken_value(&self, text: &str) {
        *self.ivars().spoken_value.borrow_mut() = NSString::from_str(text);
    }

    /// Puts the key cap down for Tab, then tells the window about `key`.
    fn send_key(&self, key: Key, press: Press) {
        if key == Key::Tab {
            self.ivars().key_cap.press();
        }
        self.ivars().pressed.set(Some((key, press)));
        let ivars = self.ivars();
        let application = NSApplication::sharedApplication(self.mtm());
        // SAFETY: the target implements the action, taking the field, and the app keeps the
        // target alive while it runs.
        let is_sent =
            unsafe { application.sendAction_to_from(ivars.action, Some(&ivars.target), Some(self)) };
        if !is_sent {
            tracing::warn!("the practice field could not send its key");
        }
    }

    /// Moves the keyboard focus to the control after or before the field, as `route` says. Without
    /// Full Keyboard Access, the field can be the only control in the key loop, so the window then
    /// takes the focus.
    fn leave(&self, route: KeyRoute) {
        let Some(window) = self.window() else {
            return;
        };
        match route {
            KeyRoute::PreviousControl => window.selectPreviousKeyView(None),
            _ => window.selectNextKeyView(None),
        }
        let is_still_here = window.firstResponder().is_some_and(|responder| {
            std::ptr::addr_eq(Retained::as_ptr(&responder), std::ptr::from_ref(self))
        });
        if is_still_here {
            window.makeFirstResponder(None);
        }
    }

    /// Gives `event` to the next responder, so that the window presses its default button.
    fn pass_up(&self, event: &NSEvent) {
        // SAFETY: the next responder is a view or the window of the field, which the view tree
        // keeps alive.
        if let Some(next) = unsafe { self.nextResponder() } {
            next.keyDown(event);
        }
    }
}

/// Whether the field has the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    In,
    Out,
}

/// Shows on the border of `card` whether the field has the keyboard `focus`.
fn show_focus(card: &NSBox, focus: Focus) {
    let (color, width) = match focus {
        Focus::In => (NSColor::keyboardFocusIndicatorColor(), FOCUS_BORDER_WIDTH),
        Focus::Out => (NSColor::separatorColor(), BORDER_WIDTH),
    };
    card.setBorderColor(&color);
    card.setBorderWidth(width);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_goes_to_the_practice_while_it_takes_tab() {
        assert_eq!(
            key_route(KeyKind::Tab, Chord::Plain, TabTarget::Practice),
            KeyRoute::Practice
        );
    }

    #[test]
    fn tab_moves_the_focus_without_a_suggestion() {
        assert_eq!(
            key_route(KeyKind::Tab, Chord::Plain, TabTarget::NextControl),
            KeyRoute::NextControl
        );
    }

    #[test]
    fn shift_tab_moves_the_focus_back() {
        let routes = [TabTarget::Practice, TabTarget::NextControl]
            .map(|tab| key_route(KeyKind::Tab, Chord::Shift, tab));

        assert_eq!(routes, [KeyRoute::PreviousControl, KeyRoute::PreviousControl]);
    }

    #[test]
    fn return_goes_to_the_default_button() {
        let routes =
            [Chord::Plain, Chord::Shift].map(|chord| key_route(KeyKind::Enter, chord, TabTarget::Practice));

        assert_eq!(routes, [KeyRoute::Window, KeyRoute::Window]);
    }

    #[test]
    fn escape_leaves_the_field() {
        assert_eq!(
            key_route(KeyKind::Escape, Chord::Plain, TabTarget::Practice),
            KeyRoute::NextControl
        );
    }

    #[test]
    fn shortcut_goes_to_the_window() {
        let routes =
            [KeyKind::Other, KeyKind::Tab].map(|kind| key_route(kind, Chord::Shortcut, TabTarget::Practice));

        assert_eq!(routes, [KeyRoute::Window, KeyRoute::Window]);
    }

    #[test]
    fn letters_and_backspace_go_to_the_practice() {
        let routes = [
            (KeyKind::Other, Chord::Plain),
            (KeyKind::Other, Chord::Shift),
            (KeyKind::Other, Chord::CharacterModifier),
            (KeyKind::Backspace, Chord::Plain),
        ]
        .map(|(kind, chord)| key_route(kind, chord, TabTarget::NextControl));

        assert_eq!(routes, [KeyRoute::Practice; 4]);
    }
}
