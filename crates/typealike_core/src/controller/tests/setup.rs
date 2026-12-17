//! Tests of the setup window: when it shows, how it ends, and the reset of the settings that
//! opens it again.

use std::time::Duration;

use super::first_run::finish_download;
use super::harness::{Call, Harness, first_start_settings, loaded, model_file};
use crate::app::TrayCommand;
use crate::controller::{Delivery, FIRST_UPDATE_CHECK_DELAY, Timer};
use crate::desktop::{Permission, PermissionState};
use crate::hub::{HubRequest, ModelFile};
use crate::inference::{Backend, InferenceError, InferenceEvent, InferenceRequest};
use crate::key::{Key, Press};
use crate::localization::UiLanguage;
use crate::settings::{HistoryAccess, Settings, Setup, WriterNotes};
use crate::settings_window::general::UI_LANGUAGE;
use crate::settings_window::personalization::HISTORY;
use crate::settings_window::view::{Accessory, ControlId, Item, Permille, Row, SettingsInput};
use crate::setup::{DownloadLine, DownloadState, Opening, ReadyState, SetupStep};

const NEXT: &str = "setup-next";
const RESET: &str = "reset-settings";
const PRACTICE: &str = "setup-practice";

fn needed() -> Settings {
    Settings {
        setup: Setup::Needed,
        ..Settings::default()
    }
}

fn shown_step(harness: &mut Harness) -> Option<SetupStep> {
    harness.last_setup().map(|view| view.step)
}

/// Opens the setup, goes to the model step and presses the download button of the recommended
/// model. Returns the file that downloads.
fn download_in_the_setup(harness: &mut Harness) -> ModelFile {
    harness.controller.on_launch(&mut harness.shell);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    let view = harness.last_setup().expect("the model step shows");
    let download = view
        .sections
        .iter()
        .flat_map(|section| &section.rows)
        .find_map(|row| match row {
            Row::Item(Item {
                accessory: Accessory::Download(button),
                ..
            }) => Some(button.id.clone()),
            _ => None,
        })
        .expect("the model step offers the download of the recommended model");
    harness
        .controller
        .on_settings_input(&SettingsInput::Pressed(download), &mut harness.shell);
    harness
        .hub_requests()
        .into_iter()
        .rev()
        .find_map(|request| match request {
            HubRequest::Download { file } => Some(file),
            _ => None,
        })
        .expect("the button starts the download")
}

#[test]
fn launch_shows_the_setup_until_the_user_finishes_it() {
    let mut harness = Harness::new(needed());

    harness.controller.on_launch(&mut harness.shell);

    assert_eq!(shown_step(&mut harness), Some(SetupStep::Welcome));
}

#[test]
fn launch_after_the_setup_only_starts_the_update_check_and_idle_timers() {
    let mut harness = Harness::new(Settings::default());
    harness.take_calls();

    harness.controller.on_launch(&mut harness.shell);

    assert_eq!(
        harness.take_calls(),
        [
            Call::StartTimer(Timer::UpdateCheck, FIRST_UPDATE_CHECK_DELAY),
            Call::StartTimer(Timer::Idle, Duration::from_mins(30)),
        ]
    );
}

#[test]
fn settings_of_the_tray_open_the_setup_until_the_user_finishes_it() {
    let mut harness = Harness::new(needed());

    harness
        .controller
        .on_tray_command(TrayCommand::OpenSettings, &mut harness.shell);

    let calls = harness.take_calls();
    assert_eq!(
        (
            calls.iter().any(|call| matches!(call, Call::ShowSetup(_))),
            calls.iter().any(|call| matches!(call, Call::ShowSettings(..)))
        ),
        (true, false)
    );
}

#[test]
fn missing_permission_opens_the_setup_until_the_user_finishes_it() {
    let mut harness = Harness::new(needed());

    harness.controller.on_missing_permission(&mut harness.shell);

    assert_eq!(shown_step(&mut harness), Some(SetupStep::Welcome));
}

fn missing_accessibility() -> Harness {
    let mut harness = Harness::new(Settings::default());
    harness.shell.permissions = vec![(Permission::Accessibility, PermissionState::Missing)];
    harness
}

#[test]
fn missing_permission_after_the_setup_shows_only_the_permission_step() {
    let mut harness = missing_accessibility();

    harness.controller.on_missing_permission(&mut harness.shell);

    let calls = harness.take_calls();
    let shown = calls.iter().find_map(|call| match call {
        Call::ShowSetup(view) => Some((view.step, view.progress.is_none())),
        _ => None,
    });
    assert_eq!(
        (
            shown,
            calls.iter().any(|call| matches!(call, Call::ShowSettings(..)))
        ),
        (Some((SetupStep::Permission, true)), false)
    );
}

#[test]
fn given_permission_turns_on_done() {
    let mut harness = missing_accessibility();
    harness.controller.on_missing_permission(&mut harness.shell);
    harness.shell.permissions[0].1 = PermissionState::Granted;

    harness.controller.on_permission_change(&mut harness.shell);

    let done = harness.last_setup().map(|view| view.next.is_enabled);
    assert_eq!(done, Some(true));
}

#[test]
fn done_closes_the_setup_and_changes_no_setting() {
    let mut harness = missing_accessibility();
    harness.controller.on_missing_permission(&mut harness.shell);
    harness.shell.permissions[0].1 = PermissionState::Granted;

    harness.press_button(NEXT);

    assert_eq!(
        (harness.take_calls().contains(&Call::CloseSetup), harness.saved()),
        (true, Vec::new())
    );
}

#[test]
fn done_does_nothing_while_accessibility_is_missing() {
    let mut harness = missing_accessibility();
    harness.controller.on_missing_permission(&mut harness.shell);
    harness.take_calls();

    harness.press_button(NEXT);

    assert_eq!(
        harness.last_setup().map(|view| view.step),
        Some(SetupStep::Permission)
    );
}

#[test]
fn next_shows_the_next_step() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);

    harness.press_button(NEXT);

    assert_eq!(shown_step(&mut harness), Some(SetupStep::Sources));
}

#[test]
fn closed_setup_starts_again_at_its_first_step() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);
    harness.press_button(NEXT);

    harness.controller.on_setup_closed();
    harness.controller.on_launch(&mut harness.shell);

    assert_eq!(shown_step(&mut harness), Some(SetupStep::Welcome));
}

#[test]
fn closed_setup_stays_needed() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);

    harness.controller.on_setup_closed();

    assert_eq!(harness.saved(), Vec::new());
}

#[test]
fn switch_of_the_setup_changes_its_setting_and_shows_it() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);

    harness.toggle(HISTORY, false);

    let history = harness.saved().last().map(|saved| saved.personalization.history);
    assert_eq!(
        (history, harness.last_setup().is_some()),
        (Some(HistoryAccess::Off), true)
    );
}

#[test]
fn picked_language_shows_the_setup_in_it() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);

    harness.pick(UI_LANGUAGE, 3);

    let setup = harness.last_setup();
    assert_eq!(
        setup.map(|view| (view.step, view.language)),
        Some((SetupStep::Welcome, UiLanguage::Spanish))
    );
}

#[test]
fn language_change_starts_the_practice_again() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);
    let start = harness.last_setup().and_then(|view| view.practice);
    let tab = SettingsInput::KeyPressed {
        id: ControlId::new(PRACTICE),
        key: Key::Tab,
        press: Press::First,
    };
    harness.controller.on_settings_input(&tab, &mut harness.shell);
    let english = harness
        .last_setup()
        .and_then(|view| view.language_menu)
        .and_then(|menu| menu.choices.iter().position(|choice| choice == "English"))
        .expect("the language menu offers English");

    harness.pick(UI_LANGUAGE, english + 1);
    harness.pick(UI_LANGUAGE, english);

    let practice = harness.last_setup().and_then(|view| view.practice);
    assert_eq!(practice, start);
}

#[test]
fn reset_shows_the_setup_in_the_language_of_the_system() {
    let mut harness = Harness::with_ui_language(
        Settings {
            ui_language: Some(UiLanguage::Spanish),
            ..Settings::default()
        },
        UiLanguage::English,
    );
    harness.press_button(RESET);

    harness.press_button(RESET);

    let setup = harness.last_setup();
    assert_eq!(setup.map(|view| view.language), Some(UiLanguage::English));
}

#[test]
fn finish_closes_the_setup_and_keeps_it_finished() {
    let mut harness = Harness::new(needed());
    harness.install(model_file());
    harness.controller.on_launch(&mut harness.shell);

    let steps = [(); 6].map(|()| {
        harness.press_button(NEXT);
        shown_step(&mut harness)
    });
    harness.press_button(NEXT);

    let calls = harness.take_calls();
    assert_eq!(
        (
            steps,
            calls.contains(&Call::CloseSetup),
            harness.saved().last().map(|saved| saved.setup)
        ),
        (
            [
                Some(SetupStep::Sources),
                Some(SetupStep::Model),
                Some(SetupStep::Languages),
                Some(SetupStep::About),
                Some(SetupStep::Suggestions),
                Some(SetupStep::Ready)
            ],
            true,
            Some(Setup::Finished)
        )
    );
}

#[test]
fn first_press_of_reset_changes_no_setting() {
    let mut harness = Harness::new(Settings::default());

    harness.press_button(RESET);

    assert_eq!(harness.saved(), Vec::new());
}

#[test]
fn second_press_of_reset_gives_the_first_start_settings_and_opens_the_setup() {
    let mut harness = Harness::new(Settings {
        suggestion_model: Some(model_file()),
        writer_notes: WriterNotes("I am a nurse.".to_owned()),
        ..Settings::default()
    });
    harness.answer(loaded());
    harness.press_button(RESET);

    harness.press_button(RESET);

    let expected = Settings {
        suggestion_model: Some(model_file()),
        ..first_start_settings()
    };
    assert_eq!(
        (harness.saved().first().cloned(), shown_step(&mut harness)),
        (Some(expected), Some(SetupStep::Welcome))
    );
}

#[test]
fn other_input_cancels_the_first_press_of_reset() {
    let mut harness = Harness::new(Settings::default());
    harness.press_button(RESET);
    harness.toggle(HISTORY, false);

    harness.press_button(RESET);

    assert_eq!(
        harness.saved().last().map(|saved| saved.setup),
        Some(Setup::Finished)
    );
}

#[test]
fn failed_read_of_the_graphics_card_warns_on_the_general_page() {
    let mut harness = Harness::new(Settings {
        backend: Backend::Vulkan,
        ..Settings::default()
    });
    let event = InferenceEvent::GpuMemory {
        backend: Backend::Vulkan,
        result: Err(InferenceError::BackendUnavailable),
    };

    harness
        .controller
        .on_delivery(Delivery::Recommendation(event), &mut harness.shell);

    let view = harness.shown_settings();
    let has_warning = view.pages[0].sections[0]
        .rows
        .iter()
        .any(|row| matches!(row, Row::Note(note) if note.text.starts_with("TypeAlike cannot read the memory of the graphics card")));
    assert!(has_warning);
}

#[test]
fn search_of_the_setup_searches_hugging_face() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    harness.press_button("setup-other-models");

    let search = SettingsInput::Submitted {
        id: ControlId::new("models-search"),
        text: "qwen".to_owned(),
    };
    harness.controller.on_settings_input(&search, &mut harness.shell);

    assert!(harness.hub_requests().contains(&HubRequest::Search {
        query: "qwen".to_owned()
    }));
}

#[test]
fn first_opening_of_the_setup_in_a_run_plays_the_intro() {
    let mut harness = Harness::new(needed());

    harness.controller.on_launch(&mut harness.shell);

    assert_eq!(
        harness.last_setup().map(|view| view.opening),
        Some(Opening::Intro)
    );
}

#[test]
fn setup_that_opens_again_in_the_same_run_skips_the_intro() {
    let mut harness = Harness::new(needed());
    harness.controller.on_launch(&mut harness.shell);
    harness.controller.on_setup_closed();

    harness
        .controller
        .on_tray_command(TrayCommand::OpenSettings, &mut harness.shell);

    assert_eq!(
        harness.last_setup().map(|view| view.opening),
        Some(Opening::Plain)
    );
}

#[test]
fn launch_without_accessibility_keeps_the_intro_of_the_first_opening() {
    let mut harness = Harness::new(needed());
    harness.shell.permissions = vec![(Permission::Accessibility, PermissionState::Missing)];
    harness.controller.on_launch(&mut harness.shell);

    harness.controller.on_missing_permission(&mut harness.shell);

    assert_eq!(
        harness.last_setup().map(|view| (view.step, view.opening)),
        Some((SetupStep::Welcome, Opening::Intro))
    );
}

#[test]
fn closed_setup_keeps_the_model_download() {
    let mut harness = Harness::new(needed());
    download_in_the_setup(&mut harness);
    harness.controller.on_setup_closed();

    harness
        .controller
        .on_tray_command(TrayCommand::OpenSettings, &mut harness.shell);

    assert_eq!(
        harness
            .last_setup()
            .and_then(|view| view.download)
            .map(|line| line.state),
        Some(DownloadState::Running(Permille(0)))
    );
}

#[test]
fn finish_during_a_download_selects_the_model_when_the_download_ends() {
    let mut harness = Harness::new(needed());
    let file = download_in_the_setup(&mut harness);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    harness.press_button(NEXT);

    finish_download(&mut harness, file.clone());

    assert_eq!(
        (
            harness.saved().last().map(|saved| saved.setup),
            harness.last_request()
        ),
        (
            Some(Setup::Finished),
            Some(InferenceRequest::Load {
                file,
                backend: Backend::Cpu
            })
        )
    );
}

#[test]
fn idle_timeout_during_the_first_download_sends_no_model_request() {
    let mut harness = Harness::new(needed());
    download_in_the_setup(&mut harness);

    harness.run_out_idle_timeout();

    assert_eq!(harness.requests(), []);
}

#[test]
fn first_download_after_the_idle_timeout_loads_the_model() {
    let mut harness = Harness::new(needed());
    let file = download_in_the_setup(&mut harness);
    harness.run_out_idle_timeout();

    finish_download(&mut harness, file.clone());

    assert_eq!(
        harness.last_request(),
        Some(InferenceRequest::Load {
            file,
            backend: Backend::Cpu
        })
    );
}

#[test]
fn first_download_starts_the_idle_timer_again() {
    let mut harness = Harness::new(needed());
    let file = download_in_the_setup(&mut harness);
    harness.run_out_idle_timeout();
    harness.take_calls();

    finish_download(&mut harness, file);

    assert!(
        harness
            .take_calls()
            .contains(&Call::StartTimer(Timer::Idle, Duration::from_mins(30)))
    );
}

#[test]
fn ready_step_turns_ready_when_the_first_download_ends() {
    let mut harness = Harness::new(needed());
    let file = download_in_the_setup(&mut harness);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    harness.press_button(NEXT);
    let before = harness.last_setup().map(|view| (view.step, view.ready));

    finish_download(&mut harness, file);

    assert_eq!(
        (before, harness.last_setup().map(|view| (view.step, view.ready))),
        (
            Some((SetupStep::Ready, Some(ReadyState::Downloading))),
            Some((SetupStep::Ready, Some(ReadyState::Ready)))
        )
    );
}

#[test]
fn first_finished_download_tells_the_setup_that_the_model_is_ready() {
    let mut harness = Harness::new(needed());
    let file = download_in_the_setup(&mut harness);
    harness.press_button(NEXT);

    finish_download(&mut harness, file);

    assert_eq!(
        harness.last_setup().and_then(|view| view.download),
        Some(DownloadLine {
            state: DownloadState::Finished,
            text: "The model is ready.".to_owned(),
        })
    );
}
