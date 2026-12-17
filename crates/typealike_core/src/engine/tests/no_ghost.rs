//! Tests the reason why the answer of the newest completion shows no ghost text, when no rule hid
//! its suggestion.

use crate::engine::NoGhostReason;
use crate::key::Key;
use crate::test_support::completion;

use super::support::{engine_waiting_for, press, type_text};

#[test]
fn answer_of_a_replaced_request_names_the_newer_request() {
    let mut engine = engine_waiting_for("he");
    press(&mut engine, Key::Char('l'));

    engine.on_completion(completion("llo"));

    assert_eq!(engine.take_no_ghost_reason(), Some(NoGhostReason::NewerRequest));
}

#[test]
fn answer_that_asks_for_a_new_completion_names_the_new_request() {
    let mut engine = engine_waiting_for("hel");
    engine.record_partial_completion("lo big wor");
    type_text(&mut engine, "lo b");

    engine.on_completion(completion("lo"));

    assert_eq!(engine.take_no_ghost_reason(), Some(NoGhostReason::AskedAgain));
}

#[test]
fn answer_after_a_key_that_ended_the_suggestion_names_the_end() {
    let keys = [Key::Escape, Key::Enter, Key::Other];

    let reasons = keys.map(|key| {
        let mut engine = engine_waiting_for("hel");
        press(&mut engine, key);
        engine.on_completion(completion("lo"));
        engine.take_no_ghost_reason()
    });

    assert_eq!(reasons, keys.map(|_| Some(NoGhostReason::SuggestionEnded)));
}

#[test]
fn answer_without_text_on_the_line_of_the_caret_names_nothing_to_show() {
    let mut engine = engine_waiting_for("Hello");

    engine.on_completion(completion("\nWorld"));

    assert_eq!(engine.take_no_ghost_reason(), Some(NoGhostReason::NothingToShow));
}

#[test]
fn shown_answer_names_no_reason() {
    let mut engine = engine_waiting_for("hel");

    engine.on_completion(completion("lo"));

    assert_eq!(engine.take_no_ghost_reason(), None);
}

#[test]
fn answer_that_a_rule_hid_names_no_reason() {
    let mut engine = engine_waiting_for("Best");

    engine.on_completion(completion(" 😊"));

    assert_eq!(engine.take_no_ghost_reason(), None);
}

#[test]
fn shown_part_of_the_running_completion_is_a_running_part() {
    let mut engine = engine_waiting_for("hel");

    engine.on_partial_completion("lo big wor");

    assert!(engine.shows_running_part());
}

#[test]
fn shown_answer_is_no_running_part() {
    let mut engine = engine_waiting_for("hel");
    engine.on_partial_completion("lo big wor");

    engine.on_completion(completion("lo big world"));

    assert!(!engine.shows_running_part());
}
