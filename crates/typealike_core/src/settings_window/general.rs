//! The General pane of the settings window, the Suggestions and About you pages that show its
//! settings, and the sections of its settings that other pages show.

use std::{fmt, iter};

use crate::app::StopReason;
use crate::hub::ModelFile;
use crate::inference::{Backend, InferenceRequest, SentenceEnd};
use crate::localization::{Translations, UiLanguage};
use crate::settings::{
    Autostart, ClipboardAccess, NotesExample, PromptPreparation, Settings, Setup, SuggestionDisplay,
    SuggestionLength, TypoFix, TypoRule, WriterName, WriterNotes,
};
use crate::settings_window::controls::{MenuText, picker, replace_if_changed};
use crate::settings_window::suggestion_model::SuggestionModelState;
use crate::settings_window::view::{
    Button, ChoiceText, ControlId, Message, Note, NoteTone, Page, PageIcon, Picker, Row, RowIcon, Section,
    SettingsInput, Switch, TextArea, TextLine,
};

/// Something the user did with a setting of the General pane, on any page that shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneralAction {
    /// Picked this backend to run models.
    SelectBackend(Backend),
    /// Turned on the switch that starts TypeAlike at login.
    EnableAutostart,
    /// Turned off the switch that starts TypeAlike at login.
    DisableAutostart,
    /// Changed the name of the user to this text.
    EditWriterName(WriterName),
    /// Changed the notes about the user to this text.
    EditWriterNotes(WriterNotes),
    /// Picked this example of the notes about the user.
    PickNotesExample(NotesExample),
    /// Turned on or off the switch that lets suggestions use the text on the clipboard.
    SwitchClipboard(ClipboardAccess),
    /// Turned on or off the switch that gives the text around the caret to the model before the
    /// user types.
    SwitchPreparation(PromptPreparation),
    /// Turned on or off the switch that shows each word of a suggestion as soon as the model
    /// writes it.
    SwitchDisplay(SuggestionDisplay),
    /// Turned on or off the switch "Fix typos": with [`TypoFix::Offer`], no suggestion finishes a
    /// word that looks like a typo, and the suggestion offers the correct word. With
    /// [`TypoFix::Off`], suggestions do neither.
    SwitchTypos(TypoFix),
    /// Picked this suggestion length.
    SelectSuggestionLength(SuggestionLength),
    /// Turned on or off the switch that stops each suggestion at the end of a sentence.
    SwitchSentenceEnd(SentenceEnd),
    /// Picked this downloaded model to suggest text.
    SelectSuggestionModel(ModelFile),
    /// Picked this language of the UI, or `None` for the language that the OS gives.
    SelectUiLanguage(Option<UiLanguage>),
    /// Finished the setup.
    FinishSetup,
}

/// What a press of the button that resets all settings does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetPress {
    /// The first press: the button asks for a second press.
    Armed,
    /// The second press: the settings go back to the settings of the first start.
    Confirmed,
}

/// What the platform must do after a General action.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GeneralOutcome {
    /// The settings to keep for the next run, when they changed.
    pub settings: Option<Settings>,
    /// The request that applies the change to the model runner, if any.
    pub request: Option<InferenceRequest>,
}

const AUTOSTART: &str = "autostart";
pub(crate) const CLIPBOARD: &str = "clipboard";
pub(crate) const PREPARATION: &str = "prompt-preparation";
const DISPLAY: &str = "suggestion-display";
pub(crate) const TYPO_FIX: &str = "typo-fix";
const LENGTH: &str = "suggestion-length";
const SENTENCE_END: &str = "sentence-end";
pub(crate) const SUGGESTION_MODEL: &str = "suggestion-model";
pub(crate) const BACKEND: &str = "backend";
pub(crate) const WRITER_NAME: &str = "writer-name";
const WRITER_NOTES: &str = "writer-notes";
const NOTES_EXAMPLE: &str = "writer-notes-example";
pub(crate) const UI_LANGUAGE: &str = "ui-language";
const RESET: &str = "reset-settings";
const LENGTH_CHOICES: [(SuggestionLength, &str); 5] = [
    (SuggestionLength::VeryShort, "general-length-very-short"),
    (SuggestionLength::Short, "general-length-short"),
    (SuggestionLength::Medium, "general-length-medium"),
    (SuggestionLength::Long, "general-length-long"),
    (SuggestionLength::VeryLong, "general-length-very-long"),
];
const BACKEND_CHOICES: [(Backend, &str); 3] = [
    (Backend::Cpu, "models-hardware-processor"),
    (Backend::Vulkan, "models-hardware-graphics-card"),
    (Backend::Cuda, "models-hardware-nvidia"),
];

/// State of the General pane: the settings that no other pane keeps. The General, Suggestions and
/// About you pages show most of them, and the sections of the pane show the others on the Copied
/// and screen text, Energy saving and Models pages.
///
/// ```
/// use typealike_core::settings_window::general::{GeneralAction, GeneralPane};
/// use typealike_core::inference::Backend;
/// use typealike_core::settings_window::suggestion_model::SuggestionModelState;
/// use typealike_core::settings::Settings;
///
/// let mut pane = GeneralPane::new(Settings::default());
/// let mut model = SuggestionModelState::with_backend(Backend::Cpu);
///
/// let outcome = pane.on_action(GeneralAction::SelectBackend(Backend::Vulkan), &mut model);
///
/// assert_eq!(outcome.settings.map(|settings| settings.backend), Some(Backend::Vulkan));
/// ```
pub struct GeneralPane {
    settings: Settings,
    has_backend_menu: bool,
    autostart: Option<Box<dyn Autostart>>,
    system_language: UiLanguage,
    is_reset_pending: bool,
}

impl fmt::Debug for GeneralPane {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("GeneralPane")
            .field("settings", &self.settings)
            .field("has_backend_menu", &self.has_backend_menu)
            .finish_non_exhaustive()
    }
}

impl GeneralPane {
    /// Creates a pane that shows `settings` and the backend menu, with no autostart switch. A saved
    /// backend that the menu does not offer becomes the default backend.
    #[must_use]
    pub fn new(mut settings: Settings) -> Self {
        if !BACKEND_CHOICES
            .iter()
            .any(|&(backend, _)| backend == settings.backend)
        {
            settings.backend = Backend::default();
        }
        Self {
            settings,
            has_backend_menu: true,
            autostart: None,
            system_language: UiLanguage::English,
            is_reset_pending: false,
        }
    }

    /// Shows the UI in `system_language`, the language that the OS gives, while the user picked no
    /// language.
    #[must_use]
    pub fn with_system_language(self, system_language: UiLanguage) -> Self {
        Self {
            system_language,
            ..self
        }
    }

    /// Removes the backend menu and runs each model on `backend`, for a platform with one backend.
    #[must_use]
    pub fn with_platform_backend(self, backend: Backend) -> Self {
        Self {
            settings: Settings {
                backend,
                ..self.settings
            },
            has_backend_menu: false,
            ..self
        }
    }

    /// Adds the autostart switch, which turns `autostart` on and off.
    #[must_use]
    pub fn with_autostart(self, autostart: Box<dyn Autostart>) -> Self {
        Self {
            autostart: Some(autostart),
            ..self
        }
    }

    /// Returns the settings that the pane shows.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The language of the UI: the language that the user picked, else the language of the OS.
    #[must_use]
    pub fn language(&self) -> UiLanguage {
        self.settings.ui_language.unwrap_or(self.system_language)
    }

    /// Whether the pane has the switch that starts TypeAlike at login.
    #[must_use]
    pub fn has_autostart(&self) -> bool {
        self.autostart.is_some()
    }

    /// Handles a press of the button that resets all settings: the first press asks for a second
    /// press, and the second press confirms the reset.
    pub fn press_reset(&mut self) -> ResetPress {
        if self.cancel_reset() {
            ResetPress::Confirmed
        } else {
            self.is_reset_pending = true;
            ResetPress::Armed
        }
    }

    /// Makes the reset button wait for its first press again. Returns whether it waited for its
    /// second press.
    pub fn cancel_reset(&mut self) -> bool {
        std::mem::take(&mut self.is_reset_pending)
    }

    /// Gives the pane the settings of the `first_start`. The suggestion model stays, because a
    /// reset keeps the downloaded models. A platform with one backend keeps it. Else the backend of
    /// the first start runs the models, and `model` loads again on that backend.
    pub fn reset(&mut self, first_start: Settings, model: &mut SuggestionModelState) -> GeneralOutcome {
        let backend = first_start.backend;
        self.settings = Settings {
            suggestion_model: self.settings.suggestion_model.take(),
            backend: self.settings.backend,
            ..first_start
        };
        let outcome = if self.has_backend_menu {
            self.select_backend(backend, model)
        } else {
            GeneralOutcome::default()
        };
        GeneralOutcome {
            settings: Some(self.settings.clone()),
            ..outcome
        }
    }

    /// Selects the saved suggestion model in `model`, so that it loads when TypeAlike starts.
    /// Returns the request to send, if any.
    pub fn load_suggestion_model(&self, model: &mut SuggestionModelState) -> Option<InferenceRequest> {
        let file = self.settings.suggestion_model.clone()?;
        model.select_model(file)
    }

    /// Keeps `model` unloaded while `reason` applies. When `model` has no selected model, it
    /// selects the saved suggestion model without a load, so that the panes show it. Returns the
    /// request to send, if any.
    pub fn unload_suggestion_model(
        &self,
        model: &mut SuggestionModelState,
        reason: StopReason,
    ) -> Option<InferenceRequest> {
        if let Some(file) = self.settings.suggestion_model.clone() {
            model.select_unloaded_model(file, reason);
        }
        model.unload_model(reason)
    }

    /// Makes the model that `model` loaded the suggestion model for the next runs. Returns the
    /// settings to keep, when they changed.
    pub fn keep_suggestion_model(&mut self, model: &SuggestionModelState) -> Option<Settings> {
        let loaded = model.loaded_model()?;
        if self.settings.suggestion_model.as_ref() == Some(loaded) {
            return None;
        }
        self.settings.suggestion_model = Some(loaded.clone());
        Some(self.settings.clone())
    }

    /// Handles a user action. `model` loads the model that the user picks, and loads again when
    /// the backend changes.
    pub fn on_action(&mut self, action: GeneralAction, model: &mut SuggestionModelState) -> GeneralOutcome {
        match action {
            GeneralAction::SelectBackend(backend) => self.select_backend(backend, model),
            GeneralAction::EnableAutostart => self.change_autostart(|autostart| autostart.enable()),
            GeneralAction::DisableAutostart => self.change_autostart(|autostart| autostart.disable()),
            GeneralAction::EditWriterName(name) => {
                self.change_setting(name, |settings| &mut settings.writer_name)
            }
            GeneralAction::EditWriterNotes(notes) => {
                self.change_setting(notes, |settings| &mut settings.writer_notes)
            }
            GeneralAction::PickNotesExample(example) => {
                let notes = example.notes(&Translations::new(self.language()));
                self.change_setting(notes, |settings| &mut settings.writer_notes)
            }
            GeneralAction::SwitchClipboard(access) => {
                self.change_setting(access, |settings| &mut settings.clipboard_access)
            }
            GeneralAction::SwitchPreparation(preparation) => {
                self.change_setting(preparation, |settings| &mut settings.prompt_preparation)
            }
            GeneralAction::SwitchDisplay(display) => {
                self.change_setting(display, |settings| &mut settings.suggestion_display)
            }
            GeneralAction::SwitchTypos(fix) => self.switch_typos(fix),
            GeneralAction::SelectSuggestionLength(length) => {
                self.change_setting(length, |settings| &mut settings.suggestion_length)
            }
            GeneralAction::SwitchSentenceEnd(end) => {
                self.change_setting(end, |settings| &mut settings.sentence_end)
            }
            GeneralAction::SelectSuggestionModel(file) => GeneralOutcome {
                settings: None,
                request: model.select_model(file),
            },
            GeneralAction::SelectUiLanguage(ui_language) => self.select_language(ui_language),
            GeneralAction::FinishSetup => {
                self.change_setting(Setup::Finished, |settings| &mut settings.setup)
            }
        }
    }

    /// Returns the action of `input`, when `input` is for a control of the pane. `model` and the
    /// downloaded `installed` model files give the entries of the suggestion model menu.
    #[must_use]
    pub fn action_for(
        &self,
        input: &SettingsInput,
        model: &SuggestionModelState,
        installed: &[ModelFile],
    ) -> Option<GeneralAction> {
        match input {
            SettingsInput::Toggled { id, is_on } => action_for_switch(id.as_str(), *is_on),
            SettingsInput::Picked { id, index } => {
                self.action_for_pick(id.as_str(), *index, model, installed)
            }
            SettingsInput::Edited { id, text } => match id.as_str() {
                WRITER_NAME => Some(GeneralAction::EditWriterName(WriterName(text.clone()))),
                WRITER_NOTES => Some(GeneralAction::EditWriterNotes(WriterNotes(text.clone()))),
                _ => None,
            },
            SettingsInput::Pressed(_)
            | SettingsInput::Submitted { .. }
            | SettingsInput::KeyPressed { .. } => None,
        }
    }

    /// Returns the page that the pane shows now, with the texts of `translations`: the autostart
    /// switch, the language menu and the reset. While no model is downloaded, the `recommended`
    /// rows show first, below the reason for them: the row of the recommended model, after its
    /// warning when it has one.
    #[must_use]
    pub fn page(&self, recommended: Vec<Row>, translations: &Translations) -> Page {
        let first_run = (!recommended.is_empty()).then(|| {
            let reason = Row::Note(Note {
                text: translations.text("model-needed"),
                tone: NoteTone::Plain,
            });
            Section::new(iter::once(reason).chain(recommended).collect())
        });
        let autostart = self.autostart.as_ref().map(|autostart| {
            Section::new(vec![Row::Switch(Switch {
                id: ControlId::new(AUTOSTART),
                icon: RowIcon::Power,
                label: translations.text("general-autostart"),
                description: String::new(),
                is_on: autostart.is_enabled(),
                note: None,
            })])
        });
        let sections = [
            first_run,
            autostart,
            Some(self.language_section(translations)),
            Some(self.reset_section(translations)),
        ];
        Page {
            title: translations.text("general-title"),
            icon: PageIcon::Gear,
            sections: sections.into_iter().flatten().collect(),
        }
    }

    /// Returns the Suggestions page, with the texts of `translations`: the suggestion length,
    /// "Stop at the end of a sentence", "Show words early" and "Fix typos".
    #[must_use]
    pub fn suggestions_page(&self, translations: &Translations) -> Page {
        Page {
            title: translations.text("suggestions-title"),
            icon: PageIcon::TextCursor,
            sections: vec![self.suggestions_section(translations)],
        }
    }

    /// Returns the section of the Suggestions page, for the page and the setup: the suggestion
    /// length, "Stop at the end of a sentence", "Show words early" and "Fix typos".
    #[must_use]
    pub(crate) fn suggestions_section(&self, translations: &Translations) -> Section {
        Section::new(vec![
            Row::Picker(self.suggestion_length_picker(translations)),
            Row::Switch(self.sentence_end_switch(translations)),
            switch_row(
                DISPLAY,
                RowIcon::Stopwatch,
                ("general-display", "general-display-description"),
                self.settings.suggestion_display == SuggestionDisplay::WordByWord,
                translations,
            ),
            self.typo_switch(translations),
        ])
    }

    /// Returns the About you page, with the texts of `translations`: the name, the menu of the
    /// examples of the notes without a description, and the notes.
    #[must_use]
    pub fn about_you_page(&self, translations: &Translations) -> Page {
        Page {
            title: translations.text("about-you-title"),
            icon: PageIcon::PersonText,
            sections: vec![self.writer_rows(String::new(), translations)],
        }
    }

    /// Returns the section of the language menu, for the General page.
    #[must_use]
    pub fn language_section(&self, translations: &Translations) -> Section {
        Section::new(vec![Row::Picker(self.language_picker(translations))])
    }

    /// Returns the language menu, for the General page and the setup. Its first entry follows the
    /// language of the OS, and each other entry shows the name of its language in that language.
    #[must_use]
    pub fn language_picker(&self, translations: &Translations) -> Picker {
        let choices = language_choices()
            .map(|choice| {
                choice.map_or_else(
                    || translations.text("general-language-system"),
                    |language| language.native_name().to_owned(),
                )
            })
            .collect();
        Picker {
            id: ControlId::new(UI_LANGUAGE),
            icon: RowIcon::Globe,
            label: translations.text("general-language"),
            description: translations.text("general-language-description"),
            choices,
            choice_text: ChoiceText::Label,
            selected: language_choices()
                .position(|choice| choice == self.settings.ui_language)
                .unwrap_or_default(),
            is_enabled: true,
            note: None,
        }
    }

    /// Returns the section of the switch for the copied text, for the Copied and screen text page.
    #[must_use]
    pub fn copied_text_section(&self, translations: &Translations) -> Section {
        Section::new(vec![switch_row(
            CLIPBOARD,
            RowIcon::Clipboard,
            ("screen-text-clipboard", "screen-text-clipboard-description"),
            self.settings.clipboard_access == ClipboardAccess::Allowed,
            translations,
        )])
    }

    /// Returns the section of the name and the notes of the writer, with the menu of the examples
    /// of the notes and its description, for the setup.
    #[must_use]
    pub fn writer_section(&self, translations: &Translations) -> Section {
        let example_description = translations.text("personalization-notes-example-description");
        self.writer_rows(example_description, translations)
    }

    /// The section of the name, the menu of the examples of the notes with `example_description`,
    /// and the notes.
    fn writer_rows(&self, example_description: String, translations: &Translations) -> Section {
        Section::new(vec![
            Row::TextLine(TextLine {
                id: ControlId::new(WRITER_NAME),
                icon: RowIcon::Person,
                label: translations.text("personalization-name"),
                description: translations.text("personalization-name-description"),
                text: self.settings.writer_name.0.clone(),
            }),
            Row::Picker(self.notes_example_picker(example_description, translations)),
            Row::TextArea(TextArea {
                id: ControlId::new(WRITER_NOTES),
                icon: RowIcon::Note,
                label: translations.text("personalization-notes"),
                description: translations.text("personalization-notes-description"),
                text: self.settings.writer_notes.0.clone(),
                button: None,
            }),
        ])
    }

    /// Returns the section of the switch that prepares suggestions early, for the Energy saving
    /// page.
    #[must_use]
    pub fn preparation_section(&self, translations: &Translations) -> Section {
        Section::new(vec![switch_row(
            PREPARATION,
            RowIcon::LightningBolt,
            (
                "energy-saving-preparation",
                "energy-saving-preparation-description",
            ),
            self.settings.prompt_preparation == PromptPreparation::OnFocus,
            translations,
        )])
    }

    /// Returns the section of the suggestion model menu and the backend menu, for the Models page.
    /// `model` gives the load state of the selected model, and the downloaded `installed` model
    /// files give the entries of the model menu.
    #[must_use]
    pub fn model_section(
        &self,
        model: &SuggestionModelState,
        installed: &[ModelFile],
        translations: &Translations,
    ) -> Section {
        let backend = self
            .has_backend_menu
            .then(|| Row::Picker(self.backend_picker(model, translations)));
        Section {
            footer: Some(translations.text("models-footer")),
            ..Section::new(
                iter::once(Self::suggestion_model_row(model, installed, translations))
                    .chain(backend)
                    .collect(),
            )
        }
    }

    /// Returns the section of the suggestion model menu alone, for the setup. `model` gives the
    /// load state of the selected model, and the downloaded `installed` model files give the
    /// entries of the menu.
    #[must_use]
    pub fn suggestion_model_section(
        &self,
        model: &SuggestionModelState,
        installed: &[ModelFile],
        translations: &Translations,
    ) -> Section {
        Section::new(vec![Self::suggestion_model_row(model, installed, translations)])
    }

    fn suggestion_model_row(
        model: &SuggestionModelState,
        installed: &[ModelFile],
        translations: &Translations,
    ) -> Row {
        Row::Picker(model.model_picker(
            installed,
            ControlId::new(SUGGESTION_MODEL),
            translations.text("models-model-description"),
            translations,
        ))
    }

    /// The menu of the examples of the notes, with `description`. Its first entry stands for notes
    /// that the user wrote, and picks nothing.
    fn notes_example_picker(&self, description: String, translations: &Translations) -> Picker {
        let examples = NotesExample::ALL
            .iter()
            .map(|example| translations.text(example.name_message()));
        let selected = NotesExample::of(&self.settings.writer_notes, translations)
            .and_then(|example| NotesExample::ALL.iter().position(|&each| each == example))
            .map_or(0, |index| index + 1);
        Picker {
            id: ControlId::new(NOTES_EXAMPLE),
            icon: RowIcon::Pencil,
            label: translations.text("personalization-notes-example"),
            description,
            choices: iter::once(translations.text("notes-example-own"))
                .chain(examples)
                .collect(),
            choice_text: ChoiceText::Label,
            selected,
            is_enabled: true,
            note: None,
        }
    }

    fn reset_section(&self, translations: &Translations) -> Section {
        let label = if self.is_reset_pending {
            "general-reset-confirm"
        } else {
            "general-reset"
        };
        Section::new(vec![Row::Message(Message {
            text: translations.text("general-reset-description"),
            button: Some(Button {
                id: ControlId::new(RESET),
                label: translations.text(label),
                is_enabled: true,
            }),
        })])
    }

    /// Returns the section of the backend menu, for the setup, when the pane has the menu.
    /// `model` gives whether the menu is enabled.
    #[must_use]
    pub fn backend_section(
        &self,
        model: &SuggestionModelState,
        translations: &Translations,
    ) -> Option<Section> {
        self.has_backend_menu
            .then(|| Section::new(vec![Row::Picker(self.backend_picker(model, translations))]))
    }

    /// The switch "Fix typos". It shows on only while the rule for typos and the typo fix are both
    /// on.
    fn typo_switch(&self, translations: &Translations) -> Row {
        let fixes_typos =
            self.settings.typo_rule == TypoRule::HideSuggestions && self.settings.typo_fix == TypoFix::Offer;
        switch_row(
            TYPO_FIX,
            RowIcon::SpellCheck,
            ("general-typo-fix", "general-typo-fix-description"),
            fixes_typos,
            translations,
        )
    }

    /// Keeps `fix` and the rule for typos that goes with it: the rule hides suggestions on typos
    /// while the fix is on, and suggests on typos while it is off.
    fn switch_typos(&mut self, fix: TypoFix) -> GeneralOutcome {
        let rule = match fix {
            TypoFix::Offer => TypoRule::HideSuggestions,
            TypoFix::Off => TypoRule::Suggest,
        };
        let is_rule_change = replace_if_changed(&mut self.settings.typo_rule, rule);
        let is_fix_change = replace_if_changed(&mut self.settings.typo_fix, fix);
        if !(is_rule_change || is_fix_change) {
            return GeneralOutcome::default();
        }
        GeneralOutcome {
            settings: Some(self.settings.clone()),
            request: None,
        }
    }

    fn select_backend(&mut self, backend: Backend, model: &mut SuggestionModelState) -> GeneralOutcome {
        if backend == self.settings.backend || model.is_loading() {
            return GeneralOutcome::default();
        }
        self.settings.backend = backend;
        GeneralOutcome {
            settings: Some(self.settings.clone()),
            request: model.change_backend(backend),
        }
    }

    /// Keeps `value` in the setting that `field` picks, and returns the settings when they changed.
    fn change_setting<T: PartialEq>(
        &mut self,
        value: T,
        field: fn(&mut Settings) -> &mut T,
    ) -> GeneralOutcome {
        if !replace_if_changed(field(&mut self.settings), value) {
            return GeneralOutcome::default();
        }
        GeneralOutcome {
            settings: Some(self.settings.clone()),
            request: None,
        }
    }

    /// Keeps `ui_language`. Notes that are an example get the text of that example in the new
    /// language.
    fn select_language(&mut self, ui_language: Option<UiLanguage>) -> GeneralOutcome {
        let example = NotesExample::of(&self.settings.writer_notes, &Translations::new(self.language()));
        if !replace_if_changed(&mut self.settings.ui_language, ui_language) {
            return GeneralOutcome::default();
        }
        if let Some(example) = example {
            self.settings.writer_notes = example.notes(&Translations::new(self.language()));
        }
        GeneralOutcome {
            settings: Some(self.settings.clone()),
            request: None,
        }
    }

    fn change_autostart(&mut self, change: fn(&mut dyn Autostart)) -> GeneralOutcome {
        if let Some(autostart) = &mut self.autostart {
            change(autostart.as_mut());
        }
        GeneralOutcome::default()
    }

    fn action_for_pick(
        &self,
        id: &str,
        index: usize,
        model: &SuggestionModelState,
        installed: &[ModelFile],
    ) -> Option<GeneralAction> {
        match id {
            LENGTH => self
                .length_choices()
                .get(index)
                .map(|&(length, _)| GeneralAction::SelectSuggestionLength(length)),
            BACKEND if self.has_backend_menu => BACKEND_CHOICES
                .get(index)
                .map(|&(backend, _)| GeneralAction::SelectBackend(backend)),
            SUGGESTION_MODEL => model
                .model_at(installed, index)
                .map(GeneralAction::SelectSuggestionModel),
            NOTES_EXAMPLE => index
                .checked_sub(1)
                .and_then(|example| NotesExample::ALL.get(example))
                .map(|&example| GeneralAction::PickNotesExample(example)),
            UI_LANGUAGE => language_choices().nth(index).map(GeneralAction::SelectUiLanguage),
            _ => None,
        }
    }

    /// The lengths that the menu offers: up to the longest length that the backend allows.
    fn length_choices(&self) -> &'static [(SuggestionLength, &'static str)] {
        let longest = self.settings.longest_suggestion_length();
        let offered = LENGTH_CHOICES.partition_point(|&(length, _)| length <= longest);
        &LENGTH_CHOICES[..offered]
    }

    fn suggestion_length_picker(&self, translations: &Translations) -> Picker {
        let choices = self.length_choices();
        let text = MenuText {
            id: LENGTH,
            icon: RowIcon::Ruler,
            label: "general-length",
            description: "general-length-description",
        };
        Picker {
            note: (choices.len() < LENGTH_CHOICES.len()).then(|| Note {
                text: translations.text("general-length-processor-note"),
                tone: NoteTone::Plain,
            }),
            ..picker(
                text,
                choices,
                self.settings.suggestion_length_in_use(),
                translations,
            )
        }
    }

    fn sentence_end_switch(&self, translations: &Translations) -> Switch {
        let is_on = self.settings.sentence_end == SentenceEnd::Stop;
        Switch {
            id: ControlId::new(SENTENCE_END),
            icon: RowIcon::StopButton,
            label: translations.text("general-sentence-end"),
            description: translations.text("general-sentence-end-description"),
            is_on,
            note: (!is_on).then(|| Note {
                text: translations.text("general-sentence-end-off-note"),
                tone: NoteTone::Warning,
            }),
        }
    }

    fn backend_picker(&self, model: &SuggestionModelState, translations: &Translations) -> Picker {
        let text = MenuText {
            id: BACKEND,
            icon: RowIcon::Chip,
            label: "models-hardware",
            description: "models-hardware-description",
        };
        Picker {
            is_enabled: !model.is_loading(),
            ..picker(text, &BACKEND_CHOICES, self.settings.backend, translations)
        }
    }
}

/// Whether `input` is a press of the button that resets all settings.
#[must_use]
pub fn presses_reset(input: &SettingsInput) -> bool {
    matches!(input, SettingsInput::Pressed(id) if id.as_str() == RESET)
}

/// The entries of the language menu: the language of the OS, then each language of the UI.
fn language_choices() -> impl Iterator<Item = Option<UiLanguage>> {
    iter::once(None).chain(UiLanguage::ALL.map(Some))
}

/// A switch row with the label and the description of the `texts` messages.
fn switch_row(
    id: &'static str,
    icon: RowIcon,
    (label, description): (&str, &str),
    is_on: bool,
    translations: &Translations,
) -> Row {
    Row::Switch(Switch {
        id: ControlId::new(id),
        icon,
        label: translations.text(label),
        description: translations.text(description),
        is_on,
        note: None,
    })
}

fn action_for_switch(id: &str, is_on: bool) -> Option<GeneralAction> {
    let (turn_on, turn_off) = match id {
        AUTOSTART => (GeneralAction::EnableAutostart, GeneralAction::DisableAutostart),
        CLIPBOARD => (
            GeneralAction::SwitchClipboard(ClipboardAccess::Allowed),
            GeneralAction::SwitchClipboard(ClipboardAccess::Denied),
        ),
        PREPARATION => (
            GeneralAction::SwitchPreparation(PromptPreparation::OnFocus),
            GeneralAction::SwitchPreparation(PromptPreparation::OnFirstKey),
        ),
        DISPLAY => (
            GeneralAction::SwitchDisplay(SuggestionDisplay::WordByWord),
            GeneralAction::SwitchDisplay(SuggestionDisplay::WhenComplete),
        ),
        TYPO_FIX => (
            GeneralAction::SwitchTypos(TypoFix::Offer),
            GeneralAction::SwitchTypos(TypoFix::Off),
        ),
        SENTENCE_END => (
            GeneralAction::SwitchSentenceEnd(SentenceEnd::Stop),
            GeneralAction::SwitchSentenceEnd(SentenceEnd::Continue),
        ),
        _ => return None,
    };
    Some(if is_on { turn_on } else { turn_off })
}

#[cfg(test)]
mod tests;
