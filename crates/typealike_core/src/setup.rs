//! The setup: a window that shows when TypeAlike starts for the first time and after a reset of
//! the settings, until the user finishes it. It tells what TypeAlike does, lets the user pick the
//! languages that they write and what suggestions do with typos, asks for the name and the notes of
//! the user, lets the user pick what suggestions use, asks for the permissions of the OS, and
//! downloads the model. Its rows are the rows of the settings window, so each platform
//! renders them as in the settings window and sends back each [`SettingsInput`].
//!
//! After the setup, the same window shows only the permission step when TypeAlike lacks a
//! permission.

use crate::desktop::{Permission, PermissionState};
use crate::engine::split_next_part;
use crate::hub::ModelFile;
use crate::localization::{MessageArgument, Translations, UiLanguage};
use crate::settings::{
    ClipboardAccess, HistoryAccess, PersonalizationSettings, ScreenTextAccess, ScreenTextSettings, TypoRule,
};
use crate::settings_window::general::{CLIPBOARD, GeneralAction, GeneralPane};
use crate::settings_window::languages::LanguagesPane;
use crate::settings_window::models::ModelsPane;
use crate::settings_window::permissions::permission_row;
use crate::settings_window::personalization::HISTORY;
use crate::settings_window::screen_text::SCREEN_TEXT;
use crate::settings_window::suggestion_model::SuggestionModelState;
use crate::settings_window::view::{Button, ControlId, Row, RowIcon, Section, SettingsInput, Switch};

const BACK: &str = "setup-back";
const NEXT: &str = "setup-next";
const AUTOSTART: &str = "setup-autostart";
const OTHER_MODELS: &str = "setup-other-models";
const TYPOS: &str = "setup-typos";

/// Everything that the setup window shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupView {
    /// The title of the window.
    pub window_title: String,
    /// The step that the window shows. Each platform shows the picture of the step above its title.
    pub step: SetupStep,
    /// Which step of how many the window shows, or `None` for a setup with only one step.
    pub progress: Option<StepProgress>,
    /// The title of the step, in sentence case.
    pub title: String,
    /// One to three sentences below the title, on a step whose rows do not tell what the step is
    /// for or what to do.
    pub body: Option<String>,
    /// The demo of a suggestion below the body.
    pub demo: Option<Demo>,
    /// The sections, top to bottom, as in the settings window.
    pub sections: Vec<Section>,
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
}

/// A step of the setup. The order of the variants is the order of the setup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SetupStep {
    /// What TypeAlike does.
    Welcome,
    /// The languages that the user writes, and what suggestions do with typos and unknown words.
    Languages,
    /// The name and the notes of the user.
    About,
    /// What suggestions can use: the earlier writing, the copied text and the screen text.
    Sources,
    /// The permissions of the OS: Accessibility, which suggestions need, and the screen capture for
    /// the OCR. Only an OS that asks the user for Accessibility has this step.
    Permission,
    /// The download of the model.
    Model,
    /// Where to try TypeAlike, where its icon is, and the switch that starts it at login.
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

/// A suggestion as it shows while the user types: the typed text, the suggestion after it in
/// gray, and the key that types the next part of the suggestion. The suggestion is the next part
/// and then the rest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Demo {
    /// The text that the user types.
    pub typed: String,
    /// The part of the suggestion that one press of the key types: its next word, with the space
    /// before it.
    pub next_part: String,
    /// The rest of the suggestion, which stays gray after the key types the next part.
    pub rest: String,
    /// The name of the key that types the next part, on a key cap.
    pub key: String,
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
    SwitchTypos(bool),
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
    /// The user turned on or off the check of typos: the rule for typos and the typo fix.
    Typos(bool),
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
/// of the model shows, and the choice of the autostart switch, which applies when the user
/// finishes the setup. The switch is on by default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SetupFlow {
    scope: SetupScope,
    step: SetupStep,
    model_choice: ModelChoice,
    is_autostart_on: bool,
}

impl SetupFlow {
    /// A setup at its first step.
    pub(crate) fn new() -> Self {
        Self {
            scope: SetupScope::Full,
            step: SetupStep::Welcome,
            model_choice: ModelChoice::Recommended,
            is_autostart_on: true,
        }
    }

    /// A setup with only the permission step, which asks again for a permission that TypeAlike
    /// lacks after the setup.
    pub(crate) fn permission_only() -> Self {
        Self {
            scope: SetupScope::Permission,
            step: SetupStep::Permission,
            ..Self::new()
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
            SettingsInput::Toggled { id, is_on } if id.as_str() == TYPOS => {
                Some(SetupAction::SwitchTypos(*is_on))
            }
            _ => None,
        }
    }

    /// Handles `action`. The next button goes on only while the step allows it. A new step shows
    /// the recommended model again.
    pub(crate) fn on_action(&mut self, action: SetupAction, context: &SetupContext<'_>) -> SetupOutcome {
        let steps = self.steps(context.permissions);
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
            SetupAction::SwitchTypos(is_on) => return SetupOutcome::Typos(is_on),
        }
        SetupOutcome::Shown
    }

    fn go_to(&mut self, step: SetupStep) {
        self.step = step;
        self.model_choice = ModelChoice::Recommended;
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

    /// The steps of the setup: the welcome and the languages, the steps about the user, then the
    /// permission step only on an OS that asks for the Accessibility permission, the model, and
    /// the last step. A setup with only the permission step has no other step.
    fn steps(&self, permissions: &[(Permission, PermissionState)]) -> Vec<SetupStep> {
        if self.scope == SetupScope::Permission {
            return vec![SetupStep::Permission];
        }
        let permission = permissions
            .iter()
            .any(|&(permission, _)| permission == Permission::Accessibility)
            .then_some(SetupStep::Permission);
        [
            SetupStep::Welcome,
            SetupStep::Languages,
            SetupStep::About,
            SetupStep::Sources,
        ]
        .into_iter()
        .chain(permission)
        .chain([SetupStep::Model, SetupStep::Ready])
        .collect()
    }

    /// The view of the step that the setup shows.
    pub(crate) fn view(&self, context: &SetupContext<'_>) -> SetupView {
        let translations = context.translations;
        let steps = self.steps(context.permissions);
        let index = step_index(&steps, self.step);
        let number = index + 1;
        let count = steps.len();
        let step_content = match self.step {
            SetupStep::Welcome => welcome(context),
            SetupStep::Languages => languages(context),
            SetupStep::About => about(context),
            SetupStep::Sources => sources(context),
            SetupStep::Permission => permission(context),
            SetupStep::Model => self.model(context),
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
                | SetupStep::Model,
            ) => "setup-continue",
        };
        SetupView {
            window_title: translations.text("setup-window-title"),
            step: self.step,
            progress: (count > 1).then(|| StepProgress {
                number,
                count,
                text: translations.text_with(
                    "setup-progress",
                    &[
                        ("number", count_argument(number)),
                        ("count", count_argument(count)),
                    ],
                ),
            }),
            title: translations.text(step_content.title),
            body: step_content.body.map(|body| translations.text(body)),
            demo: step_content.demo,
            sections: step_content.sections,
            footnote: step_content.footnote,
            back: (index > 0).then(|| button(BACK, "setup-back", true, translations)),
            next: button(NEXT, next_label, can_continue(self.step, context), translations),
            language: translations.language(),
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

    fn ready(&self, context: &SetupContext<'_>) -> StepContent {
        let translations = context.translations;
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
            body: Some("setup-ready-body"),
            sections: autostart.into_iter().collect(),
            footnote: Some(translations.text(tray)),
            ..StepContent::new("setup-ready-title")
        }
    }
}

/// The parts of a step that differ from step to step.
struct StepContent {
    title: &'static str,
    body: Option<&'static str>,
    demo: Option<Demo>,
    sections: Vec<Section>,
    footnote: Option<String>,
}

impl StepContent {
    fn new(title: &'static str) -> Self {
        Self {
            title,
            body: None,
            demo: None,
            sections: Vec::new(),
            footnote: None,
        }
    }
}

fn has_model(context: &SetupContext<'_>) -> bool {
    context.general.settings().suggestion_model.is_some() || !context.installed.is_empty()
}

/// The index of `step` in `steps`. A step that the OS does not have, such as the permission step,
/// counts as the step before it.
fn step_index(steps: &[SetupStep], step: SetupStep) -> usize {
    steps.iter().rposition(|&each| each <= step).unwrap_or(0)
}

/// Whether the user can go on from `step`: the model must be on the computer, so a download must
/// finish, and the Accessibility permission must be given.
fn can_continue(step: SetupStep, context: &SetupContext<'_>) -> bool {
    match step {
        SetupStep::Model => has_model(context),
        SetupStep::Permission => context.permissions.iter().all(|&(permission, state)| {
            permission != Permission::Accessibility || state == PermissionState::Granted
        }),
        SetupStep::Welcome
        | SetupStep::Languages
        | SetupStep::About
        | SetupStep::Sources
        | SetupStep::Ready => true,
    }
}

/// The step of the welcome, with a demo whose key types the part of the suggestion that Tab types,
/// and the language menu.
fn welcome(context: &SetupContext<'_>) -> StepContent {
    let translations = context.translations;
    let suggestion = format!(" {}", translations.text("setup-demo-suggestion"));
    let (next_part, rest) = split_next_part(&suggestion);
    StepContent {
        demo: Some(Demo {
            typed: translations.text("setup-demo-typed"),
            next_part: next_part.to_owned(),
            rest: rest.to_owned(),
            key: translations.text("setup-demo-key"),
        }),
        body: Some("setup-welcome-body"),
        sections: vec![context.general.language_section(translations)],
        ..StepContent::new("setup-welcome-title")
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
        "setup-other-models",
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

/// The step of the languages that the user writes, and of one switch for the check of typos, so
/// that the step fits in the window. The Languages and typos page has a switch for the rule for
/// typos and one for the typo fix. Each row tells what it does, so the step has no body.
fn languages(context: &SetupContext<'_>) -> StepContent {
    let translations = context.translations;
    let typos = Row::Switch(Switch {
        id: ControlId::new(TYPOS),
        icon: RowIcon::SpellCheck,
        label: translations.text("setup-typos"),
        description: translations.text("setup-typos-description"),
        is_on: context.general.settings().typo_rule == TypoRule::HideSuggestions,
        note: None,
    });
    StepContent {
        sections: vec![
            context.languages.languages_section(translations),
            Section::new(vec![typos]),
        ],
        ..StepContent::new("setup-languages-title")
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

/// The step of what suggestions can use. Each switch tells what it gives, so the step has no body.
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
        rows: vec![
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
            switch(
                SCREEN_TEXT,
                RowIcon::Monitor,
                ("screen-text-switch", "setup-screen-text-description"),
                context.screen_text.access == ScreenTextAccess::Allowed,
            ),
        ],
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
