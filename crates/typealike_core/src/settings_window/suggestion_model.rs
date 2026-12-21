//! The suggestion model: the downloaded model that writes the suggestions, its load on the
//! backend, and the menu that selects it.

use std::iter;

use crate::app::StopReason;
use crate::hub::ModelFile;
use crate::inference::{Backend, InferenceError, InferenceEvent, InferenceRequest};
use crate::localization::Translations;
use crate::settings_window::view::{ChoiceText, ControlId, Note, NoteTone, Picker, RowIcon};

/// The selected suggestion model and the state of its load.
///
/// ```
/// use typealike_core::hub::ModelFile;
/// use typealike_core::inference::{Backend, InferenceRequest};
/// use typealike_core::settings_window::suggestion_model::SuggestionModelState;
///
/// let file = ModelFile { repo: "owner/repo".to_owned(), name: "model.gguf".to_owned() };
/// let mut model = SuggestionModelState::new();
///
/// let request = model.select_model(file.clone());
///
/// assert_eq!(request, Some(InferenceRequest::Load { file, backend: Backend::Cpu }));
/// ```
#[derive(Debug, Default)]
pub struct SuggestionModelState {
    model: Option<SelectedModel>,
    backend: Backend,
}

#[derive(Debug)]
struct SelectedModel {
    file: ModelFile,
    state: ModelState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModelState {
    Loading,
    Ready,
    Failed(InferenceError),
    Unloaded(StopReason),
}

impl SuggestionModelState {
    /// Creates a state with no model selected that loads each model on the default backend.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a state with no model selected that loads each model on `backend`.
    #[must_use]
    pub fn with_backend(backend: Backend) -> Self {
        Self {
            backend,
            ..Self::default()
        }
    }

    /// Loads models on `backend` from now on, and loads the selected model again on it, unless
    /// it is unloaded. Returns the request to send, if any. Call it only while no model loads,
    /// see [`is_loading`](Self::is_loading), because a load that runs ignores the change.
    pub fn change_backend(&mut self, backend: Backend) -> Option<InferenceRequest> {
        self.backend = backend;
        let model = self
            .model
            .as_mut()
            .filter(|model| !matches!(model.state, ModelState::Unloaded(_)))?;
        model.state = ModelState::Loading;
        Some(InferenceRequest::Load {
            file: model.file.clone(),
            backend: self.backend,
        })
    }

    /// Whether a model loads now.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        self.model
            .as_ref()
            .is_some_and(|model| model.state == ModelState::Loading)
    }

    /// Returns the selected model once it loaded without an error.
    #[must_use]
    pub fn loaded_model(&self) -> Option<&ModelFile> {
        self.model
            .as_ref()
            .filter(|model| model.state == ModelState::Ready)
            .map(|model| &model.file)
    }

    /// Whether no model is in memory or on its way there: no model is selected, or the selected
    /// model is unloaded.
    #[must_use]
    pub fn is_model_unloaded(&self) -> bool {
        self.model
            .as_ref()
            .is_none_or(|model| matches!(model.state, ModelState::Unloaded(_)))
    }

    /// Unloads the selected model to free its memory while `reason` applies. The model stays
    /// selected, so that selecting it again loads it again. Returns the request to send, if any:
    /// none when no model is selected or the model is unloaded already.
    pub fn unload_model(&mut self, reason: StopReason) -> Option<InferenceRequest> {
        let model = self.model.as_mut()?;
        let was_unloaded = matches!(model.state, ModelState::Unloaded(_));
        model.state = ModelState::Unloaded(reason);
        (!was_unloaded).then_some(InferenceRequest::Unload)
    }

    /// Selects `file` without a load, as a model that `reason` keeps unloaded, when no model is
    /// selected.
    pub fn select_unloaded_model(&mut self, file: ModelFile, reason: StopReason) {
        if self.model.is_none() {
            self.model = Some(SelectedModel {
                file,
                state: ModelState::Unloaded(reason),
            });
        }
    }

    /// Selects `file` and loads it, unless it is loaded already or another model loads. Returns
    /// the request to send, if any.
    pub fn select_model(&mut self, file: ModelFile) -> Option<InferenceRequest> {
        let is_loaded = self
            .model
            .as_ref()
            .is_some_and(|model| model.file == file && model.state == ModelState::Ready);
        if is_loaded || self.is_loading() {
            return None;
        }
        self.model = Some(SelectedModel {
            file: file.clone(),
            state: ModelState::Loading,
        });
        Some(InferenceRequest::Load {
            file,
            backend: self.backend,
        })
    }

    /// Handles the outcome of an earlier load.
    pub fn on_event(&mut self, event: InferenceEvent) {
        let InferenceEvent::Loaded { file, result } = event else {
            return;
        };
        let loading_model = self
            .model
            .as_mut()
            .filter(|model| model.file == file && model.state == ModelState::Loading);
        if let Some(model) = loading_model {
            model.state = result.map_or_else(ModelState::Failed, |()| ModelState::Ready);
        }
    }

    /// The menu that picks the model, as control `id`, with `description` below its label and the
    /// texts of `translations`.
    pub(super) fn model_picker(
        &self,
        installed: &[ModelFile],
        id: ControlId,
        description: String,
        translations: &Translations,
    ) -> Picker {
        let menu = self.model_menu(installed);
        let placeholder = translations.text(placeholder_message(installed));
        Picker {
            id,
            icon: RowIcon::Robot,
            label: translations.text("model-menu"),
            description,
            choices: menu
                .entries
                .iter()
                .map(|entry| entry.map_or_else(|| placeholder.clone(), ModelFile::model_name))
                .collect(),
            choice_text: ChoiceText::Name,
            selected: menu.selected,
            is_enabled: !installed.is_empty() && !self.is_loading(),
            note: model_note(installed, self.selected_state(installed), translations),
        }
    }

    /// The model of the entry at `index` of [`Self::model_picker`], unless the entry is the
    /// placeholder.
    pub(super) fn model_at(&self, installed: &[ModelFile], index: usize) -> Option<ModelFile> {
        self.model_menu(installed)
            .entries
            .get(index)
            .copied()
            .flatten()
            .cloned()
    }

    fn model_menu<'files>(&self, installed: &'files [ModelFile]) -> ModelMenu<'files> {
        let models = installed.iter().map(Some);
        match self.selected_index(installed) {
            Some(index) => ModelMenu {
                entries: models.collect(),
                selected: index,
            },
            None => ModelMenu {
                entries: iter::once(None).chain(models).collect(),
                selected: 0,
            },
        }
    }

    /// The index of the selected model among the `installed` files.
    fn selected_index(&self, installed: &[ModelFile]) -> Option<usize> {
        let model = self.model.as_ref()?;
        installed.iter().position(|file| *file == model.file)
    }

    /// The state of the selected model, while it is among the `installed` files.
    fn selected_state(&self, installed: &[ModelFile]) -> Option<ModelState> {
        self.selected_index(installed)?;
        self.model.as_ref().map(|model| model.state)
    }
}

/// The entries of the model menu, top to bottom: `None` is the placeholder that shows while no
/// downloaded model is selected.
struct ModelMenu<'files> {
    entries: Vec<Option<&'files ModelFile>>,
    selected: usize,
}

fn placeholder_message(installed: &[ModelFile]) -> &'static str {
    if installed.is_empty() {
        "model-menu-none"
    } else {
        "model-menu-select"
    }
}

fn model_note(
    installed: &[ModelFile],
    selected_state: Option<ModelState>,
    translations: &Translations,
) -> Option<Note> {
    let (message, tone) = match selected_state {
        Some(ModelState::Loading) => ("model-starting", NoteTone::Busy),
        Some(ModelState::Failed(error)) => (error_message(error), NoteTone::Error),
        Some(ModelState::Unloaded(reason)) => (unloaded_message(reason), NoteTone::Plain),
        None if installed.is_empty() => ("model-needed", NoteTone::Plain),
        Some(ModelState::Ready) | None => return None,
    };
    Some(Note {
        text: translations.text(message),
        tone,
    })
}

fn unloaded_message(reason: StopReason) -> &'static str {
    match reason {
        StopReason::Paused => "model-paused",
        StopReason::EnergySaver => "model-energy-saver",
        StopReason::Game => "model-game",
        StopReason::FullScreen => "model-full-screen",
        StopReason::GpuMemory => "model-gpu-memory",
        StopReason::Idle => "model-idle",
    }
}

fn error_message(error: InferenceError) -> &'static str {
    match error {
        InferenceError::ModelMissing => "model-error-missing",
        InferenceError::ModelInvalid => "model-error-invalid",
        InferenceError::ModelTooLarge => "model-error-too-large",
        InferenceError::BackendUnavailable => "model-error-hardware",
        InferenceError::NoModel => "model-error-no-model",
        InferenceError::PromptTooLong => "model-error-text-too-long",
        InferenceError::Failed => "model-error-failed",
        InferenceError::Superseded => "model-error-superseded",
    }
}

#[cfg(test)]
mod tests;
