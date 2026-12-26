//! Tests of the fact of what became of a suggestion, for the suggestion log.

use super::harness::{Harness, completed, fixed};
use crate::controller::{SuggestionEnd, Timer};
use crate::inference::{InferenceError, InferenceEvent};
use crate::key::Key;
use crate::log_facts::{FirstWord, LogFact, SuggestionKind, SuggestionOutcome};
use crate::settings::Settings;
use crate::suggestion_log::SuggestionLog;

fn logging_harness() -> Harness {
    Harness::with_suggestion_log(Settings::default(), SuggestionLog::On)
}

/// A harness with a log where `suggestion` shows after the typed "B".
fn harness_showing(suggestion: &str) -> Harness {
    let mut harness = logging_harness();
    harness.show(suggestion);
    harness
}

/// The outcomes that the shell got since the last call, each with the event that ended it.
fn take_outcomes(harness: &mut Harness) -> Vec<(SuggestionOutcome, Option<SuggestionEnd>)> {
    harness
        .shell
        .log_facts
        .drain(..)
        .map(|(fact, event)| match fact {
            LogFact::SuggestionOutcome(outcome) => (outcome, event),
        })
        .collect()
}

/// The first word of each outcome that the shell got.
fn first_words(harness: &mut Harness) -> Vec<FirstWord> {
    take_outcomes(harness)
        .into_iter()
        .map(|(outcome, _)| outcome.first_word)
        .collect()
}

#[test]
fn escape_ends_a_suggestion_with_the_counts_of_its_typed_characters() {
    let mut harness = harness_showing("est regards");

    harness.type_text("est re");
    harness.press(Key::Escape);

    let expected = SuggestionOutcome {
        kind: SuggestionKind::Text,
        first_word: FirstWord::Right,
        suggested_chars: 11,
        early_chars: 0,
        typed_chars: 6,
        accepted_chars: 0,
        was_visible: true,
        is_answered: true,
    };
    assert_eq!(
        take_outcomes(&mut harness),
        [(expected, Some(SuggestionEnd::Key(Key::Escape)))]
    );
}

#[test]
fn characters_that_tab_typed_count_apart_from_the_typed_ones() {
    let mut harness = harness_showing("est regards");

    harness.press(Key::Tab);
    harness.type_text(" r");
    harness.press(Key::Enter);

    let counts = take_outcomes(&mut harness)
        .into_iter()
        .map(|(outcome, _)| (outcome.accepted_chars, outcome.typed_chars))
        .collect::<Vec<_>>();
    assert_eq!(counts, [(3, 2)]);
}

#[test]
fn first_word_is_right_when_the_user_types_it_to_its_end() {
    let texts = ["est", "est ", "est,", "est r", "est x"];

    let words = texts.map(|text| {
        let mut harness = harness_showing("est regards");
        harness.type_text(text);
        harness.press(Key::Escape);
        first_words(&mut harness)
    });

    assert_eq!(words, texts.map(|_| vec![FirstWord::Right]));
}

#[test]
fn first_word_is_typed_otherwise_when_the_user_types_another_or_a_longer_word() {
    let texts = ["x", "ex", "e ", "ests", "E"];

    let words = texts.map(|text| {
        let mut harness = harness_showing("est regards");
        harness.type_text(text);
        first_words(&mut harness)
    });

    assert_eq!(words, texts.map(|_| vec![FirstWord::TypedOtherwise]));
}

#[test]
fn first_word_is_not_finished_when_the_suggestion_ends_inside_it() {
    let keys = [Key::Backspace, Key::Enter, Key::Escape, Key::Other];

    let words = keys.map(|key| {
        let mut harness = harness_showing("est regards");
        harness.type_text("es");
        harness.press(key);
        first_words(&mut harness)
    });

    assert_eq!(words, keys.map(|_| vec![FirstWord::NotFinished]));
}

#[test]
fn sign_that_opens_a_suggestion_belongs_to_its_first_word() {
    let mut harness = harness_showing(" (draft) for you");

    harness.type_text(" (draft");
    harness.press(Key::Escape);

    assert_eq!(first_words(&mut harness), [FirstWord::Right]);
}

#[test]
fn suggestion_that_the_user_types_to_its_end_is_right() {
    let mut harness = harness_showing("est");

    harness.type_text("est");

    let outcomes = take_outcomes(&mut harness)
        .into_iter()
        .map(|(outcome, end)| (outcome.first_word, outcome.typed_chars, end))
        .collect::<Vec<_>>();
    assert_eq!(
        outcomes,
        [(FirstWord::Right, 3, Some(SuggestionEnd::Key(Key::Char('t'))))]
    );
}

#[test]
fn suggestion_that_never_drew_was_not_visible() {
    let mut harness = logging_harness();
    harness.press(Key::Char('B'));
    harness.answer(completed("est"));

    harness.press(Key::Char('x'));

    let was_visible = take_outcomes(&mut harness)
        .into_iter()
        .map(|(outcome, _)| outcome.was_visible)
        .collect::<Vec<_>>();
    assert_eq!(was_visible, [false]);
}

#[test]
fn parts_of_a_completion_and_its_answer_give_one_outcome_of_the_whole_text() {
    let mut harness = logging_harness();
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial("est reg".to_owned()));
    harness.settle_caret();
    harness.type_text("es");
    harness.answer(completed("est regards"));

    harness.press(Key::Escape);

    let counts = take_outcomes(&mut harness)
        .into_iter()
        .map(|(outcome, _)| (outcome.suggested_chars, outcome.typed_chars, outcome.is_answered))
        .collect::<Vec<_>>();
    assert_eq!(counts, [(11, 2, true)]);
}

#[test]
fn part_that_a_key_ended_gives_one_outcome_without_an_answer() {
    let mut harness = logging_harness();
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial("est reg".to_owned()));
    harness.press(Key::Char('x'));
    harness.answer(completed("est regards"));

    let is_answered = take_outcomes(&mut harness)
        .into_iter()
        .map(|(outcome, _)| outcome.is_answered)
        .collect::<Vec<_>>();
    assert_eq!(is_answered, [false]);
}

#[test]
fn characters_typed_before_the_first_ghost_text_count_as_early() {
    let mut harness = logging_harness();
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial("est".to_owned()));
    harness.type_text("es");
    harness.answer(completed("est regards"));
    harness.press(Key::Char('t'));

    harness.press(Key::Escape);

    let counts = take_outcomes(&mut harness)
        .into_iter()
        .map(|(outcome, _)| (outcome.suggested_chars, outcome.early_chars, outcome.typed_chars))
        .collect::<Vec<_>>();
    assert_eq!(counts, [(11, 2, 1)]);
}

#[test]
fn answer_that_hides_the_text_of_its_parts_ends_the_suggestion() {
    let mut harness = logging_harness();
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial("est reg".to_owned()));
    harness.take_calls();

    harness.answer(completed("😊"));

    let ends = take_outcomes(&mut harness)
        .into_iter()
        .map(|(_, end)| end)
        .collect::<Vec<_>>();
    assert_eq!(ends, [Some(SuggestionEnd::Completion)]);
}

#[test]
fn fix_is_right_only_when_tab_takes_it() {
    let keys = [Key::Tab, Key::Char('x')];

    let outcomes = keys.map(|key| {
        let mut harness = logging_harness();
        harness.press(Key::Char('B'));
        harness.answer(fixed("B", "Be", "st regards"));
        harness.settle_caret();
        harness.press(key);
        harness.press(Key::Escape);
        take_outcomes(&mut harness)
            .into_iter()
            .map(|(outcome, _)| (outcome.kind, outcome.first_word, outcome.accepted_chars))
            .collect::<Vec<_>>()
    });

    assert_eq!(
        outcomes,
        [
            vec![(SuggestionKind::Fix, FirstWord::Right, 4)],
            vec![(SuggestionKind::Fix, FirstWord::NotFinished, 0)],
        ]
    );
}

#[test]
fn suggestion_that_a_backspace_shows_again_gives_no_second_outcome() {
    let mut harness = harness_showing("est regards");
    harness.type_text("e");
    harness.press(Key::Backspace);
    let first_outcomes = take_outcomes(&mut harness).len();

    harness.press(Key::Escape);

    assert_eq!((first_outcomes, take_outcomes(&mut harness).len()), (1, 0));
}

#[test]
fn timer_and_lost_context_end_a_suggestion() {
    let mut idle = harness_showing("est");
    let mut clicked = harness_showing("est");

    idle.run_out_idle_timeout();
    clicked.controller.on_context_lost(&mut clicked.shell);

    let ends = [idle, clicked].map(|mut harness| {
        take_outcomes(&mut harness)
            .into_iter()
            .map(|(_, end)| end)
            .collect::<Vec<_>>()
    });
    assert_eq!(
        ends,
        [
            [Some(SuggestionEnd::Timer(Timer::Idle))],
            [Some(SuggestionEnd::ContextLost)]
        ]
    );
}

#[test]
fn suggestion_that_a_pause_ended_gives_its_outcome_without_an_event_at_the_next_input() {
    let mut harness = harness_showing("est");
    harness.toggle_pause();

    harness.controller.on_input(&mut harness.shell);

    let ends = take_outcomes(&mut harness)
        .into_iter()
        .map(|(_, end)| end)
        .collect::<Vec<_>>();
    assert_eq!(ends, [None]);
}

/// Types, accepts, deletes and answers in a harness with `suggestion_log`.
fn harness_after_a_writing_script(suggestion_log: SuggestionLog) -> Harness {
    let mut harness = Harness::with_suggestion_log(Settings::default(), suggestion_log);
    harness.focus_text_field_of("com.apple.mail", "Mail");
    harness.press(Key::Char('B'));
    harness.answer(InferenceEvent::Partial("est reg".to_owned()));
    harness.settle_caret();
    harness.answer(completed("est regards"));
    harness.type_text("es");
    harness.press(Key::Tab);
    harness.press(Key::Backspace);
    harness.type_text("x and");
    harness.answer(fixed("and", "end", " of it"));
    harness.settle_caret();
    harness.press(Key::Tab);
    harness.settle_input();
    harness.answer(InferenceEvent::Completed(Err(InferenceError::Superseded)));
    harness.press(Key::Escape);
    harness.press(Key::Enter);
    harness.type_text("My name is");
    harness.answer(completed(" Sara Novak"));
    harness.run_out_idle_timeout();
    harness
}

#[test]
fn suggestion_log_changes_no_request_and_no_call() {
    let [mut logging, mut silent] =
        [SuggestionLog::On, SuggestionLog::Off].map(harness_after_a_writing_script);

    assert_eq!(
        (logging.requests(), logging.take_calls()),
        (silent.requests(), silent.take_calls())
    );
    assert_eq!(
        (logging.shell.log_facts.is_empty(), silent.shell.log_facts.len()),
        (false, 0)
    );
}
