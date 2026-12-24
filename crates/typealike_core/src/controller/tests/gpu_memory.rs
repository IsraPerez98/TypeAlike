//! Tests of the stop while other apps need the memory of the graphics card.

use super::harness::{Call, Harness, loaded, model_file, suggestion_settings};
use crate::app::{GpuMemoryState, LOW_GPU_MEMORY_READS};
use crate::desktop::GpuMemory;
use crate::hub::ByteSize;
use crate::inference::{Backend, InferenceRequest};
use crate::key::Key;
use crate::settings::{EnergySavingSettings, GpuMemoryRule, Settings};
use crate::settings_window::energy_saving::GPU_MEMORY;
use crate::settings_window::general::BACKEND;
use crate::test_support::{UiText, writing_rule_breaks};

const MEBIBYTE: u64 = 1024 * 1024;
const BUDGET: u64 = 15_000 * MEBIBYTE;
/// The memory that TypeAlike uses with the model in memory.
const WITH_MODEL: u64 = 4_200 * MEBIBYTE;
/// The memory that TypeAlike keeps after an unload: the context of the GPU driver.
const WITHOUT_MODEL: u64 = 200 * MEBIBYTE;
/// The memory that TypeAlike uses while the model loads.
const PART_OF_THE_MODEL: u64 = 2_000 * MEBIBYTE;
const ROOM: u64 = 3_000 * MEBIBYTE;
const LOW: u64 = 100 * MEBIBYTE;
/// Free memory for the model and the margin of the fit check.
const ROOM_FOR_THE_MODEL: u64 = 5_100 * MEBIBYTE;

fn read(free: u64, own: u64) -> GpuMemory {
    GpuMemory {
        budget: ByteSize(BUDGET),
        used: ByteSize(BUDGET - free),
        own: ByteSize(own),
    }
}

fn graphics_card_settings() -> Settings {
    Settings {
        backend: Backend::Vulkan,
        ..suggestion_settings()
    }
}

fn settings_keeping_suggestions_on_a_full_card() -> Settings {
    Settings {
        energy_saving: EnergySavingSettings {
            gpu_memory: GpuMemoryRule::KeepSuggestions,
            ..EnergySavingSettings::default()
        },
        ..graphics_card_settings()
    }
}

fn load_request(backend: Backend) -> InferenceRequest {
    InferenceRequest::Load {
        file: model_file(),
        backend,
    }
}

fn is_complete(request: &InferenceRequest) -> bool {
    matches!(request, InferenceRequest::Complete { .. })
}

/// A harness whose model is in memory, after a read with room.
fn loaded_harness(settings: Settings) -> Harness {
    let mut harness = Harness::new(settings);
    harness.answer(loaded());
    harness.read_gpu_memory(read(ROOM, WITH_MODEL));
    harness
}

fn read_low_memory(harness: &mut Harness, reads: u32) {
    for _ in 0..reads {
        harness.read_gpu_memory(read(LOW, WITH_MODEL));
    }
}

/// A harness whose card became full and whose model unloaded.
fn harness_on_a_full_card() -> Harness {
    let mut harness = loaded_harness(graphics_card_settings());
    harness.focus_empty_field();
    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);
    harness
}

/// A harness whose card has room for the model again after a stop.
fn harness_after_a_full_card() -> Harness {
    let mut harness = harness_on_a_full_card();
    harness.read_gpu_memory(read(ROOM_FOR_THE_MODEL, WITHOUT_MODEL));
    harness
}

#[test]
fn full_card_unloads_the_suggestion_model() {
    let harness = harness_on_a_full_card();

    assert_eq!(harness.last_request(), Some(InferenceRequest::Unload));
}

#[test]
fn fewer_low_reads_keep_the_suggestion_model() {
    let mut harness = loaded_harness(graphics_card_settings());

    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS - 1);

    assert_eq!(harness.requests(), [load_request(Backend::Vulkan)]);
}

#[test]
fn full_card_keeps_the_model_when_the_switch_is_off() {
    let mut harness = loaded_harness(settings_keeping_suggestions_on_a_full_card());

    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);

    assert_eq!(harness.requests(), [load_request(Backend::Vulkan)]);
}

#[test]
fn full_card_on_the_cpu_changes_nothing() {
    let mut harness = loaded_harness(suggestion_settings());

    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);

    assert_eq!(harness.requests(), [load_request(Backend::Cpu)]);
}

#[test]
fn reads_while_the_model_loads_change_nothing() {
    let mut harness = harness_after_a_full_card();
    harness.press(Key::Char('B'));
    let earlier = harness.requests().len();

    for _ in 0..LOW_GPU_MEMORY_READS {
        harness.read_gpu_memory(read(LOW, PART_OF_THE_MODEL));
    }

    assert_eq!(harness.requests().split_off(earlier), []);
}

#[test]
fn full_card_hides_the_ghost_text() {
    let mut harness = loaded_harness(graphics_card_settings());
    harness.show("est");

    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);

    assert!(harness.take_calls().contains(&Call::HideGhost));
}

#[test]
fn full_card_shows_the_stop_in_the_tray() {
    let mut harness = loaded_harness(graphics_card_settings());

    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);

    let tray = harness.controller.tray_view();
    assert_eq!(
        (
            tray.tooltip.as_str(),
            harness.take_calls().contains(&Call::RenderTray(tray.clone()))
        ),
        ("TypeAlike (off while the graphics card is full)", true)
    );
}

#[test]
fn key_on_a_full_card_asks_for_no_suggestion() {
    let mut harness = harness_on_a_full_card();
    let earlier = harness.requests().len();

    harness.press(Key::Char('B'));

    assert_eq!(harness.requests().split_off(earlier), []);
}

#[test]
fn card_without_room_for_the_model_and_its_margin_stays_full() {
    let mut harness = harness_on_a_full_card();
    harness.read_gpu_memory(read(ROOM_FOR_THE_MODEL - 200 * MEBIBYTE, WITHOUT_MODEL));
    let earlier = harness.requests().len();

    harness.press(Key::Char('B'));

    assert_eq!(harness.requests().split_off(earlier), []);
}

#[test]
fn card_with_room_again_shows_no_stop_in_the_tray() {
    let harness = harness_after_a_full_card();

    assert_eq!(harness.controller.tray_view().tooltip, "TypeAlike");
}

#[test]
fn card_with_room_again_keeps_the_model_unloaded() {
    let harness = harness_after_a_full_card();

    assert_eq!(harness.last_request(), Some(InferenceRequest::Unload));
}

#[test]
fn settled_input_after_a_full_card_keeps_the_model_unloaded() {
    let mut harness = harness_after_a_full_card();
    let earlier = harness.requests().len();

    harness.settle_input();

    assert_eq!(harness.requests().split_off(earlier), []);
}

#[test]
fn key_after_a_full_card_loads_the_model_before_its_request() {
    let mut harness = harness_after_a_full_card();
    let earlier = harness.requests().len();

    harness.press(Key::Char('B'));

    let requests = harness.requests().split_off(earlier);
    assert_eq!(
        (
            requests.first(),
            requests.get(1).is_some_and(is_complete),
            requests.len()
        ),
        (Some(&load_request(Backend::Vulkan)), true, 2)
    );
}

#[test]
fn low_reads_after_a_new_load_keep_the_model_until_a_read_with_room() {
    let mut harness = harness_on_a_full_card();
    harness.toggle(GPU_MEMORY, false);
    harness.answer(loaded());
    let earlier = harness.requests().len();

    harness.toggle(GPU_MEMORY, true);
    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);

    assert_eq!(harness.requests().split_off(earlier), []);
}

#[test]
fn turning_off_the_switch_on_a_full_card_loads_the_model() {
    let mut harness = harness_on_a_full_card();

    harness.toggle(GPU_MEMORY, false);

    assert_eq!(harness.last_request(), Some(load_request(Backend::Vulkan)));
}

#[test]
fn turning_on_the_switch_on_a_full_card_unloads_the_model() {
    let mut harness = loaded_harness(settings_keeping_suggestions_on_a_full_card());
    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);

    harness.toggle(GPU_MEMORY, true);

    assert_eq!(harness.last_request(), Some(InferenceRequest::Unload));
}

#[test]
fn gpu_memory_switch_is_saved() {
    let mut harness = Harness::new(graphics_card_settings());

    harness.toggle(GPU_MEMORY, false);

    assert_eq!(
        harness
            .saved()
            .pop()
            .map(|settings| settings.energy_saving.gpu_memory),
        Some(GpuMemoryRule::KeepSuggestions)
    );
}

#[test]
fn change_to_the_cpu_on_a_full_card_loads_the_model() {
    let mut harness = harness_on_a_full_card();

    harness.pick(BACKEND, 0);

    assert_eq!(
        (harness.last_request(), harness.controller.tray_view().tooltip),
        (Some(load_request(Backend::Cpu)), "TypeAlike".to_owned())
    );
}

#[test]
fn read_that_fills_the_card_gives_the_new_state() {
    let mut harness = loaded_harness(graphics_card_settings());
    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS - 1);

    let change = harness.read_gpu_memory(read(LOW, WITH_MODEL));

    assert_eq!(change, Some(GpuMemoryState::Full));
}

#[test]
fn read_that_keeps_the_state_gives_nothing() {
    let mut harness = loaded_harness(graphics_card_settings());

    let change = harness.read_gpu_memory(read(ROOM, WITH_MODEL));

    assert_eq!(change, None);
}

#[test]
fn settings_window_and_tray_on_a_full_card_follow_the_writing_rules() {
    let mut harness = loaded_harness(graphics_card_settings());
    harness.install(model_file());
    read_low_memory(&mut harness, LOW_GPU_MEMORY_READS);

    let mut texts = harness.shown_settings().texts();
    texts.push(UiText::prose(harness.controller.tray_view().tooltip));

    assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
}
