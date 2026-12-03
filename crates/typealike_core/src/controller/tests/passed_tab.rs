//! Tests of the note of a Tab that goes to the app, with whether a ghost text showed at the Tab.

use super::harness::{Call, Harness};
use crate::controller::{FocusChange, GhostAtKey};
use crate::key::Key;
use crate::settings::Settings;

#[test]
fn tab_without_a_ghost_text_gives_the_shell_a_passed_tab_without_a_ghost_text() {
    let mut harness = Harness::new(Settings::default());
    harness.type_text("Hello");
    harness.take_calls();

    harness.press(Key::Tab);

    assert!(
        harness
            .take_calls()
            .contains(&Call::PassedTab(GhostAtKey::Hidden))
    );
}

#[test]
fn tab_in_another_window_gives_the_shell_a_passed_tab_with_the_ghost_text_that_showed() {
    let mut harness = Harness::new(Settings::default());
    harness.show("est");
    harness.shell.focus_change = FocusChange::Changed;
    harness.take_calls();

    harness.press(Key::Tab);

    assert!(harness.take_calls().contains(&Call::PassedTab(GhostAtKey::Shown)));
}

#[test]
fn tab_that_takes_the_ghost_text_gives_the_shell_no_passed_tab() {
    let mut harness = Harness::new(Settings::default());
    harness.show("est");
    harness.take_calls();

    harness.press(Key::Tab);

    assert!(
        !harness
            .take_calls()
            .iter()
            .any(|call| matches!(call, Call::PassedTab(_)))
    );
}
