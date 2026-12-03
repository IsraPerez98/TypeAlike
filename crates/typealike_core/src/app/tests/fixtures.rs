//! The fake desktops and the requests that the app tests share.

use crate::app::App;
use crate::desktop::{CopiedText, Desktop, Field, FieldText, OcrAvailability, OcrStart, Surroundings};
use crate::engine::Reaction;
use crate::key::{Key, Press};
use crate::settings::{PromptPreparation, Settings, SuggestionDisplay};
use crate::test_support::suggestion_request;

pub(super) struct FakeDesktop(pub(super) Field);

impl Desktop for FakeDesktop {
    fn field(&self) -> Field {
        self.0
    }

    fn surroundings(&self) -> Surroundings {
        Surroundings::default()
    }

    fn copied_text(&self) -> Option<CopiedText> {
        None
    }
}

/// An empty text field of an app without an id.
pub(super) struct EmptyField;

impl Desktop for EmptyField {
    fn field(&self) -> Field {
        Field::Open
    }

    fn surroundings(&self) -> Surroundings {
        Surroundings {
            field_text: Some(FieldText::default()),
            ..Surroundings::default()
        }
    }

    fn copied_text(&self) -> Option<CopiedText> {
        None
    }
}

/// A text field of the app `app_id`, on the website `domain` if any.
pub(super) struct TextField {
    pub(super) app_id: &'static str,
    pub(super) domain: Option<&'static str>,
    pub(super) field: Field,
    pub(super) ocr: OcrAvailability,
    pub(super) ocr_start: OcrStart,
    pub(super) has_readable_text: bool,
    pub(super) has_unreadable_text: bool,
    pub(super) shows_text_only_on_screen: bool,
}

impl Desktop for TextField {
    fn field(&self) -> Field {
        self.field
    }

    fn surroundings(&self) -> Surroundings {
        Surroundings {
            app_id: Some(self.app_id.to_owned()),
            domain: self.domain.map(str::to_owned),
            field_text: self.has_readable_text.then(FieldText::default),
            has_unreadable_text: self.has_unreadable_text,
            shows_text_only_on_screen: self.shows_text_only_on_screen,
            ..Surroundings::default()
        }
    }

    fn copied_text(&self) -> Option<CopiedText> {
        None
    }

    fn ocr_availability(&self) -> OcrAvailability {
        self.ocr
    }

    fn ocr_start(&self) -> OcrStart {
        self.ocr_start
    }
}

pub(super) const MAIL: TextField = TextField {
    app_id: "com.apple.mail",
    domain: None,
    field: Field::Open,
    ocr: OcrAvailability::Unsupported,
    ocr_start: OcrStart::Immediate,
    has_readable_text: true,
    has_unreadable_text: false,
    shows_text_only_on_screen: false,
};

/// A text field of a browser, on a website.
pub(super) const WEBMAIL: TextField = TextField {
    app_id: "com.apple.Safari",
    domain: Some("mail.example"),
    ..MAIL
};

pub(super) fn request(text_before: &str) -> Reaction {
    Reaction::Request(suggestion_request(&[], text_before))
}

pub(super) fn type_key(app: &mut App, character: char) -> Reaction {
    app.on_key(Key::Char(character), Press::First, &FakeDesktop(Field::Open))
}

pub(super) fn app_preparing_on_first_key() -> App {
    let mut app = App::new();
    app.use_settings(&Settings {
        prompt_preparation: PromptPreparation::OnFirstKey,
        ..Settings::default()
    });
    app
}

pub(super) fn app_showing_complete_suggestions() -> App {
    let mut app = App::new();
    app.use_settings(&Settings {
        suggestion_display: SuggestionDisplay::WhenComplete,
        ..Settings::default()
    });
    app
}

pub(super) fn app_preparing_on_focus() -> App {
    let mut app = App::new();
    app.use_settings(&Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        ..Settings::default()
    });
    app
}
