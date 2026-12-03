//! The content of a setup step, which scrolls: the picture of the step, the chapter name, the title
//! and the body, the practice of Tab, the sections with the rows of the settings window, and the
//! footnote, top to bottom. The welcome step is a hero screen: the app icon, a large title and the
//! practice, in the middle of the window.

use std::iter;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker, Message};
use objc2_app_kit::{
    NSColor, NSFont, NSFontWeightRegular, NSImage, NSImageSymbolConfiguration, NSImageView,
    NSLayoutAttribute, NSLayoutConstraint, NSScrollView, NSStackView, NSStackViewGravity, NSTextAlignment,
    NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_core_foundation::CGFloat;
use objc2_foundation::{NSData, NSEdgeInsets, NSPoint, NSSize, NSString};
use typealike_core::settings_window::view::{ControlId, SettingsInput};
use typealike_core::setup::{ReadyState, SetupStep, SetupView};

use crate::settings::controls::{
    body_font, hide_from_accessibility, secondary_wrapping_label, set_text, small_secondary_label, symbol,
    wrapping_label,
};
use crate::settings::layout::{NO_INSETS, fill_width, scroll_view, stack};
use crate::settings::page::SectionList;
use crate::settings::setup::motion::IntroParts;
use crate::settings::setup::practice::{PracticeActions, PracticeView};
use crate::settings::{ActionTarget, Binder};

const CONTENT_INSETS: NSEdgeInsets = NSEdgeInsets {
    top: 8.0,
    left: 40.0,
    bottom: 16.0,
    right: 40.0,
};
const PART_SPACING: CGFloat = 24.0;
const HERO_SPACING: CGFloat = 16.0;
const HERO_CAPTION_SPACING: CGFloat = 8.0;
const CAPTION_SPACING: CGFloat = 4.0;
const TITLE_SPACING: CGFloat = 8.0;
/// The room between the title and the rows of a step without a body.
const TITLE_ROWS_SPACING: CGFloat = 16.0;
const SECTION_SPACING: CGFloat = 20.0;
const LARGE_SYMBOL_SIZE: CGFloat = 56.0;
/// The picture of a step of a chapter, smaller, so the chapter name fits above the title.
const CHAPTER_SYMBOL_SIZE: CGFloat = 36.0;
const LARGE_TITLE_SIZE: CGFloat = 26.0;
const APP_ICON_SIZE: CGFloat = 96.0;
const WELCOME_HERO_SPACING: CGFloat = 16.0;
const WELCOME_TITLE_SIZE: CGFloat = 34.0;
const WELCOME_TITLE_SPACING: CGFloat = 6.0;
const WELCOME_BODY_SIZE: CGFloat = 15.0;
const WELCOME_PRACTICE_SPACING: CGFloat = 24.0;
const MODEL_SYMBOL: &str = "arrow.down.circle";

/// The app icon of `TypeAlike.icns` at 2x. `assets/build_icons.py` makes the file.
const APP_ICON: &[u8] = include_bytes!("../../../assets/logo.png");

/// The picture above the title of a step.
enum Hero {
    /// The app icon.
    AppIcon,
    /// An SF Symbol, its size and its system color, which names the chapter.
    Symbol(&'static str, CGFloat, Retained<NSColor>),
}

/// The picture of each step. The welcome step shows the app icon, and the steps of one chapter
/// share a color. The last step shows the picture of the model until the model is `ready`.
fn hero(step: SetupStep, ready: Option<ReadyState>) -> Hero {
    let chapter_symbol = |name, color| Hero::Symbol(name, CHAPTER_SYMBOL_SIZE, color);
    match step {
        SetupStep::Welcome => Hero::AppIcon,
        SetupStep::Sources => chapter_symbol("text.viewfinder", NSColor::systemPurpleColor()),
        SetupStep::Permission => chapter_symbol("hand.raised", NSColor::systemPurpleColor()),
        SetupStep::Model => chapter_symbol(MODEL_SYMBOL, NSColor::systemIndigoColor()),
        SetupStep::Languages => chapter_symbol("character.bubble", NSColor::systemGreenColor()),
        SetupStep::About => chapter_symbol("person.text.rectangle", NSColor::systemGreenColor()),
        SetupStep::Suggestions => chapter_symbol("text.cursor", NSColor::systemPinkColor()),
        SetupStep::Ready => match ready {
            Some(ReadyState::Downloading | ReadyState::ModelMissing) => {
                Hero::Symbol(MODEL_SYMBOL, LARGE_SYMBOL_SIZE, NSColor::systemIndigoColor())
            }
            Some(ReadyState::Ready) | None => {
                Hero::Symbol("checkmark.circle", LARGE_SYMBOL_SIZE, NSColor::systemTealColor())
            }
        },
    }
}

/// The views of the content, kept to update them on each render.
#[derive(Debug)]
pub(super) struct StepView {
    pub(super) root: Retained<NSScrollView>,
    content: Retained<NSStackView>,
    hero: Retained<NSImageView>,
    caption: Retained<NSTextField>,
    title: Retained<NSTextField>,
    body: Retained<NSTextField>,
    pub(super) practice: PracticeView,
    sections_stack: Retained<NSStackView>,
    sections: SectionList,
    footnote: Retained<NSTextField>,
    /// Put the parts of the welcome step in the middle of the visible area: the content is as tall
    /// as the visible area, and the room above the picture equals the room below the practice,
    /// inside the insets. Only the welcome step turns them on.
    centering: [Retained<NSLayoutConstraint>; 2],
}

impl StepView {
    pub(super) fn new(
        target: &ActionTarget,
        actions: PracticeActions,
        main_thread: MainThreadMarker,
    ) -> Self {
        let content = stack(
            NSUserInterfaceLayoutOrientation::Vertical,
            PART_SPACING,
            CONTENT_INSETS,
            main_thread,
        );
        content.setAlignment(NSLayoutAttribute::CenterX);
        content.setWantsLayer(true);
        let hero = hero_view(main_thread);
        let caption = centered_label(small_secondary_label(main_thread));
        let title = centered_label(wrapping_label(main_thread));
        let body = centered_label(secondary_wrapping_label(main_thread));
        let practice = PracticeView::new(target, actions, main_thread);
        let sections_stack = stack(
            NSUserInterfaceLayoutOrientation::Vertical,
            SECTION_SPACING,
            NO_INSETS,
            main_thread,
        );
        let footnote = centered_label(small_secondary_label(main_thread));
        content.addView_inGravity(&hero, NSStackViewGravity::Center);
        hero.setWantsLayer(true);
        let parts: [&NSView; 6] = [
            &caption,
            &title,
            &body,
            &practice.root,
            &sections_stack,
            &footnote,
        ];
        for part in parts {
            content.addView_inGravity(part, NSStackViewGravity::Center);
            fill_width(part, &content);
            part.setWantsLayer(true);
        }
        content.setCustomSpacing_afterView(CAPTION_SPACING, &caption);
        content.setCustomSpacing_afterView(TITLE_SPACING, &title);
        let root = scroll_view(&content, main_thread);
        let room_above = content.topAnchor().anchorWithOffsetToAnchor(&hero.topAnchor());
        let room_below = practice
            .root
            .bottomAnchor()
            .anchorWithOffsetToAnchor(&content.bottomAnchor());
        let centering = [
            content
                .heightAnchor()
                .constraintGreaterThanOrEqualToAnchor(&root.contentView().heightAnchor()),
            room_above
                .constraintEqualToAnchor_constant(&room_below, CONTENT_INSETS.top - CONTENT_INSETS.bottom),
        ];
        Self {
            root,
            content,
            hero,
            caption,
            title,
            body,
            practice,
            sections: SectionList::new(sections_stack.clone()),
            sections_stack,
            footnote,
            centering,
        }
    }

    /// The view whose changes the transition between two steps animates.
    pub(super) fn animated_view(&self) -> &NSView {
        &self.content
    }

    /// The parts of the step that show, in reading order. The first one is the picture.
    pub(super) fn parts(&self) -> Vec<&NSView> {
        self.all_parts()
            .into_iter()
            .filter(|part| !part.isHidden())
            .collect()
    }

    /// Each view that an entrance animation can move: the content and each part.
    pub(super) fn animated_views(&self) -> Vec<Retained<NSView>> {
        let content: &NSView = &self.content;
        iter::once(content)
            .chain(self.all_parts())
            .map(Message::retain)
            .collect()
    }

    fn all_parts(&self) -> [&NSView; 7] {
        [
            &self.hero,
            &self.caption,
            &self.title,
            &self.body,
            &self.practice.root,
            &self.sections_stack,
            &self.footnote,
        ]
    }

    /// Shows `view`. The sections keep their views while their rows keep their kinds and
    /// controls, so that the focus and the typed text stay.
    pub(super) fn render(&mut self, view: &SetupView, binder: &mut Binder<'_>) {
        let is_welcome = view.step == SetupStep::Welcome;
        for constraint in &self.centering {
            constraint.setActive(is_welcome);
        }
        show_hero(&self.hero, hero(view.step, view.ready), &view.title);
        set_text(&self.caption, view.chapter.as_deref().unwrap_or_default());
        self.caption.setHidden(view.chapter.is_none());
        let hero_spacing = match (&view.chapter, is_welcome) {
            (Some(_), _) => HERO_CAPTION_SPACING,
            (None, true) => WELCOME_HERO_SPACING,
            (None, false) => HERO_SPACING,
        };
        self.content.setCustomSpacing_afterView(hero_spacing, &self.hero);
        let (title_size, body_font, body_spacing) = if is_welcome {
            (
                WELCOME_TITLE_SIZE,
                NSFont::systemFontOfSize(WELCOME_BODY_SIZE),
                WELCOME_PRACTICE_SPACING,
            )
        } else {
            (LARGE_TITLE_SIZE, body_font(), PART_SPACING)
        };
        self.title
            .setFont(Some(&NSFont::boldSystemFontOfSize(title_size)));
        set_text(&self.title, &view.title);
        self.body.setFont(Some(&body_font));
        set_text(&self.body, view.body.as_deref().unwrap_or_default());
        self.body.setHidden(view.body.is_none());
        self.content.setCustomSpacing_afterView(body_spacing, &self.body);
        let title_spacing = match (view.body.is_some(), is_welcome) {
            (true, true) => WELCOME_TITLE_SPACING,
            (true, false) => TITLE_SPACING,
            (false, _) => TITLE_ROWS_SPACING,
        };
        self.content
            .setCustomSpacing_afterView(title_spacing, &self.title);
        self.sections_stack.setHidden(view.sections.is_empty());
        self.sections.render(&view.sections, binder);
        set_text(&self.footnote, view.footnote.as_deref().unwrap_or_default());
        self.footnote.setHidden(view.footnote.is_none());
    }

    /// The parts of the welcome step that the intro brings in, with the `footer` of the window.
    pub(super) fn intro_parts<'parts>(&'parts self, footer: &'parts NSView) -> IntroParts<'parts> {
        IntroParts {
            icon: &self.hero,
            title: &self.title,
            body: &self.body,
            card: &self.practice.root,
            footer,
        }
    }

    /// The picture of the step.
    pub(super) fn hero(&self) -> &NSView {
        &self.hero
    }

    /// Scrolls the content to its top.
    pub(super) fn scroll_to_top(&self) {
        if let Some(document) = self.root.documentView() {
            document.scrollPoint(NSPoint::ZERO);
        }
    }

    /// The input of a change of the text in `view`, when it is a text area or a line of text of
    /// the step.
    pub(super) fn edited(&self, view: &AnyObject) -> Option<SettingsInput> {
        self.sections.edited(view)
    }

    /// The text in the text field `id`, when it is in the step.
    pub(super) fn field_text(&self, id: &ControlId) -> Option<String> {
        self.sections.field_text(id)
    }
}

/// An image view for the large picture of a step. Assistive technology skips it, because the title
/// names the step.
fn hero_view(main_thread: MainThreadMarker) -> Retained<NSImageView> {
    let view = NSImageView::new(main_thread);
    hide_from_accessibility(&view);
    view
}

fn show_hero(view: &NSImageView, hero: Hero, description: &str) {
    match hero {
        Hero::AppIcon => {
            view.setSymbolConfiguration(None);
            view.setImage(app_icon(description).as_deref());
        }
        Hero::Symbol(name, size, color) => {
            view.setImage(symbol(name, description).as_deref());
            let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(
                size,
                // SAFETY: the weight is a constant of AppKit.
                unsafe { NSFontWeightRegular },
            );
            let colors = NSImageSymbolConfiguration::configurationWithHierarchicalColor(&color);
            view.setSymbolConfiguration(Some(&size.configurationByApplyingConfiguration(&colors)));
        }
    }
}

/// The app icon at the size of the hero of the welcome step, which assistive technology reads as
/// `description`.
fn app_icon(description: &str) -> Option<Retained<NSImage>> {
    let image = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(APP_ICON));
    let Some(image) = image else {
        tracing::warn!("the app icon of the setup window is unreadable");
        return None;
    };
    image.setSize(NSSize::new(APP_ICON_SIZE, APP_ICON_SIZE));
    image.setAccessibilityDescription(Some(&NSString::from_str(description)));
    Some(image)
}

/// `label` with its text in the center, and not selectable, so that the keyboard focus moves only
/// through the controls.
fn centered_label(label: Retained<NSTextField>) -> Retained<NSTextField> {
    label.setAlignment(NSTextAlignment::Center);
    label.setSelectable(false);
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_shows_the_app_icon() {
        let hero = hero(SetupStep::Welcome, None);

        assert!(matches!(hero, Hero::AppIcon));
    }

    #[test]
    fn ready_step_shows_the_model_until_the_model_is_ready() {
        let symbols = [
            ReadyState::Downloading,
            ReadyState::ModelMissing,
            ReadyState::Ready,
        ]
        .map(|ready| match hero(SetupStep::Ready, Some(ready)) {
            Hero::Symbol(name, ..) => Some(name),
            Hero::AppIcon => None,
        });

        assert_eq!(
            symbols,
            [Some(MODEL_SYMBOL), Some(MODEL_SYMBOL), Some("checkmark.circle")]
        );
    }

    #[test]
    fn app_icon_shows_at_the_hero_size() {
        let icon = app_icon("TypeAlike").expect("the app icon is a PNG file");

        let size = icon.size();

        assert_eq!(size, NSSize::new(96.0, 96.0));
    }

    #[test]
    fn app_icon_is_a_bitmap_for_two_times_its_size() {
        let size = bitmap_size(APP_ICON);

        assert_eq!(size, Some((256, 256)));
    }

    /// The width and the height of the PNG file `bytes`, from its header.
    fn bitmap_size(bytes: &[u8]) -> Option<(u32, u32)> {
        let header = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
        let dimension =
            |range: std::ops::Range<usize>| Some(u32::from_be_bytes(header.get(range)?.try_into().ok()?));
        Some((dimension(8..12)?, dimension(12..16)?))
    }
}
