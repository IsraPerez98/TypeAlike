//! Tests of the note of why the answer of a completion with text shows no ghost text.

use super::caret_look::{FAR_CARET, OLD_CARET, harness_waiting_for_the_look, look_at};
use super::harness::{Call, Harness, completed, field_around, fixed};
use crate::controller::{CaretLook, CaretRead};
use crate::desktop::AfterCaret;
use crate::engine::{HidingRule, NoGhostReason};
use crate::inference::{InferenceError, InferenceEvent};
use crate::key::Key;
use crate::settings::Settings;

fn has_no_ghost_reason(calls: &[Call]) -> bool {
    calls.iter().any(|call| matches!(call, Call::NoGhost(_)))
}

#[test]
fn answer_with_text_of_a_replaced_request_gives_the_shell_its_reason() {
    let mut harness = Harness::new(Settings::default());
    harness.type_text("Be");
    harness.take_calls();

    harness.answer(completed("st"));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::NewerRequest))
    );
}

#[test]
fn answer_without_text_gives_the_shell_no_reason() {
    let answers = [
        completed(""),
        InferenceEvent::Completed(Err(InferenceError::Superseded)),
    ];

    let has_reason = answers.map(|answer| {
        let mut harness = Harness::new(Settings::default());
        harness.type_text("Be");
        harness.take_calls();
        harness.answer(answer);
        has_no_ghost_reason(&harness.take_calls())
    });

    assert_eq!(has_reason, [false, false]);
}

#[test]
fn answer_that_a_rule_hid_gives_the_shell_only_the_rule() {
    let mut harness = Harness::new(Settings::default());
    harness.press(Key::Char('B'));
    harness.take_calls();

    harness.answer(completed(" 😊"));

    let calls = harness.take_calls();
    assert_eq!(
        (
            calls.contains(&Call::HiddenSuggestion(HidingRule::NoWord)),
            has_no_ghost_reason(&calls)
        ),
        (true, false)
    );
}

#[test]
fn ghost_text_of_an_answer_that_a_key_hid_before_the_caret_settled_gives_the_shell_the_hide() {
    let mut harness = Harness::new(Settings::default());
    harness.press(Key::Char('B'));
    harness.answer(completed("est"));
    harness.take_calls();

    harness.press(Key::Char('x'));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::HiddenBeforeDraw))
    );
}

#[test]
fn answer_after_its_partial_ghost_text_showed_gives_the_shell_no_reason_at_the_next_key() {
    let mut harness = Harness::new(Settings::default());
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial("est regards".to_owned()));
    harness.settle_caret();
    harness.answer(completed("est regards"));
    harness.take_calls();

    harness.press(Key::Char('x'));

    assert!(!has_no_ghost_reason(&harness.take_calls()));
}

#[test]
fn ghost_text_of_an_answer_that_showed_gives_the_shell_no_reason_at_the_next_key() {
    let mut harness = Harness::new(Settings::default());
    harness.show("est");

    harness.press(Key::Char('x'));

    assert!(!has_no_ghost_reason(&harness.take_calls()));
}

#[test]
fn fix_of_an_answer_that_showed_gives_the_shell_no_reason_at_the_next_key() {
    let mut harness = Harness::new(Settings::default());
    harness.press(Key::Char('B'));
    harness.answer(fixed("B", "Be", "st regards"));
    harness.settle_caret();
    harness.take_calls();

    harness.press(Key::Char('x'));

    assert!(!has_no_ghost_reason(&harness.take_calls()));
}

#[test]
fn ghost_text_that_a_later_look_showed_gives_the_shell_no_reason_at_the_next_key() {
    let mut harness = harness_waiting_for_the_look("est");
    harness.answer_caret(&look_at(OLD_CARET));
    harness.take_calls();

    harness.press(Key::Char('x'));

    assert!(!has_no_ghost_reason(&harness.take_calls()));
}

#[test]
fn ghost_text_that_a_key_hid_before_the_later_look_gives_the_shell_the_hide() {
    let mut harness = harness_waiting_for_the_look("est");

    harness.press(Key::Char('x'));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::HiddenBeforeDraw))
    );
}

#[test]
fn ghost_text_of_a_caret_far_from_its_field_gives_the_shell_no_place_at_the_next_key() {
    let mut harness = harness_waiting_for_the_look("est");
    harness.answer_caret(&look_at(FAR_CARET));
    harness.take_calls();

    harness.press(Key::Char('x'));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::NoPlaceAtCaret))
    );
}

#[test]
fn ghost_text_of_a_caret_before_selected_text_gives_the_shell_no_place_at_the_next_key() {
    let mut harness = Harness::new(Settings::default());
    harness.shell.surroundings = field_around("Let's meet", "");
    harness.shell.caret_look = CaretLook::Now(CaretRead {
        after: AfterCaret::Selection,
        ..CaretRead::default()
    });
    harness.press(Key::Char(' '));
    harness.answer(completed("tomorrow"));
    harness.settle_caret();
    harness.take_calls();

    harness.press(Key::Char('x'));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::NoPlaceAtCaret))
    );
}

#[test]
fn no_place_at_one_look_gives_the_shell_no_reason_when_a_later_look_shows_the_ghost_text() {
    let mut harness = harness_waiting_for_the_look("est");
    harness.answer_caret(&CaretRead {
        after: AfterCaret::Selection,
        ..look_at(OLD_CARET)
    });
    harness.settle_caret();
    harness.answer_caret(&look_at(OLD_CARET));
    harness.take_calls();

    harness.press(Key::Char('x'));

    assert!(!has_no_ghost_reason(&harness.take_calls()));
}

#[test]
fn accepted_ghost_text_gives_the_shell_no_reason() {
    let mut harness = Harness::new(Settings::default());
    harness.show("est regards");

    harness.press(Key::Tab);
    harness.press(Key::Char('x'));

    assert!(!has_no_ghost_reason(&harness.take_calls()));
}

/// Presses a key whose request gives `part` as the first part of its completion, and shows that
/// part at the settled caret.
fn harness_with_drawn_part(part: &str) -> Harness {
    let mut harness = Harness::new(Settings::default());
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial(part.to_owned()));
    harness.settle_caret();
    harness
}

#[test]
fn answer_after_a_key_that_hid_its_drawn_part_gives_the_shell_no_reason() {
    let keys = [Key::Char('x'), Key::Escape, Key::Enter];

    let has_reason = keys.map(|key| {
        let mut harness = harness_with_drawn_part("est regards");
        harness.press(key);
        harness.take_calls();
        harness.answer(completed("est regards"));
        has_no_ghost_reason(&harness.take_calls())
    });

    assert_eq!(has_reason, [false; 3]);
}

#[test]
fn shorter_answer_after_typed_text_of_its_drawn_part_gives_the_shell_no_reason() {
    let mut harness = harness_with_drawn_part("est regards");
    harness.type_text("est r");
    harness.take_calls();

    harness.answer(completed("est"));

    assert!(!has_no_ghost_reason(&harness.take_calls()));
}

#[test]
fn answer_whose_part_never_drew_gives_the_shell_its_reason() {
    let mut harness = Harness::new(Settings::default());
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial("est regards".to_owned()));
    harness.press(Key::Char('x'));
    harness.take_calls();

    harness.answer(completed("est regards"));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::NewerRequest))
    );
}

#[test]
fn answer_after_the_empty_answer_of_a_drawn_part_gives_the_shell_its_reason() {
    let mut harness = harness_with_drawn_part("est regards");
    harness.press(Key::Char('x'));
    harness.answer(InferenceEvent::Completed(Err(InferenceError::Superseded)));
    harness.press(Key::Char('y'));
    harness.take_calls();

    harness.answer(completed("es"));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::NewerRequest))
    );
}

#[test]
fn answer_after_a_drawn_full_answer_gives_the_shell_its_reason() {
    let mut harness = Harness::new(Settings::default());
    harness.show("est");
    harness.press(Key::Char('x'));
    harness.press(Key::Char('y'));
    harness.take_calls();

    harness.answer(completed("es"));

    assert!(
        harness
            .take_calls()
            .contains(&Call::NoGhost(NoGhostReason::NewerRequest))
    );
}
