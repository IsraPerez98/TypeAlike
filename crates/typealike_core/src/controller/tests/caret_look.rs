//! Tests of the looks at the caret, at once and later: the ghost text and the badge show only when
//! the look comes, and the ghost text stays off a caret that did not move after a key.

use super::harness::{Call, Harness, TYPO, completed, field_around, fixed, ghost_at_caret};
use crate::controller::{
    AFTER_KEY_DELAY, CARET_MOVE_CHECK_DELAY, CaretLook, CaretRead, FIELD_PAUSE_DELAY, FocusChange, Ghost,
    GhostAtKey, Timer,
};
use crate::desktop::ScreenRect;
use crate::key::{Disposition, Key};
use crate::settings::Settings;
use crate::test_support::{active_badge, paused_badge};

const CARET_HEIGHT: i32 = 20;
pub(super) const OLD_CARET: i32 = 100;
const NEXT_CARET: i32 = 108;
/// A caret 20 pixels before the right side of [`FIELD`], where a field that scrolls its line
/// sideways keeps the caret.
const RIGHT_SIDE_CARET: i32 = 630;
pub(super) const FAR_CARET: i32 = 900;
const FIELD: ScreenRect = ScreenRect {
    left: 50,
    top: 80,
    right: 650,
    bottom: 300,
};

fn caret_at(left: i32) -> ScreenRect {
    ScreenRect {
        left,
        top: 100,
        right: left,
        bottom: 100 + CARET_HEIGHT,
    }
}

/// A look that finds the caret at `left` in [`FIELD`].
pub(super) fn look_at(left: i32) -> CaretRead {
    CaretRead {
        caret: Some(caret_at(left)),
        field: Some(FIELD),
        ..CaretRead::default()
    }
}

fn harness_with_later_looks() -> Harness {
    let mut harness = Harness::new(Settings::default());
    harness.shell.caret_look = CaretLook::Later;
    harness
}

/// A harness whose shell reads the caret at once and finds it at `left` in [`FIELD`].
fn harness_with_looks_at_once(left: i32) -> Harness {
    let mut harness = Harness::new(Settings::default());
    harness.shell.caret_look = CaretLook::Now(look_at(left));
    harness
}

/// A harness that waits for the look at the caret to show `suggestion` after "B".
pub(super) fn harness_waiting_for_the_look(suggestion: &str) -> Harness {
    let mut harness = harness_with_later_looks();
    harness.press(Key::Char('B'));
    harness.answer(completed(suggestion));
    harness.settle_caret();
    harness.take_calls();
    harness
}

/// A harness that shows `suggestion` after "B" at the caret at [`OLD_CARET`].
pub(super) fn harness_showing_at_the_old_caret(suggestion: &str) -> Harness {
    let mut harness = harness_waiting_for_the_look(suggestion);
    harness.answer_caret(&look_at(OLD_CARET));
    harness.take_calls();
    harness
}

#[test]
fn settled_caret_waits_for_the_look_of_the_shell() {
    let mut harness = harness_with_later_looks();
    harness.press(Key::Char('B'));
    harness.answer(completed("est"));
    harness.take_calls();

    harness.settle_caret();

    assert_eq!(harness.take_calls(), vec![Call::ReadCaret]);
}

#[test]
fn look_shows_the_ghost_and_the_badge_at_its_caret() {
    let mut harness = harness_waiting_for_the_look("est");

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("est"), Some(active_badge()))]
    );
}

#[test]
fn look_after_a_key_is_dropped() {
    let mut harness = harness_waiting_for_the_look("est");
    harness.press(Key::Char('x'));
    harness.take_calls();

    harness.answer_caret(&look_at(NEXT_CARET));

    assert_eq!(harness.take_calls(), Vec::new());
}

#[test]
fn look_that_nothing_waits_for_is_dropped() {
    let mut harness = harness_with_later_looks();
    harness.press(Key::Char('B'));
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(harness.take_calls(), Vec::new());
}

#[test]
fn caret_that_did_not_move_after_a_key_gets_only_the_badge_and_a_new_look() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('x'));
    harness.answer(completed("ylophone"));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(None, Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn caret_that_moved_after_a_key_gets_the_ghost_at_once() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Tab);
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(NEXT_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some(" regards"), Some(active_badge()))]
    );
}

/// A harness that shows `suggestion` after "B" at [`RIGHT_SIDE_CARET`], and then waits for the
/// look after "e".
fn harness_after_e_at_the_right_side(suggestion: &str) -> Harness {
    let mut harness = harness_waiting_for_the_look(suggestion);
    harness.answer_caret(&look_at(RIGHT_SIDE_CARET));
    harness.press(Key::Char('e'));
    harness.settle_caret();
    harness.take_calls();
    harness
}

#[test]
fn caret_at_the_right_side_that_one_key_did_not_move_keeps_the_ghost_and_gets_a_new_look() {
    let mut harness = harness_after_e_at_the_right_side("est");

    harness.answer_caret(&look_at(RIGHT_SIDE_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY)]
    );
}

#[test]
fn caret_that_stays_at_the_right_side_over_a_whole_key_gets_the_ghost_at_once() {
    let mut harness = harness_after_e_at_the_right_side("est");
    harness.answer_caret(&look_at(RIGHT_SIDE_CARET));
    harness.press(Key::Char('s'));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(RIGHT_SIDE_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(Some("t"), Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn caret_that_left_the_right_side_waits_again_for_a_caret_that_moved() {
    let mut harness = harness_after_e_at_the_right_side("esteem");
    harness.answer_caret(&look_at(RIGHT_SIDE_CARET));
    harness.settle_caret();
    harness.answer_caret(&look_at(OLD_CARET));
    harness.press(Key::Char('s'));
    harness.settle_caret();
    harness.answer_caret(&look_at(RIGHT_SIDE_CARET));
    harness.press(Key::Char('t'));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(RIGHT_SIDE_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY)]
    );
}

/// A harness that shows "t regards" at [`NEXT_CARET`] after the fast keys "e" and "s", where the
/// app shows only "e" yet.
fn harness_showing_after_fast_keys_at_the_next_caret() -> Harness {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('e'));
    harness.press(Key::Char('s'));
    harness.settle_caret();
    harness.answer_caret(&look_at(NEXT_CARET));
    harness.settle_caret();
    harness.take_calls();
    harness
}

#[test]
fn ghost_after_fast_keys_gets_a_new_look_at_the_caret() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('e'));
    harness.press(Key::Char('s'));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(NEXT_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(Some("t regards"), Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn ghost_after_fast_keys_moves_to_the_caret_that_moved_later_and_gets_a_new_look() {
    let mut harness = harness_showing_after_fast_keys_at_the_next_caret();

    harness.answer_caret(&look_at(NEXT_CARET + 8));

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(Some("t regards"), Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn ghost_after_fast_keys_stays_when_the_new_look_finds_the_same_caret() {
    let mut harness = harness_showing_after_fast_keys_at_the_next_caret();

    harness.answer_caret(&look_at(NEXT_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("t regards"), Some(active_badge()))]
    );
}

/// The redraw of the ghost text after the caret where it shows, with `taken_part` drawn clear
/// before `ghost`.
fn redrawn(ghost: &str, taken_part: &str) -> Call {
    Call::RedrawGhost {
        ghost: Ghost::Text(ghost.to_owned()),
        taken_part: taken_part.to_owned(),
    }
}

/// A harness that keeps "st regards" at [`OLD_CARET`] after "e", and waits for the look at the
/// caret.
fn harness_after_e_on_the_ghost_at_the_old_caret() -> Harness {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('e'));
    harness.finish_key();
    harness.settle_caret();
    harness.take_calls();
    harness
}

#[test]
fn letter_that_continues_the_ghost_after_the_caret_keeps_it() {
    let mut harness = harness_showing_at_the_old_caret("est regards");

    harness.press(Key::Char('e'));

    assert!(!harness.take_calls().contains(&Call::HideGhost));
}

#[test]
fn letter_that_continues_the_ghost_after_the_caret_redraws_it_after_the_key() {
    let mut harness = harness_showing_at_the_old_caret("est regards");

    harness.press(Key::Char('e'));

    assert!(
        harness
            .take_calls()
            .contains(&Call::StartTimer(Timer::AfterKey, AFTER_KEY_DELAY))
    );
}

#[test]
fn ghost_after_the_caret_draws_the_letter_that_continued_it_clear_in_its_place() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('e'));
    harness.take_calls();

    harness.finish_key();

    assert_eq!(harness.take_calls(), vec![redrawn("st regards", "e")]);
}

#[test]
fn ghost_after_the_caret_draws_all_the_fast_letters_that_continued_it_clear() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('e'));
    harness.press(Key::Char('s'));
    harness.take_calls();

    harness.finish_key();

    assert_eq!(harness.take_calls(), vec![redrawn("t regards", "es")]);
}

#[test]
fn look_at_the_caret_that_the_letter_did_not_move_yet_keeps_the_ghost_and_looks_again() {
    let mut harness = harness_after_e_on_the_ghost_at_the_old_caret();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY)]
    );
}

#[test]
fn look_at_the_caret_that_the_letter_moved_shows_the_rest_there() {
    let mut harness = harness_after_e_on_the_ghost_at_the_old_caret();

    harness.answer_caret(&look_at(NEXT_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("st regards"), Some(active_badge()))]
    );
}

#[test]
fn letter_after_a_look_at_the_moved_caret_draws_only_itself_clear() {
    let mut harness = harness_after_e_on_the_ghost_at_the_old_caret();
    harness.answer_caret(&look_at(NEXT_CARET));
    harness.press(Key::Char('s'));
    harness.take_calls();

    harness.finish_key();

    assert_eq!(harness.take_calls(), vec![redrawn("t regards", "s")]);
}

#[test]
fn look_far_from_the_field_drops_the_kept_ghost() {
    let mut harness = harness_after_e_on_the_ghost_at_the_old_caret();
    harness.answer_caret(&look_at(FAR_CARET));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(None, Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn scroll_after_a_letter_that_continued_the_ghost_drops_its_redraw() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('e'));
    harness.scroll();
    harness.take_calls();

    harness.finish_key();

    assert_eq!(harness.take_calls(), Vec::new());
}

#[test]
fn dead_key_hides_the_ghost_after_the_caret() {
    let mut harness = harness_showing_at_the_old_caret("est regards");

    harness.press(Key::Dead);

    assert!(harness.take_calls().contains(&Call::HideGhost));
}

#[test]
fn tab_on_the_ghost_after_the_caret_keeps_it() {
    let mut harness = harness_showing_at_the_old_caret("est regards");

    harness.press(Key::Tab);

    assert!(!harness.take_calls().contains(&Call::HideGhost));
}

#[test]
fn ghost_after_the_caret_draws_the_part_that_tab_took_clear_in_its_place() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Tab);
    harness.take_calls();

    harness.finish_key();

    assert_eq!(harness.take_calls(), vec![redrawn(" regards", "est")]);
}

#[test]
fn ghost_after_the_caret_draws_the_typed_letters_and_the_part_that_tab_took_clear() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('e'));
    harness.press(Key::Tab);
    harness.take_calls();

    harness.finish_key();

    assert_eq!(harness.take_calls(), vec![redrawn(" regards", "est")]);
}

#[test]
fn tab_on_the_last_part_of_the_ghost_after_the_caret_hides_it() {
    let mut harness = harness_showing_at_the_old_caret("est");

    harness.press(Key::Tab);

    assert!(harness.take_calls().contains(&Call::HideGhost));
}

#[test]
fn ghost_shows_at_the_caret_that_did_not_move_after_the_last_check() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Tab);
    harness.run_out_caret_checks_at(&look_at(OLD_CARET));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some(" regards"), Some(active_badge()))]
    );
}

#[test]
fn badge_look_at_the_old_caret_keeps_the_next_ghost_off_that_caret() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('x'));
    harness.settle_caret();
    harness.answer_caret(&look_at(OLD_CARET));
    harness.answer(completed("ylophone"));
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(None, Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn earlier_suggestion_after_a_backspace_shows_at_once_at_the_caret_where_it_showed() {
    let mut harness = harness_showing_at_the_old_caret("est regards");
    harness.press(Key::Char('x'));
    harness.settle_caret();
    harness.answer_caret(&look_at(NEXT_CARET));
    harness.press(Key::Backspace);
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("est regards"), Some(active_badge()))]
    );
}

#[test]
fn rest_after_a_fix_of_the_same_length_shows_at_once_at_the_same_caret() {
    let mut harness = harness_with_later_looks();
    harness.shell.surroundings = field_around("Until te", "");
    harness.press(Key::Char('h'));
    harness.give_turns_after_key();
    harness.answer(fixed(TYPO, "the", " end"));
    harness.settle_caret();
    harness.answer_caret(&look_at(OLD_CARET));
    harness.press(Key::Tab);
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some(" end"), Some(active_badge()))]
    );
}

#[test]
fn ghost_stays_hidden_after_a_dead_key_when_the_caret_settles() {
    let mut harness = harness_showing_at_the_old_caret("ó soon");
    harness.press(Key::Dead);
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(NEXT_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(None, Some(active_badge()))]
    );
}

#[test]
fn ghost_stays_hidden_after_a_dead_key_when_the_shell_reads_the_caret_at_once() {
    let mut harness = harness_with_looks_at_once(OLD_CARET);
    harness.show("ó soon");
    harness.press(Key::Dead);
    harness.shell.caret_look = CaretLook::Now(look_at(NEXT_CARET));
    harness.take_calls();

    harness.settle_caret();

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(None, Some(active_badge()))]
    );
}

#[test]
fn suggestion_that_comes_after_a_dead_key_stays_hidden_until_the_next_key() {
    let mut harness = harness_with_looks_at_once(OLD_CARET);
    harness.press(Key::Char('B'));
    harness.press(Key::Dead);
    harness.settle_caret();
    harness.take_calls();

    harness.answer(completed("ó soon"));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(None, Some(active_badge()))]
    );
}

#[test]
fn tab_after_a_dead_key_whose_caret_settled_goes_to_the_app_without_a_ghost() {
    let mut harness = harness_showing_at_the_old_caret("ó soon");
    harness.press(Key::Dead);
    harness.settle_caret();
    harness.answer_caret(&look_at(NEXT_CARET));
    harness.take_calls();

    let disposition = harness.press(Key::Tab);

    assert_eq!(disposition, Disposition::Pass);
    assert!(
        harness
            .take_calls()
            .contains(&Call::PassedTab(GhostAtKey::Hidden))
    );
}

#[test]
fn escape_after_a_dead_key_whose_caret_settled_does_not_pause_the_field() {
    let mut harness = harness_showing_at_the_old_caret("ó soon");
    harness.press(Key::Dead);
    harness.settle_caret();
    harness.answer_caret(&look_at(NEXT_CARET));
    harness.take_calls();

    harness.press(Key::Escape);

    assert!(
        !harness
            .take_calls()
            .contains(&Call::StartTimer(Timer::FieldPause, FIELD_PAUSE_DELAY))
    );
}

#[test]
fn quick_tab_after_the_letter_of_a_dead_key_takes_the_rest_of_the_suggestion() {
    let mut harness = harness_showing_at_the_old_caret("ó soon");
    harness.press(Key::Dead);
    harness.settle_caret();
    harness.answer_caret(&look_at(NEXT_CARET));
    harness.press(Key::Char('ó'));

    let disposition = harness.press(Key::Tab);

    assert_eq!(disposition, Disposition::Swallow);
}

#[test]
fn letter_after_a_dead_key_that_moved_the_caret_shows_the_ghost_at_once_at_the_same_caret() {
    let mut harness = harness_showing_at_the_old_caret("ó soon");
    harness.press(Key::Dead);
    harness.settle_caret();
    harness.answer_caret(&look_at(NEXT_CARET));
    harness.press(Key::Char('ó'));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(NEXT_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some(" soon"), Some(active_badge()))]
    );
}

#[test]
fn letter_after_a_dead_key_that_did_not_move_the_caret_waits_for_a_caret_that_moved() {
    let mut harness = harness_showing_at_the_old_caret("ó soon");
    harness.press(Key::Dead);
    harness.settle_caret();
    harness.answer_caret(&look_at(OLD_CARET));
    harness.press(Key::Char('ó'));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(None, Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn first_look_in_a_new_field_shows_the_ghost_at_the_caret_of_the_last_look() {
    let mut harness = harness_showing_at_the_old_caret("est");
    harness.shell.focus_change = FocusChange::Changed;
    harness.press(Key::Char('B'));
    harness.answer(completed("ook"));
    harness.settle_caret();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("ook"), Some(active_badge()))]
    );
}

#[test]
fn caret_far_from_its_field_hides_the_ghost_and_the_badge_and_gets_a_new_look() {
    let mut harness = harness_waiting_for_the_look("est");

    harness.answer_caret(&look_at(FAR_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![
            Call::HideGhost,
            Call::HideBadge,
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn look_without_a_caret_renders_the_ghost_and_the_badge() {
    let mut harness = harness_waiting_for_the_look("est");

    harness.answer_caret(&CaretRead {
        caret: None,
        field: Some(FIELD),
        ..CaretRead::default()
    });

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("est"), Some(active_badge()))]
    );
}

/// A harness that shows no ghost after "B" and answers two looks with `look`, then waits for the
/// third look.
fn harness_before_the_third_look_without_a_shown_ghost(look: &CaretRead) -> Harness {
    let mut harness = harness_waiting_for_the_look("est");
    harness.shell.is_ghost_shown = false;
    harness.answer_caret(look);
    harness.settle_caret();
    harness.answer_caret(look);
    harness.settle_caret();
    harness.take_calls();
    harness
}

#[test]
fn look_without_a_caret_and_a_field_frame_gets_at_most_two_new_looks() {
    let look = CaretRead::default();
    let mut harness = harness_before_the_third_look_without_a_shown_ghost(&look);

    harness.answer_caret(&look);

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("est"), Some(active_badge()))]
    );
}

#[test]
fn look_without_a_caret_in_a_field_frame_keeps_its_new_looks() {
    let look = CaretRead {
        caret: None,
        field: Some(FIELD),
        ..CaretRead::default()
    };
    let mut harness = harness_before_the_third_look_without_a_shown_ghost(&look);

    harness.answer_caret(&look);

    assert_eq!(
        harness.take_calls(),
        vec![
            ghost_at_caret(Some("est"), Some(active_badge())),
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}

#[test]
fn look_without_a_field_frame_shows_a_far_caret() {
    let mut harness = harness_waiting_for_the_look("est");

    harness.answer_caret(&CaretRead {
        caret: Some(caret_at(FAR_CARET)),
        field: None,
        ..CaretRead::default()
    });

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some("est"), Some(active_badge()))]
    );
}

#[test]
fn quick_tab_while_the_look_waits_types_the_next_part() {
    let mut harness = harness_showing_at_the_old_caret("est regards to you");
    harness.press(Key::Tab);
    harness.settle_caret();
    harness.take_calls();

    harness.press(Key::Tab);

    assert!(
        harness
            .take_calls()
            .contains(&Call::ReplaceText(0, " regards".to_owned()))
    );
}

#[test]
fn pause_shows_the_paused_badge_when_the_look_comes() {
    let mut harness = harness_with_later_looks();
    harness.press(Key::Char('B'));
    harness.toggle_pause();
    harness.take_calls();

    harness.answer_caret(&look_at(OLD_CARET));

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(None, Some(paused_badge()))]
    );
}

#[test]
fn caret_read_at_once_that_did_not_move_after_tab_keeps_the_ghost_and_gets_a_new_look() {
    let mut harness = harness_with_looks_at_once(OLD_CARET);
    harness.show("est regards");
    harness.press(Key::Tab);
    harness.take_calls();

    harness.settle_caret();

    assert_eq!(
        harness.take_calls(),
        vec![Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY)]
    );
}

#[test]
fn caret_read_at_once_that_moved_after_a_key_gets_the_ghost() {
    let mut harness = harness_with_looks_at_once(OLD_CARET);
    harness.show("est regards");
    harness.press(Key::Tab);
    harness.shell.caret_look = CaretLook::Now(look_at(NEXT_CARET));
    harness.take_calls();

    harness.settle_caret();

    assert_eq!(
        harness.take_calls(),
        vec![ghost_at_caret(Some(" regards"), Some(active_badge()))]
    );
}

#[test]
fn caret_read_at_once_far_from_its_field_hides_the_ghost_and_the_badge() {
    let mut harness = harness_with_looks_at_once(FAR_CARET);
    harness.press(Key::Char('B'));
    harness.answer(completed("est"));
    harness.take_calls();

    harness.settle_caret();

    assert_eq!(
        harness.take_calls(),
        vec![
            Call::HideGhost,
            Call::HideBadge,
            Call::StartTimer(Timer::CaretSettle, CARET_MOVE_CHECK_DELAY),
        ]
    );
}
