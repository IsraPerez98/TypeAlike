//! The tests of the suggestion model state.

use super::*;
use crate::test_support::{UiText, english, model_file, writing_rule_breaks};

fn loading_note() -> Note {
    Note {
        text: "Starting the model…".to_owned(),
        tone: NoteTone::Busy,
    }
}

fn paused_note() -> Note {
    Note {
        text: "Suggestions are paused. To resume them, select “Resume suggestions” in the TypeAlike menu."
            .to_owned(),
        tone: NoteTone::Plain,
    }
}

fn energy_saver_note() -> Note {
    Note {
        text: "Suggestions are off while the computer saves energy. To use them now, turn off “Stop in energy saver”.".to_owned(),
        tone: NoteTone::Plain,
    }
}

fn idle_note() -> Note {
    Note {
        text: "Suggestions stopped to free memory, because you did not type or click for some time. They start again when you type in a text field.".to_owned(),
        tone: NoteTone::Plain,
    }
}

fn game_note() -> Note {
    Note {
        text:
            "Suggestions stopped to free memory for a game. They start again when you type in a text field."
                .to_owned(),
        tone: NoteTone::Plain,
    }
}

fn full_screen_note() -> Note {
    Note {
        text: "Suggestions stopped to free memory for an app in full screen. They start again when you type in a text field.".to_owned(),
        tone: NoteTone::Plain,
    }
}

fn gpu_memory_note() -> Note {
    Note {
        text: "Suggestions stopped to free memory of the graphics card for other apps. They start again when the apps use less memory and you type in a text field.".to_owned(),
        tone: NoteTone::Plain,
    }
}

fn titles(titles: &[&str]) -> Vec<String> {
    titles.iter().map(|title| (*title).to_owned()).collect()
}

fn ready_model(file: &ModelFile) -> SuggestionModelState {
    let mut model = SuggestionModelState::new();
    model.select_model(file.clone());
    model.on_event(InferenceEvent::Loaded {
        file: file.clone(),
        result: Ok(()),
    });
    model
}

fn model_menu(model: &SuggestionModelState, installed: &[ModelFile]) -> Picker {
    model.model_picker(
        installed,
        ControlId::new("suggestion-model"),
        String::new(),
        &english(),
    )
}

#[test]
fn downloaded_models_follow_a_placeholder_until_one_is_selected() {
    let model = SuggestionModelState::new();

    let menu = model_menu(&model, &[model_file("first.gguf"), model_file("second.gguf")]);
    assert_eq!(
        (menu.choices, menu.selected, menu.is_enabled, menu.note),
        (titles(&["Select a model", "first", "second"]), 0, true, None,)
    );
}

#[test]
fn selecting_a_model_loads_it() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();

    let request = model.select_model(file.clone());

    assert_eq!(
        request,
        Some(InferenceRequest::Load {
            file,
            backend: Backend::Cpu
        })
    );
}

#[test]
fn state_with_a_backend_loads_models_on_it() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::with_backend(Backend::Vulkan);

    let request = model.select_model(file.clone());

    assert_eq!(
        request,
        Some(InferenceRequest::Load {
            file,
            backend: Backend::Vulkan,
        })
    );
}

#[test]
fn changing_the_backend_loads_the_selected_model_again() {
    let file = model_file("a.gguf");
    let mut model = ready_model(&file);

    let request = model.change_backend(Backend::Cuda);

    assert_eq!(
        (request, model_menu(&model, std::slice::from_ref(&file)).note),
        (
            Some(InferenceRequest::Load {
                file,
                backend: Backend::Cuda,
            }),
            Some(loading_note()),
        )
    );
}

#[test]
fn changing_the_backend_loads_a_failed_model_again() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::with_backend(Backend::Vulkan);
    model.select_model(file.clone());
    model.on_event(InferenceEvent::Loaded {
        file: file.clone(),
        result: Err(InferenceError::ModelTooLarge),
    });

    let request = model.change_backend(Backend::Cpu);

    assert_eq!(
        request,
        Some(InferenceRequest::Load {
            file,
            backend: Backend::Cpu,
        })
    );
}

#[test]
fn changing_the_backend_without_a_model_loads_nothing() {
    let mut model = SuggestionModelState::new();

    let request = model.change_backend(Backend::Vulkan);

    assert_eq!(request, None);
}

#[test]
fn models_selected_after_a_backend_change_load_on_it() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();
    model.change_backend(Backend::Vulkan);

    let request = model.select_model(file.clone());

    assert_eq!(
        request,
        Some(InferenceRequest::Load {
            file,
            backend: Backend::Vulkan,
        })
    );
}

#[test]
fn state_is_loading_while_a_model_loads() {
    let mut model = SuggestionModelState::new();
    model.select_model(model_file("a.gguf"));

    assert!(model.is_loading());
}

#[test]
fn loaded_model_is_not_loading() {
    let model = ready_model(&model_file("a.gguf"));

    assert!(!model.is_loading());
}

#[test]
fn loading_model_shows_status_and_locks_the_menu() {
    let second = model_file("second.gguf");
    let mut model = SuggestionModelState::new();
    model.select_model(second.clone());

    let menu = model_menu(&model, &[model_file("first.gguf"), second]);
    assert_eq!(
        (menu.choices, menu.selected, menu.is_enabled, menu.note),
        (titles(&["first", "second"]), 1, false, Some(loading_note()),)
    );
}

#[test]
fn loaded_model_enables_the_menu_without_a_note() {
    let file = model_file("a.gguf");
    let model = ready_model(&file);

    let menu = model_menu(&model, &[file]);
    assert_eq!((menu.is_enabled, menu.note), (true, None));
}

#[test]
fn failed_load_tells_why() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();
    model.select_model(file.clone());
    model.on_event(InferenceEvent::Loaded {
        file: file.clone(),
        result: Err(InferenceError::ModelInvalid),
    });

    let menu = model_menu(&model, &[file]);
    assert_eq!(
        (menu.is_enabled, menu.note),
        (
            true,
            Some(Note {
                text: "TypeAlike cannot use this model. The file can be damaged, or of a type that TypeAlike does not support. Download it again, or select another model.".to_owned(),
                tone: NoteTone::Error,
            }),
        )
    );
}

#[test]
fn failed_model_can_be_selected_again() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();
    model.select_model(file.clone());
    model.on_event(InferenceEvent::Loaded {
        file: file.clone(),
        result: Err(InferenceError::ModelMissing),
    });

    let request = model.select_model(file.clone());

    assert_eq!(
        request,
        Some(InferenceRequest::Load {
            file,
            backend: Backend::Cpu
        })
    );
}

#[test]
fn load_result_of_another_file_is_ignored() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();
    model.select_model(file.clone());

    model.on_event(InferenceEvent::Loaded {
        file: model_file("b.gguf"),
        result: Ok(()),
    });

    assert_eq!(model_menu(&model, &[file]).note, Some(loading_note()));
}

#[test]
fn selecting_the_loaded_model_again_does_nothing() {
    let file = model_file("a.gguf");
    let mut model = ready_model(&file);

    let request = model.select_model(file);

    assert_eq!(request, None);
}

#[test]
fn selecting_while_a_model_loads_does_nothing() {
    let mut model = SuggestionModelState::new();
    model.select_model(model_file("a.gguf"));

    let request = model.select_model(model_file("b.gguf"));

    assert_eq!(request, None);
}

#[test]
fn selecting_another_loaded_model_loads_it() {
    let other = model_file("b.gguf");
    let mut model = ready_model(&model_file("a.gguf"));

    let request = model.select_model(other.clone());

    assert_eq!(
        request,
        Some(InferenceRequest::Load {
            file: other,
            backend: Backend::Cpu,
        })
    );
}

#[test]
fn unloading_the_loaded_model_asks_the_runner_to_unload_it() {
    let mut model = ready_model(&model_file("a.gguf"));

    let request = model.unload_model(StopReason::Paused);

    assert_eq!(request, Some(InferenceRequest::Unload));
}

#[test]
fn unloading_without_a_model_does_nothing() {
    let mut model = SuggestionModelState::new();

    let request = model.unload_model(StopReason::Paused);

    assert_eq!(request, None);
}

#[test]
fn unloaded_model_stays_selected_and_tells_that_suggestions_are_paused() {
    let file = model_file("a.gguf");
    let mut model = ready_model(&file);

    model.unload_model(StopReason::Paused);

    let menu = model_menu(&model, std::slice::from_ref(&file));
    assert_eq!(
        (model.loaded_model(), menu.selected, menu.note),
        (None, 0, Some(paused_note()))
    );
}

#[test]
fn unloading_an_unloaded_model_sends_no_request() {
    let mut model = ready_model(&model_file("a.gguf"));
    model.unload_model(StopReason::Paused);

    let request = model.unload_model(StopReason::EnergySaver);

    assert_eq!(request, None);
}

#[test]
fn unloaded_model_tells_why_it_is_unloaded() {
    let file = model_file("a.gguf");
    let reasons = [
        StopReason::Paused,
        StopReason::EnergySaver,
        StopReason::Game,
        StopReason::FullScreen,
        StopReason::GpuMemory,
        StopReason::Idle,
    ];

    let notes = reasons.map(|reason| {
        let mut model = ready_model(&file);
        model.unload_model(reason);
        model_menu(&model, std::slice::from_ref(&file)).note
    });

    assert_eq!(
        notes,
        [
            paused_note(),
            energy_saver_note(),
            game_note(),
            full_screen_note(),
            gpu_memory_note(),
            idle_note()
        ]
        .map(Some)
    );
}

#[test]
fn second_unload_tells_its_own_reason() {
    let file = model_file("a.gguf");
    let mut model = ready_model(&file);
    model.unload_model(StopReason::Idle);

    model.unload_model(StopReason::Paused);

    assert_eq!(
        model_menu(&model, std::slice::from_ref(&file)).note,
        Some(paused_note())
    );
}

#[test]
fn model_selected_without_a_load_shows_as_unloaded() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();

    model.select_unloaded_model(file.clone(), StopReason::EnergySaver);

    let menu = model_menu(&model, std::slice::from_ref(&file));
    assert_eq!(
        (model.loaded_model(), menu.selected, menu.note),
        (None, 0, Some(energy_saver_note()))
    );
}

#[test]
fn selecting_without_a_load_keeps_the_selected_model() {
    let file = model_file("a.gguf");
    let mut model = ready_model(&file);

    model.select_unloaded_model(model_file("b.gguf"), StopReason::EnergySaver);

    assert_eq!(model.loaded_model(), Some(&file));
}

#[test]
fn selecting_the_unloaded_model_loads_it_again() {
    let file = model_file("a.gguf");
    let mut model = ready_model(&file);
    model.unload_model(StopReason::Paused);

    let request = model.select_model(file.clone());

    assert_eq!(
        request,
        Some(InferenceRequest::Load {
            file,
            backend: Backend::Cpu
        })
    );
}

#[test]
fn load_that_ends_after_an_unload_is_ignored() {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();
    model.select_model(file.clone());
    model.unload_model(StopReason::Paused);

    model.on_event(InferenceEvent::Loaded { file, result: Ok(()) });

    assert_eq!(model.loaded_model(), None);
}

#[test]
fn changing_the_backend_does_not_load_an_unloaded_model() {
    let mut model = ready_model(&model_file("a.gguf"));
    model.unload_model(StopReason::Paused);

    let request = model.change_backend(Backend::Vulkan);

    assert_eq!(request, None);
}

#[test]
fn deleted_model_is_no_longer_selected() {
    let model = ready_model(&model_file("a.gguf"));

    let menu = model_menu(&model, &[model_file("b.gguf")]);
    assert_eq!(
        (menu.choices, menu.selected),
        (titles(&["Select a model", "b"]), 0)
    );
}

fn load_failure_text(error: InferenceError) -> Option<String> {
    let file = model_file("a.gguf");
    let mut model = SuggestionModelState::new();
    model.select_model(file.clone());
    model.on_event(InferenceEvent::Loaded {
        file: file.clone(),
        result: Err(error),
    });
    model_menu(&model, &[file]).note.map(|note| note.text)
}

#[test]
fn every_error_has_its_own_message() {
    let errors = [
        InferenceError::ModelMissing,
        InferenceError::ModelInvalid,
        InferenceError::ModelTooLarge,
        InferenceError::BackendUnavailable,
        InferenceError::NoModel,
        InferenceError::PromptTooLong,
        InferenceError::Failed,
        InferenceError::Superseded,
    ];

    let messages = errors.map(load_failure_text);

    assert_eq!(
        messages,
        [
            Some("TypeAlike cannot find the model file. Download the model again.".to_owned()),
            Some("TypeAlike cannot use this model. The file can be damaged, or of a type that TypeAlike does not support. Download it again, or select another model.".to_owned()),
            Some("The model does not fit in the free memory of the graphics card. Select a smaller model.".to_owned()),
            Some("TypeAlike cannot run the model on this graphics card. In “Run the model on”, select another choice.".to_owned()),
            Some("Select a model first.".to_owned()),
            Some("The text is too long for this model. Use shorter text.".to_owned()),
            Some("TypeAlike could not write a suggestion. Try again.".to_owned()),
            Some("TypeAlike stopped this suggestion to write a newer one.".to_owned()),
        ]
    );
}

#[test]
fn every_error_message_follows_the_writing_rules() {
    let errors = [
        InferenceError::ModelMissing,
        InferenceError::ModelInvalid,
        InferenceError::ModelTooLarge,
        InferenceError::BackendUnavailable,
        InferenceError::NoModel,
        InferenceError::PromptTooLong,
        InferenceError::Failed,
        InferenceError::Superseded,
    ];

    let messages: Vec<UiText> = errors
        .into_iter()
        .filter_map(load_failure_text)
        .map(UiText::prose)
        .collect();

    assert_eq!(writing_rule_breaks(&messages), Vec::<String>::new());
}

#[test]
fn menu_without_downloads_asks_for_one() {
    let model = SuggestionModelState::new();

    let menu = model_menu(&model, &[]);

    assert_eq!(
        menu,
        Picker {
            id: ControlId::new("suggestion-model"),
            icon: RowIcon::Robot,
            label: "Suggestion model".to_owned(),
            description: String::new(),
            choices: titles(&["No downloaded models"]),
            choice_text: ChoiceText::Name,
            selected: 0,
            is_enabled: false,
            note: Some(Note {
                text: "TypeAlike needs a model to write suggestions. Download the recommended model below."
                    .to_owned(),
                tone: NoteTone::Plain,
            }),
        }
    );
}

#[test]
fn menu_entry_gives_its_model_and_the_placeholder_gives_none() {
    let file = model_file("a.gguf");
    let model = SuggestionModelState::new();

    let picked = [0, 1].map(|index| model.model_at(std::slice::from_ref(&file), index));

    assert_eq!(picked, [None, Some(file)]);
}
