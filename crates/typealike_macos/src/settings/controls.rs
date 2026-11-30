//! The controls of the settings pages.
//!
//! It gives the labels, buttons, spinners, symbols, pop-up buttons and text areas, and the fonts
//! of their text.

use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAccessibility as _, NSAppearance, NSAppearanceNameAccessibilityHighContrastAqua,
    NSAppearanceNameAccessibilityHighContrastDarkAqua, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBorderType, NSButton, NSColor, NSControl, NSControlSize, NSControlStateValue, NSControlStateValueOff,
    NSControlStateValueOn, NSFont, NSFontWeightRegular, NSImage, NSImageSymbolConfiguration, NSImageView,
    NSLayoutConstraint, NSLayoutConstraintOrientation, NSLayoutPriorityDefaultHigh,
    NSLayoutPriorityDefaultLow, NSLineBreakMode, NSMenuItem, NSPopUpButton, NSProgressIndicator,
    NSProgressIndicatorStyle, NSResponder, NSScrollView, NSTextField, NSTextView, NSView,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSArray, NSRect, NSSize, NSString};
use typealike_core::settings_window::view;

use crate::labels::menu_label;
use crate::settings::{ActionTarget, Binder, ControlAction};
use crate::symbol::system_symbol;

const DETAIL_FONT_SIZE: CGFloat = 12.0;
const TEXT_AREA_HEIGHT: CGFloat = 120.0;
const TEXT_AREA_INSETS: NSSize = NSSize::new(4.0, 6.0);
const ICON_BUTTON_SIDE: CGFloat = 24.0;
const MENU_MAX_WIDTH: CGFloat = 320.0;
const BACK_SYMBOL: &str = "chevron.left";
/// The dark amber of warning text in a light appearance: 5.2:1 on white.
const LIGHT_WARNING_SRGB: [CGFloat; 3] = [0.616, 0.365, 0.0];
/// The darker amber of warning text in a light appearance with Increase Contrast: 7.9:1 on white.
const HIGH_CONTRAST_LIGHT_WARNING_SRGB: [CGFloat; 3] = [0.478, 0.271, 0.0];

/// The pop-up menu of a row, which picks one of its entries. The menu rebuilds its entries only
/// when they change, so that an open menu stays open.
#[derive(Debug)]
pub(super) struct MenuChoices {
    pub(super) menu: Retained<NSPopUpButton>,
    titles: Vec<String>,
}

impl MenuChoices {
    /// Makes a menu without entries, which sends the pick action to the target.
    pub(super) fn new(target: &ActionTarget, main_thread: MainThreadMarker) -> Self {
        Self {
            menu: pop_up_button(target, main_thread),
            titles: Vec::new(),
        }
    }

    /// Shows an entry for each of `titles`, with the entry at `selected` picked.
    pub(super) fn render(&mut self, titles: Vec<String>, selected: usize) {
        if titles != self.titles {
            rebuild_menu(&self.menu, &titles);
            self.titles = titles;
        }
        let selected = isize::try_from(selected).expect("a menu never holds isize::MAX entries");
        self.menu.selectItemAtIndex(selected);
    }

    /// Shows the entries and the state of `picker`, whose label names the menu for assistive
    /// technology.
    pub(super) fn show_picker(&mut self, picker: &view::Picker, binder: &mut Binder<'_>) {
        self.menu
            .setAccessibilityLabel(Some(&NSString::from_str(&picker.label)));
        let titles = picker
            .choices
            .iter()
            .map(|choice| match picker.choice_text {
                view::ChoiceText::Label => menu_label(choice, binder.language),
                view::ChoiceText::Name => choice.clone(),
            })
            .collect();
        self.render(titles, picker.selected);
        self.menu.setEnabled(picker.is_enabled);
        binder.bind(&self.menu, &picker.id);
    }
}

/// Returns a pop-up button that sends the pick action to the target when the user picks an entry.
fn pop_up_button(target: &ActionTarget, main_thread: MainThreadMarker) -> Retained<NSPopUpButton> {
    let button = NSPopUpButton::new(main_thread);
    button.setPullsDown(false);
    button
        .widthAnchor()
        .constraintLessThanOrEqualToConstant(MENU_MAX_WIDTH)
        .setActive(true);
    target.connect(&button, ControlAction::Pick);
    button
}

/// Replaces the entries of `button` with one entry for each of `titles`.
fn rebuild_menu(button: &NSPopUpButton, titles: &[String]) {
    button.removeAllItems();
    let Some(menu) = button.menu() else {
        return;
    };
    for title in titles {
        // SAFETY: the item has no action, so the pop-up button sends its own action instead.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(button.mtm()),
                &NSString::from_str(title),
                None,
                &NSString::new(),
            )
        };
        menu.addItem(&item);
    }
}

/// The state of a switch or a menu item that is on when `is_on` is true.
pub(crate) fn control_state(is_on: bool) -> NSControlStateValue {
    if is_on {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    }
}

pub(super) fn spinner(main_thread: MainThreadMarker) -> Retained<NSProgressIndicator> {
    let spinner = NSProgressIndicator::new(main_thread);
    spinner.setStyle(NSProgressIndicatorStyle::Spinning);
    spinner.setControlSize(NSControlSize::Small);
    spinner.setMinValue(0.0);
    spinner.setMaxValue(f64::from(view::Permille::FULL.0));
    spinner.setHidden(true);
    spinner
}

pub(super) fn start_spinning(spinner: &NSProgressIndicator) {
    spinner.setIndeterminate(true);
    spinner.setHidden(false);
    // SAFETY: AppKit accepts no sender.
    unsafe { spinner.startAnimation(None) };
}

pub(super) fn stop_spinning(spinner: &NSProgressIndicator) {
    // SAFETY: AppKit accepts no sender.
    unsafe { spinner.stopAnimation(None) };
    spinner.setHidden(true);
}

pub(super) fn show_status(view: &NSImageView, symbol_name: &str, description: &str, tint: &NSColor) {
    view.setImage(symbol(symbol_name, description).as_deref());
    view.setContentTintColor(Some(tint));
    view.setHidden(false);
}

/// A hidden view for a symbol at the size of the small system font.
pub(super) fn small_symbol_view(main_thread: MainThreadMarker) -> Retained<NSImageView> {
    let view = NSImageView::new(main_thread);
    view.setSymbolConfiguration(Some(
        &NSImageSymbolConfiguration::configurationWithPointSize_weight(
            NSFont::smallSystemFontSize(),
            // SAFETY: the weight is a constant of AppKit.
            unsafe { NSFontWeightRegular },
        ),
    ));
    view.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultHigh,
        NSLayoutConstraintOrientation::Horizontal,
    );
    view.setHidden(true);
    view
}

/// Hides `control` from assistive technology, for a part that only repeats or decorates a text
/// that assistive technology reads elsewhere.
pub(super) fn hide_from_accessibility(control: &NSControl) {
    control.setAccessibilityElement(false);
    // AppKit still exposes the cell of a control that is hidden from assistive technology.
    if let Some(cell) = control.cell() {
        cell.setAccessibilityElement(false);
    }
}

/// The color of a warning: the system yellow in a dark appearance. On a light row the system
/// yellow is too light for text, so a light appearance gets a dark amber.
pub(super) fn warning_color() -> Retained<NSColor> {
    let provider = RcBlock::new(|appearance: NonNull<NSAppearance>| {
        // SAFETY: AppKit gives a valid appearance for the length of the call.
        let color = warning_color_in(unsafe { appearance.as_ref() });
        NonNull::new(Retained::autorelease_ptr(color)).expect("a retained color is never null")
    });
    // SAFETY: the provider returns an autoreleased color, which lives until AppKit uses it.
    unsafe { NSColor::colorWithName_dynamicProvider(None, &provider) }
}

fn warning_color_in(appearance: &NSAppearance) -> Retained<NSColor> {
    // SAFETY: the names are constants of AppKit.
    let (light, dark, high_contrast_light, high_contrast_dark) = unsafe {
        (
            NSAppearanceNameAqua,
            NSAppearanceNameDarkAqua,
            NSAppearanceNameAccessibilityHighContrastAqua,
            NSAppearanceNameAccessibilityHighContrastDarkAqua,
        )
    };
    let names = NSArray::from_slice(&[light, dark, high_contrast_light, high_contrast_dark]);
    let channels = match appearance.bestMatchFromAppearancesWithNames(&names) {
        Some(name) if *name == *light => LIGHT_WARNING_SRGB,
        Some(name) if *name == *high_contrast_light => HIGH_CONTRAST_LIGHT_WARNING_SRGB,
        _ => return NSColor::systemYellowColor(),
    };
    let [red, green, blue] = channels;
    NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0)
}

pub(super) fn symbol(name: &str, description: &str) -> Option<Retained<NSImage>> {
    let image = system_symbol(name, description);
    if image.is_none() {
        tracing::warn!(name, "settings symbol is unavailable");
    }
    image
}

pub(super) fn label(font: &NSFont, main_thread: MainThreadMarker) -> Retained<NSTextField> {
    let label = NSTextField::labelWithString(&NSString::new(), main_thread);
    label.setFont(Some(font));
    label
}

pub(super) fn secondary_wrapping_label(main_thread: MainThreadMarker) -> Retained<NSTextField> {
    let label = wrapping_label(main_thread);
    label.setTextColor(Some(&NSColor::secondaryLabelColor()));
    label
}

/// A wrapping label in the secondary label color and the small system font, for the text below
/// a label or a section.
pub(super) fn small_secondary_label(main_thread: MainThreadMarker) -> Retained<NSTextField> {
    let label = secondary_wrapping_label(main_thread);
    label.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
    label
}

pub(super) fn truncating_label(font: &NSFont, main_thread: MainThreadMarker) -> Retained<NSTextField> {
    let label = label(font, main_thread);
    label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    label.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    label
}

/// Shows `text` in `label`, hiding the label when `text` is empty.
pub(super) fn set_text(label: &NSTextField, text: &str) {
    label.setStringValue(&NSString::from_str(text));
    label.setHidden(text.is_empty());
}

/// A wrapping, non-editable label in the system font. It takes the width of its row and never
/// makes the window wider.
pub(super) fn wrapping_label(main_thread: MainThreadMarker) -> Retained<NSTextField> {
    let label = WrappingLabel::new(main_thread);
    label.setEditable(false);
    label.setSelectable(true);
    label.setBezeled(false);
    label.setDrawsBackground(false);
    label.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
    label.setFont(Some(&body_font()));
    label.setTextColor(Some(&NSColor::labelColor()));
    // Until its first layout, the label measures its text as one line, wider than the window.
    label.setContentCompressionResistancePriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    Retained::into_super(label)
}

define_class!(
    // SAFETY: NSTextField has no subclassing requirements, and this class does not implement Drop.
    #[unsafe(super(NSTextField, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TypeAlikeWrappingLabel"]
    /// A text field that wraps at its laid-out width. AppKit sizes a wrapping field as one line
    /// unless its preferred maximum layout width is set, so its lines would overflow its row.
    struct WrappingLabel;

    impl WrappingLabel {
        // SAFETY: matches the NSView method signature.
        #[unsafe(method(layout))]
        fn layout(&self) {
            let width = self.bounds().size.width;
            if (self.preferredMaxLayoutWidth() - width).abs() > CGFloat::EPSILON {
                self.setPreferredMaxLayoutWidth(width);
                self.invalidateIntrinsicContentSize();
            }
            // SAFETY: calls the NSTextField layout that this method overrides.
            let () = unsafe { msg_send![super(self), layout] };
        }
    }
);

impl WrappingLabel {
    fn new(main_thread: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(());
        // SAFETY: NSTextField's initWithFrame takes a frame and returns an initialized field.
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

/// Shows `button` in `view`, a push button with a title. The screen reader names it after its
/// `subject` when there is one.
pub(super) fn show_push_button(
    view: &NSButton,
    button: &view::Button,
    subject: Option<&str>,
    binder: &mut Binder<'_>,
) {
    view.setTitle(&NSString::from_str(&menu_label(&button.label, binder.language)));
    let spoken_label = subject.map(|subject| NSString::from_str(&format!("{}, {subject}", button.label)));
    view.setAccessibilityLabel(spoken_label.as_deref());
    view.setEnabled(button.is_enabled);
    binder.bind(view, &button.id);
    view.setHidden(false);
}

/// Shows `button` in `view`, the back button of a section title bar.
pub(super) fn show_back_button(view: &NSButton, button: &view::Button, binder: &mut Binder<'_>) {
    view.setImage(symbol(BACK_SYMBOL, &button.label).as_deref());
    view.setTitle(&NSString::from_str(&menu_label(&button.label, binder.language)));
    view.setEnabled(button.is_enabled);
    binder.bind(view, &button.id);
    view.setHidden(false);
}

/// Returns a hidden push button that sends the press action to the target.
pub(super) fn push_button(target: &ActionTarget, main_thread: MainThreadMarker) -> Retained<NSButton> {
    let button = button(target, target.press_action, main_thread);
    button.setHidden(true);
    button
}

/// Returns a hidden borderless button for a symbol, which sends the press action to the target.
pub(super) fn icon_button(target: &ActionTarget, main_thread: MainThreadMarker) -> Retained<NSButton> {
    let button = push_button(target, main_thread);
    button.setBordered(false);
    button.setContentTintColor(Some(&NSColor::secondaryLabelColor()));
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
        button
            .widthAnchor()
            .constraintGreaterThanOrEqualToConstant(ICON_BUTTON_SIDE),
        button
            .heightAnchor()
            .constraintGreaterThanOrEqualToConstant(ICON_BUTTON_SIDE),
    ]));
    button
}

/// Returns a push button that sends `action` to the target of `target`.
pub(super) fn button(
    target: &ActionTarget,
    action: Sel,
    main_thread: MainThreadMarker,
) -> Retained<NSButton> {
    // SAFETY: the target implements `action`, taking the button, and `SettingsWindow` keeps the
    // target alive as long as the button.
    unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::new(),
            Some(&target.target),
            Some(action),
            main_thread,
        )
    }
}

/// Returns a bold wrapping label that names what follows it.
pub(super) fn heading(main_thread: MainThreadMarker) -> Retained<NSTextField> {
    let heading = wrapping_label(main_thread);
    heading.setFont(Some(&NSFont::boldSystemFontOfSize(NSFont::systemFontSize())));
    heading
}

/// The system font at the size of body text.
pub(super) fn body_font() -> Retained<NSFont> {
    NSFont::systemFontOfSize(NSFont::systemFontSize())
}

/// The font of short facts, such as sizes and timings, with digits of one width.
pub(super) fn detail_font() -> Retained<NSFont> {
    // SAFETY: reads an AppKit constant that is initialized before any code runs.
    let regular_weight = unsafe { NSFontWeightRegular };
    NSFont::monospacedDigitSystemFontOfSize_weight(DETAIL_FONT_SIZE, regular_weight)
}

/// Returns a plain text view with a bezel, in the scroll view that holds it.
pub(super) fn text_area(main_thread: MainThreadMarker) -> (Retained<NSScrollView>, Retained<NSTextView>) {
    let text_scroll_view = NSTextView::scrollableTextView(main_thread);
    text_scroll_view.setBorderType(NSBorderType::BezelBorder);
    text_scroll_view
        .heightAnchor()
        .constraintEqualToConstant(TEXT_AREA_HEIGHT)
        .setActive(true);
    let text_view = text_scroll_view
        .documentView()
        .and_then(|view| view.downcast::<NSTextView>().ok())
        .expect("a scrollable text view holds a text view");
    text_view.setRichText(false);
    text_view.setAllowsUndo(true);
    text_view.setFont(Some(&body_font()));
    text_view.setTextContainerInset(TEXT_AREA_INSETS);
    (text_scroll_view, text_view)
}
