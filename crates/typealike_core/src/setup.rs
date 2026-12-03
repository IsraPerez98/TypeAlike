//! The setup: a window that shows when TypeAlike starts for the first time and after a reset of
//! the settings, until the user finishes it. It lets the user try Tab in a practice field, lets the
//! user pick what suggestions use, asks for the permissions of the OS, starts the model download, lets the user
//! pick the languages that they write (only where the user picks the languages), asks for the name
//! and the notes of the user, and lets the user pick how suggestions work. The download runs while
//! the user goes on, and the footer shows its state. Its rows are the rows of the settings window,
//! so each platform renders them as in the settings window and sends back each [`SettingsInput`].
//!
//! After the setup, the same window shows only the permission step when TypeAlike lacks a
//! permission.

mod practice;

use crate::desktop::{Permission, PermissionState};
use crate::hub::ModelFile;
use crate::key::{Key, Press};
use crate::localization::{MessageArgument, Translations, UiLanguage};
use crate::settings::{
    ClipboardAccess, HistoryAccess, PersonalizationSettings, ScreenTextAccess, ScreenTextSettings,
};
use crate::settings_window::general::{CLIPBOARD, GeneralAction, GeneralPane};
use crate::settings_window::languages::LanguagesPane;
use crate::settings_window::models::{ModelDownload, ModelsPane, percent_argument};
use crate::settings_window::permissions::permission_row;
use crate::settings_window::personalization::HISTORY;
use crate::settings_window::screen_text::screen_text_rows;
use crate::settings_window::suggestion_model::SuggestionModelState;
use crate::settings_window::view::{
    Button, ControlId, Permille, Picker, Row, RowIcon, Section, SettingsInput, Switch,
};
use crate::setup::practice::{PRACTICE, PRACTICE_AGAIN, TabPractice};
pub use crate::setup::practice::{Practice, PracticePhase};

const BACK: &str = "setup-back";
const NEXT: &str = "setup-next";
const AUTOSTART: &str = "setup-autostart";
const OTHER_MODELS: &str = "setup-other-models";

/// Everything that the setup window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupView {
    /// The title of the window.
    pub window_title: String,
    /// The step that the window shows. Each platform shows the picture of the step above its title.
    pub step: SetupStep,
    /// Which step of the steps between the welcome step and the last step the window shows, or
    /// `None` on the welcome step, on the last step and in a setup with only one step.
    pub progress: Option<StepProgress>,
    /// The title of the step, in sentence case.
    pub title: String,
    /// One to three sentences below the title, on a step whose rows do not tell what the step is
    /// for or what to do.
    pub body: Option<String>,
    /// The practice of Tab below the body, only on the welcome step.
    pub practice: Option<Practice>,
    /// The sections, top to bottom, as in the settings window.
    pub sections: Vec<Section>,
    /// The language menu, which each platform shows in the footer, outside the content of the
    /// step. Only the welcome step has it.
    pub language_menu: Option<Picker>,
    /// A short line at the bottom of the step, such as the promise that the text stays on the
    /// computer.
    pub footnote: Option<String>,
    /// The button that goes back to the step before. The first step of the setup has none.
    pub back: Option<Button>,
    /// The button that goes to the next step, or that ends the setup on its last step. It is the
    /// default button of the window.
    pub next: Button,
    /// The language of the texts.
    pub language: UiLanguage,
    /// Whether the step plays the intro: only the welcome step of a full setup, the first time
    /// that the setup opens while TypeAlike runs.
    pub opening: Opening,
    /// The name of the chapter of the step, in small text above the title. The welcome step, the
    /// last step and the setup with only the permission step have none.
    pub chapter: Option<String>,
    /// The status of the model download in the footer, or `None` when the step shows none.
    pub download: Option<DownloadLine>,
    /// Whether TypeAlike can write suggestions when the setup ends, only on the last step.
    pub ready: Option<ReadyState>,
}

/// Whether TypeAlike can write suggestions at the end of the setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyState {
    /// A model is on the computer.
    Ready,
    /// No model is on the computer, but a model downloads.
    Downloading,
    /// No model is on the computer, and no model downloads.
    ModelMissing,
}

/// Whether the welcome step plays the intro when the setup window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opening {
    /// The parts of the step show one after the other, the last word of the start text of the
    /// practice types, and its suggestion arrives.
    Intro,
    /// The step shows at once.
    Plain,
}

/// The status line of the model download in the footer of the setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadLine {
    /// The state, which gives the symbol before the text.
    pub state: DownloadState,
    /// The text of the line.
    pub text: String,
}

/// The state of the model download that the footer line shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadState {
    /// The model downloads, and this much of its file arrived.
    Running(Permille),
    /// The first model download of the setup finished.
    Finished,
    /// The model download failed.
    Failed,
}

/// A step of the setup. The order of the variants is the order of the setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SetupStep {
    /// What TypeAlike does.
    Welcome,
    /// What suggestions can use: the earlier writing, the copied text and the screen text. It
    /// comes before the permission step, which asks for the screen capture only while the screen
    /// text is on.
    Sources,
    /// The permissions of the OS: Accessibility, which suggestions need, and the screen capture for
    /// the OCR. Only an OS that asks the user for Accessibility has this step. It comes before the
    /// model step, because the screen capture asks to quit TypeAlike, which stops a download.
    Permission,
    /// The model download, which goes on while the user does the next steps.
    Model,
    /// The languages that the user writes. Only a platform where the user picks the languages has
    /// this step.
    Languages,
    /// The name and the notes of the user.
    About,
    /// How suggestions work: the settings of the Suggestions page. It comes after the model step,
    /// because the backend of that step limits the suggestion length.
    Suggestions,
    /// Where to try TypeAlike, where its icon is, and the switch that starts it at login. Without a
    /// model and a download, it also shows the model that TypeAlike recommends.
    Ready,
}

/// Which step of how many the setup window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepProgress {
    /// The number of the step, from 1.
    pub number: usize,
    /// The number of steps.
    pub count: usize,
    /// The same as a text, for screen readers.
    pub text: String,
}

/// Where the platform shows the icon of TypeAlike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayPlace {
    /// The notification area of the taskbar (Windows).
    NotificationArea,
    /// The menu bar (macOS).
    MenuBar,
}

/// Something that the user did with a control of the setup that no pane owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetupAction {
    Back,
    Next,
    SwitchAutostart(bool),
    ShowOtherModels,
    Practice(Key, Press),
    RestartPractice,
}

/// What the controller must do after a setup action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SetupOutcome {
    /// The setup shows its new state.
    Shown,
    /// The user finished the setup, and the setup window closes. The action applies the choice of
    /// the autostart switch.
    Finished(GeneralAction),
    /// The user gave the permission again in the setup with only the permission step, and the
    /// setup window closes. No setting changes.
    Done,
}

/// What the setup shows: the settings and the state of the panes, and the platform.
pub(crate) struct SetupContext<'context> {
    pub(crate) general: &'context GeneralPane,
    pub(crate) languages: &'context LanguagesPane,
    pub(crate) models: &'context ModelsPane,
    pub(crate) suggestion_model: &'context SuggestionModelState,
    pub(crate) installed: &'context [ModelFile],
    pub(crate) personalization: &'context PersonalizationSettings,
    pub(crate) screen_text: &'context ScreenTextSettings,
    pub(crate) permissions: &'context [(Permission, PermissionState)],
    pub(crate) tray: TrayPlace,
    pub(crate) translations: &'context Translations,
}

/// Which models the step of the model shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelChoice {
    /// The model that TypeAlike recommends, and a button that shows the other models.
    Recommended,
    /// The models of the Models page and the search of Hugging Face.
    Other,
}

/// Which steps a setup shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SetupScope {
    /// Each step, from the welcome to the ready step.
    Full,
    /// Only the permission step, when TypeAlike lacks a permission after the setup.
    Permission,
}

/// The state of an open setup window: its steps, the step that it shows, the models that the step
/// of the model shows, the practice of Tab, and the choice of the autostart switch, which applies
/// when the user finishes the setup. The switch is on by default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SetupFlow {
    scope: SetupScope,
    step: SetupStep,
    model_choice: ModelChoice,
    is_autostart_on: bool,
    opening: Opening,
    has_downloaded_first_model: bool,
    practice: TabPractice,
}

impl SetupFlow {
    /// A setup at its first step, which plays the intro with [`Opening::Intro`].
    pub(crate) fn new(opening: Opening) -> Self {
        Self {
            scope: SetupScope::Full,
            step: SetupStep::Welcome,
            model_choice: ModelChoice::Recommended,
            is_autostart_on: true,
            opening,
            has_downloaded_first_model: false,
            practice: TabPractice::default(),
        }
    }

    /// Keeps that the first model download finished while the setup shows.
    pub(crate) fn on_first_model_downloaded(&mut self) {
        self.has_downloaded_first_model = true;
    }

    /// A setup with only the permission step, which asks again for a permission that TypeAlike
    /// lacks after the setup.
    pub(crate) fn permission_only() -> Self {
        Self {
            scope: SetupScope::Permission,
            step: SetupStep::Permission,
            ..Self::new(Opening::Plain)
        }
    }

    /// The action of `input`, when `input` is for a control of the setup that no pane owns.
    pub(crate) fn action_for(input: &SettingsInput) -> Option<SetupAction> {
        match input {
            SettingsInput::Pressed(id) if id.as_str() == BACK => Some(SetupAction::Back),
            SettingsInput::Pressed(id) if id.as_str() == NEXT => Some(SetupAction::Next),
            SettingsInput::Toggled { id, is_on } if id.as_str() == AUTOSTART => {
                Some(SetupAction::SwitchAutostart(*is_on))
            }
            SettingsInput::Pressed(id) if id.as_str() == OTHER_MODELS => Some(SetupAction::ShowOtherModels),
            SettingsInput::KeyPressed { id, key, press } if id.as_str() == PRACTICE => {
                Some(SetupAction::Practice(*key, *press))
            }
            SettingsInput::Pressed(id) if id.as_str() == PRACTICE_AGAIN => Some(SetupAction::RestartPractice),
            _ => None,
        }
    }

    /// Handles `action`. The next button goes on only while the step allows it. A new step shows
    /// the recommended model again.
    pub(crate) fn on_action(&mut self, action: SetupAction, context: &SetupContext<'_>) -> SetupOutcome {
        let steps = self.steps(context);
        let index = step_index(&steps, self.step);
        match action {
            SetupAction::Back => self.go_to(steps[index.saturating_sub(1)]),
            SetupAction::Next if !can_continue(self.step, context) => {}
            SetupAction::Next => match steps.get(index + 1) {
                Some(&next) => self.go_to(next),
                None => return self.end(),
            },
            SetupAction::SwitchAutostart(is_on) => self.is_autostart_on = is_on,
            SetupAction::ShowOtherModels => self.model_choice = ModelChoice::Other,
            SetupAction::Practice(key, press) => self.practice.on_key(key, press, context.translations),
            SetupAction::RestartPractice => self.practice.restart(),
        }
        SetupOutcome::Shown
    }

    /// Starts the practice of Tab again, such as after a change of the language of the UI, whose
    /// practice has another text.
    pub(crate) fn restart_practice(&mut self) {
        self.practice.restart();
    }

    fn go_to(&mut self, step: SetupStep) {
        self.step = step;
        self.model_choice = ModelChoice::Recommended;
        self.opening = Opening::Plain;
    }

    /// What the next button does on the last step.
    fn end(&self) -> SetupOutcome {
        match self.scope {
            SetupScope::Permission => SetupOutcome::Done,
            SetupScope::Full if self.is_autostart_on => {
                SetupOutcome::Finished(GeneralAction::EnableAutostart)
            }
            SetupScope::Full => SetupOutcome::Finished(GeneralAction::DisableAutostart),
        }
    }

    /// The steps of the setup: the welcome, what suggestions use, the permission step only on an
    /// OS that asks for the Accessibility permission, the model, the languages only where the user
    /// picks them, the name and the notes, how suggestions work, and the last step. A setup with
    /// only the permission step has no other step.
    fn steps(&self, context: &SetupContext<'_>) -> Vec<SetupStep> {
        if self.scope == SetupScope::Permission {
            return vec![SetupStep::Permission];
        }
        let languages = context
            .languages
            .has_language_list()
            .then_some(SetupStep::Languages);
        let permission = context
            .permissions
            .iter()
            .any(|&(permission, _)| permission == Permission::Accessibility)
            .then_some(SetupStep::Permission);
        [SetupStep::Welcome, SetupStep::Sources]
            .into_iter()
            .chain(permission)
            .chain([SetupStep::Model])
            .chain(languages)
            .chain([SetupStep::About, SetupStep::Suggestions, SetupStep::Ready])
            .collect()
    }

    /// The view of the step that the setup shows.
    pub(crate) fn view(&self, context: &SetupContext<'_>) -> SetupView {
        let translations = context.translations;
        let steps = self.steps(context);
        let index = step_index(&steps, self.step);
        let step_content = match self.step {
            SetupStep::Welcome => self.welcome(context),
            SetupStep::Languages => languages(context),
            SetupStep::About => about(context),
            SetupStep::Sources => sources(context),
            SetupStep::Permission => permission(context),
            SetupStep::Model => self.model(context),
            SetupStep::Suggestions => suggestions(context),
            SetupStep::Ready => self.ready(context),
        };
        let next_label = match (self.scope, self.step) {
            (SetupScope::Permission, _) => "setup-done",
            (SetupScope::Full, SetupStep::Welcome) => "setup-start",
            (SetupScope::Full, SetupStep::Ready) => "setup-finish",
            (
                SetupScope::Full,
                SetupStep::Languages
                | SetupStep::About
                | SetupStep::Sources
                | SetupStep::Permission
                | SetupStep::Model
                | SetupStep::Suggestions,
            ) => "setup-continue",
        };
        SetupView {
            window_title: translations.text("setup-window-title"),
            step: self.step,
            progress: self.progress(&steps, translations),
            title: translations.text(step_content.title),
            body: step_content.body.map(|body| translations.text(body)),
            practice: step_content.practice,
            sections: step_content.sections,
            language_menu: step_content.language_menu,
            footnote: step_content.footnote,
            back: (index > 0).then(|| button(BACK, "setup-back", true, translations)),
            next: button(NEXT, next_label, can_continue(self.step, context), translations),
            language: translations.language(),
            opening: self.opening,
            chapter: self.chapter().map(|chapter| translations.text(chapter)),
            download: self.download_line(context),
            ready: (self.step == SetupStep::Ready).then(|| ready_state(context)),
        }
    }

    /// The message of the chapter name of the step that shows. Only a full setup has chapters.
    fn chapter(&self) -> Option<&'static str> {
        match self.scope {
            SetupScope::Full => chapter(self.step),
            SetupScope::Permission => None,
        }
    }

    /// Which step of the `steps` with a chapter shows, or `None` for a step without a chapter.
    fn progress(&self, steps: &[SetupStep], translations: &Translations) -> Option<StepProgress> {
        self.chapter()?;
        let chapter_steps: Vec<SetupStep> = steps
            .iter()
            .copied()
            .filter(|&step| chapter(step).is_some())
            .collect();
        let number = step_index(&chapter_steps, self.step) + 1;
        let count = chapter_steps.len();
        Some(StepProgress {
            number,
            count,
            text: translations.text_with(
                "setup-progress",
                &[
                    ("number", count_argument(number)),
                    ("count", count_argument(count)),
                ],
            ),
        })
    }

    /// The footer line of the model download: its progress while a model downloads, its failure
    /// on the steps between the model step and the last step, or the end of the first model
    /// download of the setup. The model step and the setup with only the permission step show no
    /// line. The last step without a model shows the row of the model in its place.
    fn download_line(&self, context: &SetupContext<'_>) -> Option<DownloadLine> {
        let translations = context.translations;
        if self.scope == SetupScope::Permission || self.step == SetupStep::Model {
            return None;
        }
        let is_after_the_model_step = SetupStep::Model < self.step && self.step < SetupStep::Ready;
        let (state, text) = match context.models.model_download() {
            Some(ModelDownload::Running(progress)) => (
                DownloadState::Running(progress),
                translations.text_with(
                    "setup-download-running",
                    &[("percent", percent_argument(progress))],
                ),
            ),
            Some(ModelDownload::Failed) if is_after_the_model_step && !has_model(context) => {
                (DownloadState::Failed, translations.text("setup-download-failed"))
            }
            _ if self.has_downloaded_first_model && has_model(context) => (
                DownloadState::Finished,
                translations.text("setup-download-finished"),
            ),
            _ => return None,
        };
        Some(DownloadLine { state, text })
    }

    /// The step of the welcome: the practice of Tab, and the language menu outside its content.
    fn welcome(&self, context: &SetupContext<'_>) -> StepContent {
        let translations = context.translations;
        StepContent {
            practice: Some(self.practice.view(translations)),
            body: Some("setup-welcome-body"),
            language_menu: Some(context.general.language_picker(translations)),
            ..StepContent::new("setup-welcome-title")
        }
    }

    /// The step of the model, from top to bottom: the menu of the backend, the models, the menu
    /// of the suggestion model while a model is on the computer, and a link to the other models.
    /// The models are the model that TypeAlike recommends while no model is on the computer. After
    /// the link, they are the models of the Models page and the search of Hugging Face, and the
    /// link goes.
    fn model(&self, context: &SetupContext<'_>) -> StepContent {
        let translations = context.translations;
        let general = context.general;
        let backend = general.settings().backend;
        let (models, other_models) = match self.model_choice {
            ModelChoice::Other => (context.models.browser_sections(backend, translations), None),
            ModelChoice::Recommended => (
                recommended_section(context).into_iter().collect(),
                Some(other_models_section(translations)),
            ),
        };
        let has_model = !context.installed.is_empty();
        let model_menu = has_model.then(|| {
            general.suggestion_model_section(context.suggestion_model, context.installed, translations)
        });
        let title = if has_model {
            "setup-model-select-title"
        } else {
            "setup-model-title"
        };
        StepContent {
            sections: general
                .backend_section(context.suggestion_model, translations)
                .into_iter()
                .chain(models)
                .chain(model_menu)
                .chain(other_models)
                .collect(),
            ..StepContent::new(title)
        }
    }

    /// The last step. Without a model and a download, it shows the model that TypeAlike
    /// recommends above the autostart switch.
    fn ready(&self, context: &SetupContext<'_>) -> StepContent {
        let translations = context.translations;
        let (title, body, model) = match ready_state(context) {
            ReadyState::Ready => ("setup-ready-title", "setup-ready-body", None),
            ReadyState::Downloading => ("setup-almost-ready-title", "setup-almost-ready-body", None),
            ReadyState::ModelMissing => {
                let model = recommended_section(context).map(|section| Section {
                    footer: None,
                    ..section
                });
                ("setup-almost-ready-title", "setup-model-missing-body", model)
            }
        };
        let autostart = context.general.has_autostart().then(|| {
            Section::new(vec![Row::Switch(Switch {
                id: ControlId::new(AUTOSTART),
                icon: RowIcon::Power,
                label: translations.text("general-autostart"),
                description: translations.text("general-autostart-description"),
                is_on: self.is_autostart_on,
                note: None,
            })])
        });
        let tray = match context.tray {
            TrayPlace::NotificationArea => "setup-tray-notification-area",
            TrayPlace::MenuBar => "setup-tray-menu-bar",
        };
        StepContent {
            body: Some(body),
            sections: model.into_iter().chain(autostart).collect(),
            footnote: Some(translations.text(tray)),
            ..StepContent::new(title)
        }
    }
}

/// The parts of a step that differ from step to step.
struct StepContent {
    title: &'static str,
    body: Option<&'static str>,
    practice: Option<Practice>,
    sections: Vec<Section>,
    language_menu: Option<Picker>,
    footnote: Option<String>,
}

impl StepContent {
    fn new(title: &'static str) -> Self {
        Self {
            title,
            body: None,
            practice: None,
            sections: Vec::new(),
            language_menu: None,
            footnote: None,
        }
    }
}

fn has_model(context: &SetupContext<'_>) -> bool {
    context.general.settings().suggestion_model.is_some() || !context.installed.is_empty()
}

fn is_downloading(context: &SetupContext<'_>) -> bool {
    matches!(context.models.model_download(), Some(ModelDownload::Running(_)))
}

fn ready_state(context: &SetupContext<'_>) -> ReadyState {
    if has_model(context) {
        ReadyState::Ready
    } else if is_downloading(context) {
        ReadyState::Downloading
    } else {
        ReadyState::ModelMissing
    }
}

/// The message of the name of the chapter of `step`. Only the steps between the welcome step and
/// the last step have a chapter.
fn chapter(step: SetupStep) -> Option<&'static str> {
    match step {
        SetupStep::Welcome | SetupStep::Ready => None,
        SetupStep::Sources | SetupStep::Permission => Some("setup-chapter-privacy"),
        SetupStep::Model => Some("setup-chapter-model"),
        SetupStep::Languages | SetupStep::About => Some("setup-chapter-you"),
        SetupStep::Suggestions => Some("setup-chapter-suggestions"),
    }
}

/// The index of `step` in `steps`. A step that the OS does not have, such as the permission step,
/// counts as the step before it.
fn step_index(steps: &[SetupStep], step: SetupStep) -> usize {
    steps.iter().rposition(|&each| each <= step).unwrap_or(0)
}

/// Whether the user can go on from `step`: a model must be on the computer or download, and the
/// Accessibility permission must be given.
fn can_continue(step: SetupStep, context: &SetupContext<'_>) -> bool {
    match step {
        SetupStep::Model | SetupStep::Ready => has_model(context) || is_downloading(context),
        SetupStep::Permission => context.permissions.iter().all(|&(permission, state)| {
            permission != Permission::Accessibility || state == PermissionState::Granted
        }),
        SetupStep::Welcome
        | SetupStep::Languages
        | SetupStep::About
        | SetupStep::Sources
        | SetupStep::Suggestions => true,
    }
}

/// The model that TypeAlike recommends, while no model is on the computer. While TypeAlike reads
/// the memory of the graphics card, the section tells it.
fn recommended_section(context: &SetupContext<'_>) -> Option<Section> {
    let translations = context.translations;
    let recommended = recommended_rows(context);
    if recommended.is_empty() {
        None
    } else if context
        .models
        .is_reading_gpu_memory(context.general.settings().backend)
    {
        Some(Section::new(vec![Row::Loading(
            translations.text("setup-model-checking"),
        )]))
    } else {
        Some(Section {
            footer: Some(translations.text("setup-model-footer")),
            ..Section::new(recommended)
        })
    }
}

/// The link that shows the other models, an option that most users do not need.
fn other_models_section(translations: &Translations) -> Section {
    Section::new(vec![Row::Link(button(
        OTHER_MODELS,
        "models-search-other",
        true,
        translations,
    ))])
}

/// The row of the model that TypeAlike recommends, below its warning, while no model is on the
/// computer.
fn recommended_rows(context: &SetupContext<'_>) -> Vec<Row> {
    let backend = context.general.settings().backend;
    let translations = context.translations;
    context
        .models
        .recommendation_warning(backend, translations)
        .into_iter()
        .chain(context.models.recommended_row(backend, translations))
        .collect()
}

/// The step of the permissions: Accessibility, and the screen capture for the OCR while the screen
/// text is on, as the Copied and screen text pane asks for it.
fn permission(context: &SetupContext<'_>) -> StepContent {
    let is_screen_text_on = context.screen_text.access == ScreenTextAccess::Allowed;
    let rows = context
        .permissions
        .iter()
        .filter(|&&(permission, _)| permission != Permission::ScreenRecording || is_screen_text_on)
        .map(|&(permission, state)| permission_row(permission, state, context.translations))
        .collect();
    StepContent {
        body: Some("setup-permission-body"),
        sections: vec![Section::new(rows)],
        ..StepContent::new("setup-permission-title")
    }
}

/// The step of the languages that the user writes. Its section tells what it does, so the step
/// has no body.
fn languages(context: &SetupContext<'_>) -> StepContent {
    StepContent {
        sections: vec![context.languages.languages_section(context.translations)],
        ..StepContent::new("setup-languages-title")
    }
}

/// The step of how suggestions work: the section of the Suggestions page. Each row tells what it
/// does, so the step has no body.
fn suggestions(context: &SetupContext<'_>) -> StepContent {
    StepContent {
        sections: vec![context.general.suggestions_section(context.translations)],
        ..StepContent::new("setup-suggestions-title")
    }
}

/// The step of the name and the notes. Each row tells how suggestions use it, so the step has no
/// body.
fn about(context: &SetupContext<'_>) -> StepContent {
    StepContent {
        sections: vec![context.general.writer_section(context.translations)],
        ..StepContent::new("setup-about-title")
    }
}

/// The step of what suggestions can use: the switches of the earlier writing, the copied text and
/// the screen text, and the switch of the screen text of the previous app while the screen text and
/// the earlier writing are on. Each switch tells what it gives, so the step has no body.
fn sources(context: &SetupContext<'_>) -> StepContent {
    let translations = context.translations;
    let switch = |id: &'static str, icon, (label, description): (&str, &str), is_on| {
        Row::Switch(Switch {
            id: ControlId::new(id),
            icon,
            label: translations.text(label),
            description: translations.text(description),
            is_on,
            note: None,
        })
    };
    let sources = Section {
        heading: None,
        back: None,
        rows: [
            switch(
                HISTORY,
                RowIcon::ClockArrow,
                ("personalization-history", "setup-history-description"),
                context.personalization.history == HistoryAccess::On,
            ),
            switch(
                CLIPBOARD,
                RowIcon::Clipboard,
                ("screen-text-clipboard", "screen-text-clipboard-description"),
                context.general.settings().clipboard_access == ClipboardAccess::Allowed,
            ),
        ]
        .into_iter()
        .chain(screen_text_rows(
            context.screen_text,
            context.personalization.history,
            translations,
        ))
        .collect(),
        footer: Some(translations.text("setup-sources-footer")),
    };
    StepContent {
        sections: vec![sources],
        ..StepContent::new("setup-sources-title")
    }
}

fn button(id: &'static str, label: &str, is_enabled: bool, translations: &Translations) -> Button {
    Button {
        id: ControlId::new(id),
        label: translations.text(label),
        is_enabled,
    }
}

fn count_argument(count: usize) -> MessageArgument<'static> {
    MessageArgument::Number(u32::try_from(count).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests;
