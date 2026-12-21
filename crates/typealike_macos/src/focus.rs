//! What has keyboard focus: whether TypeAlike may suggest there, where its caret is, and the text
//! around the caret.

mod caret;
mod surroundings;
mod window_tree;

use std::cell::RefCell;

use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_application_services::{AXError, AXUIElement};
use objc2_core_foundation::{CFBoolean, CFRetained, CFString, CGRect, Type};
use objc2_foundation::NSString;
use typealike_core::controller::FocusChange;
use typealike_core::desktop::{Field, Surroundings};

use crate::accessibility::{
    FOCUSED_ELEMENT_ATTRIBUTE, FOCUSED_WINDOW_ATTRIBUTE, MAIN_WINDOW_ATTRIBUTE, MINIMIZED_ATTRIBUTE,
    ROLE_ATTRIBUTE, SUBROLE_ATTRIBUTE, TITLE_ATTRIBUTE, VALUE_ATTRIBUTE, WINDOW_ATTRIBUTE, WINDOW_ROLE,
    bound_queries, can_focused_element_hide_text, copy_attribute, copy_bool, copy_element, copy_string,
    frame, is_focused_control, is_same, is_search_field, is_secure_text, selected_range,
};
pub(crate) use crate::focus::caret::{FontFace, TextStyle};
use crate::focus::caret::{caret_bounds, is_terminal_input, terminal_screen_frame, text_style};
use crate::focus::surroundings::{
    WebPlace, field_labels, field_text, has_read_only_text_range, has_unreadable_text, web_place,
    window_title,
};
use crate::focus::window_tree::{TextBelow, search_text, walk_window};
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
const STANDARD_WINDOW_SUBROLE: &str = "AXStandardWindow";
/// The subroles of a dialog window, as a confirm dialog of Herdr or a settings dialog of Ghostty.
const DIALOG_SUBROLES: [&str; 2] = ["AXDialog", "AXSystemDialog"];

/// Follows the frontmost app and classifies whether TypeAlike may observe and type into it.
#[derive(Debug)]
pub(crate) struct FocusTracker {
    system_wide: CFRetained<AXUIElement>,
    frontmost: Option<FrontmostApp>,
    /// The window whose tree [`FocusTracker::wake_field_text`] read last.
    walked_window: Option<CFRetained<AXUIElement>>,
    /// The element of the last search below a focused element in the event that runs now, and
    /// what it found ([`FocusTracker::text_below`]).
    last_search: RefCell<Option<(CFRetained<AXUIElement>, TextBelow)>>,
}

/// The frontmost app when [`FocusTracker::refresh`] looked last.
#[derive(Debug)]
struct FrontmostApp {
    process: i32,
    name: Option<String>,
    app_id: Option<String>,
    /// Whether TypeAlike may observe and type into the app, which is not TypeAlike itself.
    is_eligible: bool,
    /// Whether the app did not answer the request for its web content tree yet, as an Electron app
    /// that still starts does.
    is_web_content_asleep: bool,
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
            last_search: RefCell::new(None),
        }
    }

    /// What the search below the focused `element` finds ([`search_text`]). One event searches
    /// each element once, because the classification, the read and the frame of the field each
    /// need the answer, and each search can delay the key.
    fn text_below(&self, element: &AXUIElement) -> TextBelow {
        if let Some((searched, found)) = &*self.last_search.borrow()
            && is_same(searched, element)
        {
            return *found;
        }
        let found = search_text(element);
        self.last_search.replace(Some((element.retain(), found)));
        found
    }

    /// Drops the answer of the last search below the focused element, as the next event can find
    /// a new tree.
    pub(crate) fn forget_search(&self) {
        self.last_search.take();
    }

    /// Observes the frontmost app; returns whether it changed since the last call.
    pub(crate) fn refresh(&mut self) -> FocusChange {
        let application = NSWorkspace::sharedWorkspace().frontmostApplication();
        let process = application
            .as_ref()
            .map(|application| application.processIdentifier());
        if process == self.frontmost_process() {
            self.wake_web_content_still_asleep(application.as_deref());
            return FocusChange::Unchanged;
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
                is_web_content_asleep: true,
            });
        self.wake_web_content_still_asleep(application.as_deref());
        FocusChange::Changed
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

    /// Locates the caret of the focused control, when it exposes one through Accessibility.
    pub(crate) fn caret(&self) -> Option<Caret> {
        caret_bounds(&*self.focused_element()?).and_then(Caret::from_bounds)
    }

    /// The color and the font face of the text before the caret of the focused control, as far as
    /// the control tells them.
    pub(crate) fn text_style(&self) -> TextStyle {
        self.focused_element()
            .map(|element| text_style(&element))
            .unwrap_or_default()
    }

    /// The frame of the focused control when it holds text, as a field does, even when it gives
    /// no caret. In an app that gives no caret, the focused element holds the text that the
    /// screen shows, also without a text selection.
    pub(crate) fn field_frame(&self) -> Option<CGRect> {
        let element = self.focused_element()?;
        let app_id = self.frontmost.as_ref().and_then(|app| app.app_id.as_deref());
        if selected_range(&element).is_none()
            && !is_surface_without_caret(&element, app_id, || self.text_below(&element))
        {
            return None;
        }
        frame(&element).filter(is_finite_frame)
    }

    fn focused_element(&self) -> Option<CFRetained<AXUIElement>> {
        copy_element(&self.system_wide, FOCUSED_ELEMENT_ATTRIBUTE)
    }

    /// Reads the tree of the focused window of the frontmost app, once for each window. Word builds
    /// the text area of a document only after an assistive app reads the tree of its window, and
    /// each new document window needs its own read.
    pub(crate) fn wake_field_text(&mut self) {
        let Some(window) = self
            .frontmost_process()
            .map(application_element)
            .and_then(|app| copy_element(&app, FOCUSED_WINDOW_ATTRIBUTE))
        else {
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
    /// can hide its text, for a control that takes no typed text, for a text range that the user
    /// cannot edit, and for an element without text that holds a password field.
    pub(crate) fn field(&self) -> Field {
        if self.is_frontmost_eligible()
            && !can_focused_element_hide_text(&self.system_wide)
            && !is_focused_control(&self.system_wide)
            && !self
                .focused_element()
                .is_some_and(|element| holds_no_typed_text(&element, || self.text_below(&element)))
        {
            Field::Open
        } else {
            Field::Excluded
        }
    }

    pub(crate) fn surroundings(&self) -> Surroundings {
        let element = self.focused_element();
        let app_element = self.frontmost_process().map(application_element);
        let app_id = self.frontmost.as_ref().and_then(|app| app.app_id.clone());
        let shows_text_only_on_screen = element.as_deref().is_some_and(|element| {
            shows_text_only_on_screen(element, app_id.as_deref(), || self.text_below(element))
        });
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
        };
        #[cfg(feature = "suggestion-log")]
        crate::suggestion_log::field(element.as_deref(), &surroundings, shows_text_only_on_screen);
        surroundings
    }
}

/// Whether the focused `element` takes no typed text because of what it holds: a text range that
/// the user cannot edit, or no text and a password field below it ([`hides_password_field`]).
/// `text_below` searches below the element.
fn holds_no_typed_text(element: &AXUIElement, text_below: impl FnOnce() -> TextBelow) -> bool {
    let has_text_range = selected_range(element).is_some();
    has_read_only_text_range(element, has_text_range)
        || hides_password_field(
            has_text_range,
            || copy_attribute(element, VALUE_ATTRIBUTE).is_some(),
            || text_below() == TextBelow::PasswordField,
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
/// field of an app that gives no caret does not tell where the caret is. `text_below` searches
/// below the element.
fn shows_text_only_on_screen(
    element: &AXUIElement,
    app_id: Option<&str>,
    text_below: impl FnOnce() -> TextBelow,
) -> bool {
    is_terminal_input(element)
        || (is_surface_without_caret(element, app_id, text_below) && caret_bounds(element).is_none())
}

/// Whether `element`, the focused element of the app `app_id`, is a surface that shows its text
/// only on the screen: the surface of an app that gives no caret ([`gives_no_caret`]), or a window
/// that draws its text itself ([`is_window_without_text`]). A sheet or a dialog of an app that
/// gives no caret is not that surface: it shows no terminal. `text_below` searches below the
/// element.
fn is_surface_without_caret(
    element: &AXUIElement,
    app_id: Option<&str>,
    text_below: impl FnOnce() -> TextBelow,
) -> bool {
    let role = copy_string(element, ROLE_ATTRIBUTE);
    let subrole = || copy_string(element, SUBROLE_ATTRIBUTE);
    if gives_no_caret(app_id) {
        return !is_dialog(role.as_deref(), subrole().as_deref());
    }
    is_window_without_text(
        role.as_deref(),
        subrole,
        || selected_range(element).is_some() || caret_bounds(element).is_some(),
        text_below,
    )
}

/// Whether an element with `role` and `subrole` is a standard window that draws its text itself,
/// as the window of an app of gpui: it gives no text range and no caret
/// (`has_text_range_or_caret`), and the search below it finds no text (`text_below`). A search
/// that stops at a limit, a static text, as in a dialog, and a field, as in a chat app, rule it
/// out. Each read runs only when the reads before it do not rule out the window.
fn is_window_without_text(
    role: Option<&str>,
    subrole: impl FnOnce() -> Option<String>,
    has_text_range_or_caret: impl FnOnce() -> bool,
    text_below: impl FnOnce() -> TextBelow,
) -> bool {
    role == Some(WINDOW_ROLE)
        && subrole().as_deref() == Some(STANDARD_WINDOW_SUBROLE)
        && !has_text_range_or_caret()
        && text_below() == TextBelow::NoText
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
    pub(crate) window_title: Option<String>,
    /// The window of the field, else the focused window of its app. The text view of some apps,
    /// as Telegram, gives no window.
    pub(crate) window: Option<CFRetained<AXUIElement>>,
}

/// Returns the focused field of the app of `process`, or `None` for a password field.
pub(crate) fn focused_field(process: i32) -> Option<FocusedField> {
    let app = application_element(process);
    let element = copy_element(&app, FOCUSED_ELEMENT_ATTRIBUTE)?;
    if is_secure_text(&element) {
        return None;
    }
    let app_id = NSRunningApplication::runningApplicationWithProcessIdentifier(process)
        .and_then(|application| application.bundleIdentifier())
        .map(|identifier| identifier.to_string());
    Some(FocusedField {
        frame: terminal_screen_frame(&element).or_else(|| frame(&element))?,
        caret: caret_bounds(&element),
        shows_text_only_on_screen: shows_text_only_on_screen(&element, app_id.as_deref(), || {
            search_text(&element)
        }),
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
    fn standard_window_without_a_caret_and_without_text_below_draws_its_text_itself() {
        let is_surface = is_window_without_text(
            Some("AXWindow"),
            || Some("AXStandardWindow".to_owned()),
            || false,
            || TextBelow::NoText,
        );

        assert!(is_surface);
    }

    #[test]
    fn standard_window_with_text_below_or_a_search_that_stopped_shows_text_of_its_own() {
        let searches = [TextBelow::Text, TextBelow::PasswordField, TextBelow::Unknown];

        let answers = searches.map(|text_below| {
            is_window_without_text(
                Some("AXWindow"),
                || Some("AXStandardWindow".to_owned()),
                || false,
                || text_below,
            )
        });

        assert_eq!(answers, [false; 3]);
    }

    #[test]
    fn standard_window_with_a_text_range_or_a_caret_needs_no_search() {
        let is_surface = is_window_without_text(
            Some("AXWindow"),
            || Some("AXStandardWindow".to_owned()),
            || true,
            || unreachable!("no search"),
        );

        assert!(!is_surface);
    }

    #[test]
    fn dialog_window_and_other_elements_are_no_window_without_text_and_need_no_search() {
        let elements = [
            (Some("AXWindow"), Some("AXDialog")),
            (Some("AXWindow"), None),
            (Some("AXTextArea"), Some("AXStandardWindow")),
            (Some("AXSheet"), None),
            (None, None),
        ];

        let answers = elements.map(|(role, subrole)| {
            is_window_without_text(
                role,
                || subrole.map(str::to_owned),
                || unreachable!("no read of the caret"),
                || unreachable!("no search"),
            )
        });

        assert_eq!(answers, [false; 5]);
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

    #[test]
    fn this_process_is_own_process() {
        let process = i32::try_from(std::process::id()).unwrap();

        assert!(is_own_process(process));
    }
}
