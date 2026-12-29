//! What has keyboard focus: whether TypeAlike may suggest there, where its caret is, and the text
//! around the caret.

mod caret;
mod surroundings;
mod window_tree;

use std::cell::OnceCell;
use std::time::Duration;

use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CGRect};
use objc2_foundation::NSString;
use typealike_core::controller::FocusChange;
use typealike_core::desktop::{Field, Surroundings};

use crate::accessibility::{
    FOCUSED_ELEMENT_ATTRIBUTE, FOCUSED_WINDOW_ATTRIBUTE, MAIN_WINDOW_ATTRIBUTE, MINIMIZED_ATTRIBUTE,
    ROLE_ATTRIBUTE, SUBROLE_ATTRIBUTE, TITLE_ATTRIBUTE, VALUE_ATTRIBUTE, WINDOW_ATTRIBUTE, bound_queries,
    can_element_hide_text, can_focused_element_hide_text, copy_attribute, copy_bool, copy_element,
    copy_string, frame, is_control_element, is_same, is_search_field, is_secure_text, selected_range,
};
pub(crate) use crate::focus::caret::{FontFace, TextStyle};
use crate::focus::caret::{caret_bounds, is_terminal_input, terminal_screen_frame, text_style};
use crate::focus::surroundings::{
    WebPlace, field_labels, field_text, has_read_only_text_range, has_unreadable_text, web_place,
    window_title,
};
#[cfg(feature = "suggestion-log")]
pub(crate) use crate::focus::window_tree::WindowSearchFacts;
use crate::focus::window_tree::{FocusedElement, MAX_READ_SEARCH_TIME, MAX_SEARCH_TIME, walk_window};
use crate::geometry::{Caret, intersection, is_finite_frame};

const MANUAL_ACCESSIBILITY_ATTRIBUTE: &str = "AXManualAccessibility";
const ENHANCED_USER_INTERFACE_ATTRIBUTE: &str = "AXEnhancedUserInterface";
const CHROMIUM_BROWSER_BUNDLE_PREFIXES: [&str; 7] = [
    "com.google.chrome",
    "org.chromium.chromium",
    "com.brave.browser",
    "com.microsoft.edgemac",
    "company.thebrowser.",
    "com.vivaldi.vivaldi",
    "com.operasoftware.opera",
];
/// The apps whose focused element gives no caret through Accessibility, by the start of their
/// bundle identifier in lowercase. The terminal of Ghostty gives its mouse selection as its
/// selection. Herdr draws its whole window itself and gives no element with text.
const NO_CARET_BUNDLE_PREFIXES: [&str; 2] = ["com.mitchellh.ghostty", "dev.herdr."];
const SHEET_ROLE: &str = "AXSheet";
/// The subroles of a dialog window, as a confirm dialog of Herdr or a settings dialog of Ghostty.
const DIALOG_SUBROLES: [&str; 2] = ["AXDialog", "AXSystemDialog"];

/// A look at the focused control.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FieldLook {
    /// The caret, when the control exposes one through Accessibility.
    pub(crate) caret: Option<Caret>,
    /// The frame of the control, when it holds text.
    pub(crate) field_frame: Option<CGRect>,
}

/// Follows the frontmost app and classifies whether TypeAlike may observe and type into it.
#[derive(Debug)]
pub(crate) struct FocusTracker {
    system_wide: CFRetained<AXUIElement>,
    frontmost: Option<FrontmostApp>,
    /// The window whose tree [`FocusTracker::wake_field_text`] read last.
    walked_window: Option<CFRetained<AXUIElement>>,
    /// The focused element in the event that runs now ([`FocusTracker::focused`]). One event needs
    /// it several times, and each search of a window can delay the key.
    focused: OnceCell<Option<FocusedElement>>,
    /// The focused element of the newest event that needed it before the event that runs now.
    earlier_focused: Option<FocusedElement>,
    /// The element of the newest look at the caret ([`FocusTracker::look`]).
    looked_element: Option<CFRetained<AXUIElement>>,
}

/// The frontmost app when [`FocusTracker::refresh`] looked last.
#[derive(Debug)]
struct FrontmostApp {
    process: i32,
    name: Option<String>,
    app_id: Option<String>,
    /// Whether TypeAlike may observe and type into the app, which is not TypeAlike itself.
    is_eligible: bool,
    /// Whether the app is a regular app ([`is_regular_app`]).
    is_regular: bool,
    /// Whether the app did not answer the request for its web content tree yet, as an Electron app
    /// that still starts does.
    is_web_content_asleep: bool,
    place: FocusedPlace,
}

/// What tells the place with the focus in an app apart from the other windows, tabs and panes of
/// the app. The titles and the frames of two tabs can be equal, and a program in a terminal changes
/// the title of its tab.
#[derive(Debug, Default)]
struct FocusedPlace {
    /// The focused window of the app. Each tab of a tab bar of macOS is a window, as in Ghostty.
    window: Option<CFRetained<AXUIElement>>,
    /// The focused element of an app that gives no caret ([`gives_no_caret`]). Each pane of a
    /// window of Ghostty has its own.
    terminal: Option<CFRetained<AXUIElement>>,
}

impl FocusedPlace {
    /// Takes the elements of `now`, and returns whether another window or another terminal has the
    /// focus. An element that `now` lacks keeps the element from before, because a read that failed
    /// tells nothing.
    fn follow(&mut self, now: Self) -> FocusChange {
        let is_another_window = is_replaced(&mut self.window, now.window);
        let is_another_terminal = is_replaced(&mut self.terminal, now.terminal);
        if is_another_window || is_another_terminal {
            FocusChange::Changed
        } else {
            FocusChange::Unchanged
        }
    }
}

/// Puts `now` in place of `kept` when there is one, and returns whether they differ.
fn is_replaced(kept: &mut Option<CFRetained<AXUIElement>>, now: Option<CFRetained<AXUIElement>>) -> bool {
    let Some(now) = now else {
        return false;
    };
    let before = kept.replace(now);
    before.is_some() && before != *kept
}

impl FocusTracker {
    pub(crate) fn new() -> Self {
        // SAFETY: plain call.
        let system_wide = unsafe { AXUIElement::new_system_wide() };
        bound_queries(&system_wide);
        Self {
            system_wide,
            frontmost: None,
            walked_window: None,
            focused: OnceCell::new(),
            earlier_focused: None,
            looked_element: None,
        }
    }

    /// Drops the focused element of the event before, as the user can move the focus between events.
    /// Only a look at the caret can use it again ([`FocusTracker::look`]).
    pub(crate) fn forget_focused_element(&mut self) {
        if let Some(Some(focused)) = self.focused.take() {
            self.earlier_focused = Some(focused);
        }
    }

    /// Observes the frontmost app and its focused window; returns whether another app, or another
    /// window, tab or terminal of the app, has the focus since the last call.
    pub(crate) fn refresh(&mut self) -> FocusChange {
        let application = NSWorkspace::sharedWorkspace().frontmostApplication();
        let process = application
            .as_ref()
            .map(|application| application.processIdentifier());
        if process == self.frontmost_process() {
            self.wake_web_content_still_asleep(application.as_deref());
            let place = self.read_place();
            return self
                .frontmost
                .as_mut()
                .map_or(FocusChange::Unchanged, |app| app.place.follow(place));
        }
        self.frontmost = application
            .as_ref()
            .zip(process)
            .map(|(application, process)| FrontmostApp {
                process,
                name: application.localizedName().map(|name| name.to_string()),
                app_id: application
                    .bundleIdentifier()
                    .map(|identifier| identifier.to_string()),
                is_eligible: !is_own_process(process),
                is_regular: is_regular_app(application),
                is_web_content_asleep: true,
                place: FocusedPlace::default(),
            });
        self.wake_web_content_still_asleep(application.as_deref());
        let place = self.read_place();
        if let Some(app) = &mut self.frontmost {
            app.place = place;
        }
        FocusChange::Changed
    }

    /// Reads the place with the focus in the frontmost app, or nothing in an app that TypeAlike
    /// does not observe.
    fn read_place(&self) -> FocusedPlace {
        let Some(app) = self.frontmost.as_ref().filter(|app| app.is_eligible) else {
            return FocusedPlace::default();
        };
        FocusedPlace {
            window: copy_element(&application_element(app.process), FOCUSED_WINDOW_ATTRIBUTE),
            terminal: gives_no_caret(app.app_id.as_deref())
                .then(|| self.focused_element())
                .flatten(),
        }
    }

    /// Asks the frontmost app for its web content tree until it answers. An app that still starts
    /// cannot answer the first request, and it builds no tree without one.
    fn wake_web_content_still_asleep(&mut self, application: Option<&NSRunningApplication>) {
        let Some(frontmost) = self
            .frontmost
            .as_mut()
            .filter(|app| app.is_eligible && app.is_web_content_asleep)
        else {
            return;
        };
        let Some(application) = application else {
            return;
        };
        frontmost.is_web_content_asleep = !wake_web_accessibility(application);
    }

    /// The process of the frontmost app when [`refresh`](Self::refresh) looked last.
    pub(crate) fn frontmost_process(&self) -> Option<i32> {
        self.frontmost.as_ref().map(|app| app.process)
    }

    fn is_frontmost_eligible(&self) -> bool {
        self.frontmost.as_ref().is_some_and(|app| app.is_eligible)
    }

    /// Looks at the caret and the frame of the focused control, without a search of the focused
    /// window when the search of an earlier event still holds. The keys and the settle of the input
    /// always search again, and a look decides only where the ghost text shows. Thus an old answer
    /// can never open a field that takes no text.
    pub(crate) fn look(&mut self) -> FieldLook {
        self.looked_element = self.element_for_look();
        self.looked_element
            .as_deref()
            .map(|element| FieldLook {
                caret: caret_bounds(element).and_then(Caret::from_bounds),
                field_frame: self.field_frame(element),
            })
            .unwrap_or_default()
    }

    fn element_for_look(&self) -> Option<CFRetained<AXUIElement>> {
        if self.focused.get().is_some() {
            return self.focused_element();
        }
        let reported = self.reported_element()?;
        self.earlier_focused
            .as_ref()
            .and_then(|earlier| earlier.element_for_look(&reported).cloned())
            .or_else(|| self.focused_element())
    }

    /// The color and the font face of the text before the caret of the last look, as far as the
    /// control tells them.
    pub(crate) fn text_style(&self) -> TextStyle {
        self.looked_element.as_deref().map(text_style).unwrap_or_default()
    }

    /// The frame of `element`, the focused control, when it holds text, as a field does, even when
    /// it gives no caret. In an app that gives no caret, the focused element holds the text that
    /// the screen shows, also without a text selection.
    fn field_frame(&self, element: &AXUIElement) -> Option<CGRect> {
        if selected_range(element).is_none() && !is_surface_without_caret(element, self.frontmost_app_id()) {
            return None;
        }
        frame(element).filter(is_finite_frame)
    }

    fn frontmost_app_id(&self) -> Option<&str> {
        self.frontmost.as_ref()?.app_id.as_deref()
    }

    /// The element that the app in front reports as focused.
    fn reported_element(&self) -> Option<CFRetained<AXUIElement>> {
        copy_element(&self.system_wide, FOCUSED_ELEMENT_ATTRIBUTE)
    }

    /// The focused element ([`field_in_focused_window`]).
    fn focused(&self) -> Option<&FocusedElement> {
        self.focused
            .get_or_init(|| {
                self.reported_element()
                    .map(|element| field_in_focused_window(element, self.frontmost_app_id(), MAX_SEARCH_TIME))
            })
            .as_ref()
    }

    fn focused_element(&self) -> Option<CFRetained<AXUIElement>> {
        self.focused().map(|focused| focused.element.clone())
    }

    /// Reads the tree of the focused window of the frontmost app, once for each window. Word builds
    /// the text area of a document only after an assistive app reads the tree of its window, and
    /// each new document window needs its own read.
    pub(crate) fn wake_field_text(&mut self) {
        let Some(window) = self.frontmost.as_ref().and_then(|app| app.place.window.clone()) else {
            return;
        };
        if self
            .walked_window
            .as_deref()
            .is_some_and(|walked| is_same(walked, &window))
        {
            return;
        }
        walk_window(&window);
        self.walked_window = Some(window);
    }

    /// Classifies the focused control right now: excluded for ineligible apps, for a control that
    /// can hide its text, for a text range that the user cannot edit, and for an element without
    /// text that holds a password field. A control for a control that takes no typed text or only a
    /// number.
    pub(crate) fn field(&self) -> Field {
        if !self.is_frontmost_eligible() || can_focused_element_hide_text(&self.system_wide) {
            return Field::Excluded;
        }
        match self.focused() {
            Some(focused) if can_element_hide_text(&focused.element) => Field::Excluded,
            Some(focused) if is_control_element(&focused.element) => Field::Control,
            Some(focused) if holds_no_typed_text(focused) => Field::Excluded,
            _ => Field::Open,
        }
    }

    pub(crate) fn surroundings(&self) -> Surroundings {
        let element = self.focused_element();
        let app_element = self.frontmost_process().map(application_element);
        let app_id = self.frontmost.as_ref().and_then(|app| app.app_id.clone());
        let shows_text_only_on_screen = element
            .as_deref()
            .is_some_and(|element| shows_text_only_on_screen(element, app_id.as_deref()));
        let web_place = element.as_deref().map_or(WebPlace::Unknown, web_place);
        let is_outside_web_pages = matches!(web_place, WebPlace::OutsidePages);
        let surroundings = Surroundings {
            app_name: self.frontmost.as_ref().and_then(|app| app.name.clone()),
            app_id,
            app_path: None,
            window_title: window_title(element.as_deref(), app_element.as_deref()),
            field_labels: element.as_deref().map(field_labels).unwrap_or_default(),
            domain: match web_place {
                WebPlace::Page { domain } => domain,
                WebPlace::OutsidePages | WebPlace::Unknown => None,
            },
            is_outside_web_pages,
            field_text: element
                .as_deref()
                .filter(|_| !shows_text_only_on_screen)
                .and_then(field_text),
            is_caret_line_hidden: element.as_deref().is_some_and(is_terminal_input),
            is_search_field: element.as_deref().is_some_and(is_search_field),
            has_unreadable_text: shows_text_only_on_screen
                || element.as_deref().is_some_and(has_unreadable_text),
            shows_text_only_on_screen,
            is_window_without_field: self.frontmost.as_ref().is_some_and(|app| app.is_regular)
                && self.focused().is_some_and(is_window_without_field),
        };
        #[cfg(feature = "suggestion-log")]
        crate::suggestion_log::field(
            element.as_deref(),
            &surroundings,
            shows_text_only_on_screen,
            self.focused().and_then(|focused| focused.window_search),
        );
        surroundings
    }
}

/// The text field that has the focus in `element`, the element that the app `app_id` reports as
/// focused, when that element is a window. `RSCode` always reports its window, and only the field
/// below it says that it has the focus. Any other element, and the window of an app that gives no
/// caret ([`gives_no_caret`]), stays the focused element. The search takes at most `max_time`.
fn field_in_focused_window(
    element: CFRetained<AXUIElement>,
    app_id: Option<&str>,
    max_time: Duration,
) -> FocusedElement {
    if gives_no_caret(app_id) {
        return FocusedElement::reported(element);
    }
    FocusedElement::find(element, max_time)
}

/// Whether `focused` is a standard window without a field that gives no caret, in which the app can
/// draw a terminal. The window of Telegram gives its caret, so it is none.
fn is_window_without_field(focused: &FocusedElement) -> bool {
    focused.is_window_without_field() && caret_bounds(&focused.element).is_none()
}

/// Whether `application` is a regular app, with an icon in the Dock. A sign-in window of macOS
/// belongs to an app without one.
fn is_regular_app(application: &NSRunningApplication) -> bool {
    application.activationPolicy() == NSApplicationActivationPolicy::Regular
}

/// Whether the element of `focused` takes no typed text because of what it holds: a text range
/// that the user cannot edit, or no text and a password field below it ([`hides_password_field`]).
fn holds_no_typed_text(focused: &FocusedElement) -> bool {
    let element = &focused.element;
    let has_text_range = selected_range(element).is_some();
    has_read_only_text_range(element, has_text_range)
        || hides_password_field(
            has_text_range,
            || copy_attribute(element, VALUE_ATTRIBUTE).is_some(),
            || focused.holds_password_field(),
        )
}

/// Whether a focused element hides a password field: it holds no text, neither a text range
/// (`has_text_range`) nor a value (`has_value`), and the search below it finds a password field
/// (`holds_password_field`). A sign-in dialog of macOS gives the focus to its window before its
/// password field shows in the tree. The reads run only for an element without a text range.
fn hides_password_field(
    has_text_range: bool,
    has_value: impl FnOnce() -> bool,
    holds_password_field: impl FnOnce() -> bool,
) -> bool {
    !has_text_range && !has_value() && holds_password_field()
}

/// Asks a Chromium or Electron app to build the accessibility tree of its web content, and returns
/// whether the app answered. These apps skip that tree until an assistive app sets an attribute on
/// them. Other apps answer that they do not know the attribute.
fn wake_web_accessibility(application: &NSRunningApplication) -> bool {
    let bundle_identifier = application
        .bundleIdentifier()
        .map(|identifier| identifier.to_string());
    let attribute = web_accessibility_attribute(bundle_identifier.as_deref());
    let element = application_element(application.processIdentifier());
    // SAFETY: plain call on a valid element, with a CFBoolean value as both attributes expect.
    let error =
        unsafe { element.set_attribute_value(&CFString::from_static_str(attribute), CFBoolean::new(true)) };
    tracing::debug!(
        attribute,
        code = error.0,
        "asked the frontmost app for its web content"
    );
    error != AXError::CannotComplete
}

/// Picks the attribute that wakes the web content tree of the app with `bundle_identifier`.
fn web_accessibility_attribute(bundle_identifier: Option<&str>) -> &'static str {
    let is_chromium_browser = bundle_identifier.is_some_and(|identifier| {
        let identifier = identifier.to_ascii_lowercase();
        CHROMIUM_BROWSER_BUNDLE_PREFIXES
            .iter()
            .any(|prefix| identifier.starts_with(prefix))
    });
    // Window managers misplace the windows of apps with the enhanced user interface, so only these get it.
    if is_chromium_browser {
        ENHANCED_USER_INTERFACE_ATTRIBUTE
    } else {
        MANUAL_ACCESSIBILITY_ATTRIBUTE
    }
}

/// Whether `element`, the focused field of the app `app_id`, shows its text only on the screen. The
/// input box of a terminal of xterm.js never holds the text of the terminal, and the text of a
/// field of an app that gives no caret does not tell where the caret is.
fn shows_text_only_on_screen(element: &AXUIElement, app_id: Option<&str>) -> bool {
    is_terminal_input(element)
        || (is_surface_without_caret(element, app_id) && caret_bounds(element).is_none())
}

/// Whether `element`, the focused element of the app `app_id`, is the surface of an app that gives
/// no caret ([`gives_no_caret`]), which shows its text only on the screen. A sheet or a dialog of
/// such an app is not that surface: it shows no terminal.
fn is_surface_without_caret(element: &AXUIElement, app_id: Option<&str>) -> bool {
    gives_no_caret(app_id)
        && !is_dialog(
            copy_string(element, ROLE_ATTRIBUTE).as_deref(),
            copy_string(element, SUBROLE_ATTRIBUTE).as_deref(),
        )
}

/// Whether an element with `role` and `subrole` is a sheet or a dialog window.
fn is_dialog(role: Option<&str>, subrole: Option<&str>) -> bool {
    role == Some(SHEET_ROLE) || subrole.is_some_and(|subrole| DIALOG_SUBROLES.contains(&subrole))
}

/// Whether the app with `bundle_identifier` gives no caret through Accessibility
/// ([`NO_CARET_BUNDLE_PREFIXES`]). Without a caret, the text of its focused element does not tell
/// where the caret is, so TypeAlike reads it from the screen.
fn gives_no_caret(bundle_identifier: Option<&str>) -> bool {
    bundle_identifier.is_some_and(|identifier| {
        let identifier = identifier.to_ascii_lowercase();
        NO_CARET_BUNDLE_PREFIXES
            .iter()
            .any(|prefix| identifier.starts_with(prefix))
    })
}

/// The AX element of the app of `process`, whose queries are bounded.
fn application_element(process: i32) -> CFRetained<AXUIElement> {
    // SAFETY: plain call.
    let app = unsafe { AXUIElement::new_application(process) };
    bound_queries(&app);
    app
}

fn is_own_process(process: i32) -> bool {
    u32::try_from(process).is_ok_and(|process| process == std::process::id())
}

/// The focused field of an app, which does not hide its text.
pub(crate) struct FocusedField {
    pub(crate) element: CFRetained<AXUIElement>,
    /// The frame of the field. For the input box of a terminal of xterm.js, the frame of the
    /// terminal screen, which shows the text of that box.
    pub(crate) frame: CGRect,
    pub(crate) caret: Option<CGRect>,
    /// Whether the field shows its text only on the screen, as a terminal does. Its lines on the
    /// screen are then its text.
    pub(crate) shows_text_only_on_screen: bool,
    /// Whether the field is the window itself, in which the app can draw a terminal
    /// ([`is_window_without_field`]).
    pub(crate) is_window_without_field: bool,
    pub(crate) window_title: Option<String>,
    /// The window of the field, else the focused window of its app. The text view of some apps,
    /// as Telegram, gives no window.
    pub(crate) window: Option<CFRetained<AXUIElement>>,
}

impl FocusedField {
    /// Whether only the pixels of the field tell its text and its cursor.
    pub(crate) fn is_drawn(&self) -> bool {
        self.shows_text_only_on_screen || self.is_window_without_field
    }
}

/// Returns the focused field of the app of `process`, or `None` for a password field. Only for the
/// thread of the screen reads, because its search of a window can take
/// [`MAX_READ_SEARCH_TIME`].
pub(crate) fn focused_field(process: i32) -> Option<FocusedField> {
    let app = application_element(process);
    let application = NSRunningApplication::runningApplicationWithProcessIdentifier(process);
    let app_id = application
        .as_ref()
        .and_then(|application| application.bundleIdentifier())
        .map(|identifier| identifier.to_string());
    let reported = copy_element(&app, FOCUSED_ELEMENT_ATTRIBUTE)?;
    let focused = field_in_focused_window(reported, app_id.as_deref(), MAX_READ_SEARCH_TIME);
    let is_window_without_field =
        application.as_deref().is_some_and(is_regular_app) && is_window_without_field(&focused);
    let element = focused.element;
    if is_secure_text(&element) {
        return None;
    }
    Some(FocusedField {
        frame: terminal_screen_frame(&element).or_else(|| frame(&element))?,
        caret: caret_bounds(&element),
        shows_text_only_on_screen: shows_text_only_on_screen(&element, app_id.as_deref()),
        is_window_without_field,
        window_title: window_title(Some(&element), Some(&app)),
        window: copy_element(&element, WINDOW_ATTRIBUTE)
            .or_else(|| copy_element(&app, FOCUSED_WINDOW_ATTRIBUTE)),
        element,
    })
}

/// The process of the running app with the bundle identifier `app_id`, when it is not TypeAlike.
pub(crate) fn process_of_app(app_id: &str) -> Option<i32> {
    NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(app_id))
        .iter()
        .map(|application| application.processIdentifier())
        .find(|&process| !is_own_process(process))
}

/// The front window of an app that can be without the focus.
pub(crate) struct FrontWindow {
    pub(crate) window: CFRetained<AXUIElement>,
    pub(crate) frame: CGRect,
    pub(crate) title: Option<String>,
    /// The element in the window, not the window itself, that has the focus of the app, when the
    /// app gives one there.
    pub(crate) focused: Option<CFRetained<AXUIElement>>,
    /// The part of the frame of the focused element in the window, else the frame of the window.
    pub(crate) field: CGRect,
}

/// Returns the front window of the app of `process`: its focused window, else its main window.
/// `None` when the app has no such window, the window is minimized, or the focused element of the
/// app is a password field.
pub(crate) fn front_window(process: i32) -> Option<FrontWindow> {
    let app = application_element(process);
    let focused = copy_element(&app, FOCUSED_ELEMENT_ATTRIBUTE);
    if focused.as_deref().is_some_and(is_secure_text) {
        return None;
    }
    let window =
        copy_element(&app, FOCUSED_WINDOW_ATTRIBUTE).or_else(|| copy_element(&app, MAIN_WINDOW_ATTRIBUTE))?;
    if copy_bool(&window, MINIMIZED_ATTRIBUTE) == Some(true) {
        return None;
    }
    let window_frame = frame(&window).filter(is_finite_frame)?;
    let focused = focused.filter(|element| {
        !is_same(element, &window)
            && copy_element(element, WINDOW_ATTRIBUTE)
                .is_some_and(|parent_window| is_same(&parent_window, &window))
    });
    let field = focused
        .as_deref()
        .and_then(frame)
        .and_then(|focused_frame| intersection(focused_frame, window_frame))
        .unwrap_or(window_frame);
    Some(FrontWindow {
        title: copy_string(&window, TITLE_ATTRIBUTE),
        frame: window_frame,
        window,
        focused,
        field,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_browsers_get_the_enhanced_user_interface_switch() {
        let bundle_identifiers = [
            Some("com.google.Chrome"),
            Some("com.google.Chrome.canary"),
            Some("com.brave.Browser"),
            Some("com.microsoft.edgemac"),
            Some("company.thebrowser.Browser"),
        ];

        let attributes = bundle_identifiers.map(web_accessibility_attribute);

        assert_eq!(attributes, [ENHANCED_USER_INTERFACE_ATTRIBUTE; 5]);
    }

    #[test]
    fn other_apps_get_the_manual_accessibility_switch() {
        let bundle_identifiers = [
            Some("com.microsoft.VSCode"),
            Some("com.tinyspeck.slackmacgap"),
            Some("com.apple.TextEdit"),
            None,
        ];

        let attributes = bundle_identifiers.map(web_accessibility_attribute);

        assert_eq!(attributes, [MANUAL_ACCESSIBILITY_ATTRIBUTE; 4]);
    }

    #[test]
    fn ghostty_and_herdr_give_no_caret() {
        let bundle_identifiers = [
            Some("com.mitchellh.ghostty"),
            Some("com.mitchellh.ghostty.debug"),
            Some("dev.herdr.app"),
            Some("dev.herdr.app.preview"),
        ];

        let answers = bundle_identifiers.map(gives_no_caret);

        assert_eq!(answers, [true; 4]);
    }

    #[test]
    fn other_apps_give_their_caret_as_the_selection() {
        let bundle_identifiers = [
            Some("com.apple.Terminal"),
            Some("com.microsoft.VSCode"),
            Some("dev.zed.Zed"),
            None,
        ];

        let answers = bundle_identifiers.map(gives_no_caret);

        assert_eq!(answers, [false; 4]);
    }

    #[test]
    fn sheet_and_dialog_windows_are_dialogs() {
        let elements = [
            (Some("AXSheet"), None),
            (Some("AXWindow"), Some("AXDialog")),
            (Some("AXWindow"), Some("AXSystemDialog")),
        ];

        let answers = elements.map(|(role, subrole)| is_dialog(role, subrole));

        assert_eq!(answers, [true; 3]);
    }

    #[test]
    fn terminal_surfaces_are_not_dialogs() {
        let elements = [
            (Some("AXTextArea"), None),
            (Some("AXWindow"), Some("AXStandardWindow")),
            (Some("AXGroup"), None),
            (None, None),
        ];

        let answers = elements.map(|(role, subrole)| is_dialog(role, subrole));

        assert_eq!(answers, [false; 4]);
    }

    #[test]
    fn element_without_text_hides_the_password_field_below_it() {
        assert!(hides_password_field(false, || false, || true));
    }

    #[test]
    fn element_without_text_and_without_a_password_field_below_it_hides_none() {
        assert!(!hides_password_field(false, || false, || false));
    }

    #[test]
    fn element_with_a_text_range_or_a_value_hides_no_password_field_and_skips_the_search() {
        let elements = [(true, false), (false, true)];

        let answers = elements.map(|(has_text_range, has_value)| {
            hides_password_field(has_text_range, || has_value, || unreachable!("no search"))
        });

        assert_eq!(answers, [false; 2]);
    }

    /// A made-up window or terminal. Two elements of one process are equal, and the elements of two
    /// processes differ, as the elements of two windows do.
    fn element(process: i32) -> CFRetained<AXUIElement> {
        application_element(process)
    }

    /// What a place in the window 1 and the terminal 2 answers to a look that finds `window` and
    /// `terminal`.
    fn change_after(
        window: Option<CFRetained<AXUIElement>>,
        terminal: Option<CFRetained<AXUIElement>>,
    ) -> FocusChange {
        let mut place = FocusedPlace {
            window: Some(element(1)),
            terminal: Some(element(2)),
        };
        place.follow(FocusedPlace { window, terminal })
    }

    #[test]
    fn another_window_and_another_terminal_of_the_app_change_the_focus() {
        let changes = [
            change_after(Some(element(3)), Some(element(2))),
            change_after(Some(element(1)), Some(element(3))),
        ];

        assert_eq!(changes, [FocusChange::Changed; 2]);
    }

    #[test]
    fn same_window_and_a_read_that_failed_do_not_change_the_focus() {
        let changes = [
            change_after(Some(element(1)), Some(element(2))),
            change_after(None, Some(element(2))),
            change_after(Some(element(1)), None),
            change_after(None, None),
        ];

        assert_eq!(changes, [FocusChange::Unchanged; 4]);
    }

    #[test]
    fn first_window_that_an_app_gives_does_not_change_the_focus() {
        let mut place = FocusedPlace::default();

        let change = place.follow(FocusedPlace {
            window: Some(element(1)),
            terminal: None,
        });

        assert_eq!(change, FocusChange::Unchanged);
    }

    #[test]
    fn another_window_after_a_read_that_failed_changes_the_focus() {
        let mut place = FocusedPlace {
            window: Some(element(1)),
            terminal: None,
        };
        place.follow(FocusedPlace::default());

        let change = place.follow(FocusedPlace {
            window: Some(element(3)),
            terminal: None,
        });

        assert_eq!(change, FocusChange::Changed);
    }

    #[test]
    fn this_process_is_own_process() {
        let process = i32::try_from(std::process::id()).unwrap();

        assert!(is_own_process(process));
    }
}
