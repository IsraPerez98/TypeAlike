//! Tests the turn after a key, in which the dictionary gives the new guesses or the new answer
//! about the start of a word of the request at the caret, so that the key reaches the app first.

use super::harness::{Call, Harness, TYPO};
use crate::key::{Disposition, Key};
use crate::settings::Settings;

#[test]
fn space_after_an_unknown_word_sends_its_request_in_the_turn_after_the_key() {
    let mut harness = Harness::new(Settings::default());
    harness.type_text(&format!("See {TYPO}"));
    let requests_before = harness.requests().len();

    let disposition = harness.press(Key::Char(' '));
    let requests_at_key = harness.requests().len();
    harness.give_turns_after_key();

    assert_eq!(
        (disposition, requests_at_key, harness.requests().len()),
        (Disposition::Pass, requests_before, requests_before + 1)
    );
}

#[test]
fn letter_of_a_new_start_of_a_word_sends_its_request_in_the_turn_after_the_key() {
    let mut harness = Harness::new(Settings::default());
    harness.type_text("See te");
    let requests_before = harness.requests().len();

    harness.press(Key::Char('h'));
    let requests_at_key = harness.requests().len();
    harness.give_turns_after_key();

    assert_eq!(
        (requests_at_key, harness.requests().len()),
        (requests_before, requests_before + 1)
    );
}

#[test]
fn space_after_an_unknown_word_hides_the_ghost_text_at_the_key() {
    let mut harness = Harness::new(Settings::default());
    harness.type_text(&format!("See {TYPO}"));
    harness.take_calls();

    harness.press(Key::Char(' '));

    assert!(harness.take_calls().contains(&Call::HideGhost));
}

#[test]
fn turn_after_a_newer_key_sends_no_request() {
    let mut harness = Harness::new(Settings::default());
    harness.type_text(&format!("See {TYPO}"));
    harness.press(Key::Char(' '));
    harness.press(Key::Char('a'));
    let requests_after_keys = harness.requests();

    harness.give_turns_after_key();

    assert_eq!(harness.requests(), requests_after_keys);
}
