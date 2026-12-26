//! Tests the facts of what a suggestion copied from its prompt, for the suggestion log.

use std::time::Duration;

use crate::desktop::{Confidence, ScreenLine, ScreenRead, ScreenRect, ScreenText};
use crate::engine::Engine;
use crate::inference::{Completion, Correction};
use crate::key::{Key, Press};
use crate::log_facts::{CopiedRun, LogFact, PrefaceNumber, PromptPart, SuggestionCopy};
use crate::settings::{Settings, WriterName, WriterNotes};
use crate::suggestion_log::SuggestionLog;
use crate::test_support::{WINDOW_TREE_READ, completion};

use super::support::{FakeDesktop, engine_with, type_text_in};

/// A desktop with a window title, a copied text and an empty field.
fn desktop() -> FakeDesktop {
    let mut desktop = FakeDesktop::default().with_copy(
        "The order leaves the depot on Tuesday.",
        Some(Duration::from_secs(5)),
    );
    desktop.surroundings.window_title = Some("Harbor budget".to_owned());
    desktop
}

/// A screen with one line above the field.
fn screen() -> ScreenText {
    ScreenText {
        lines: vec![ScreenLine {
            text: "Bring the cake, please.".to_owned(),
            confidence: Confidence::CERTAIN,
            frame: ScreenRect {
                left: 0,
                top: 100,
                right: 500,
                bottom: 120,
            },
        }],
        caret: None,
        field: ScreenRect {
            left: 0,
            top: 200,
            right: 500,
            bottom: 240,
        },
    }
}

/// An engine with a suggestion log and texts in the parts of its prompt, which waits for the
/// completion after the user typed `typed`.
fn engine_waiting_after(typed: &str) -> Engine {
    let mut engine = engine_with(&Settings {
        writer_name: WriterName("Sara Novak".to_owned()),
        writer_notes: WriterNotes("I run a small book shop.".to_owned()),
        ..Settings::default()
    });
    engine.use_suggestion_log(SuggestionLog::On);
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("no session runs");
    let read = ScreenRead {
        id,
        text: Some(screen()),
        cursor: None,
    };
    engine.on_screen_read(read, &desktop());
    let (last, start) = typed
        .char_indices()
        .next_back()
        .map(|(index, last)| (last, &typed[..index]))
        .expect("a typed text");
    type_text_in(&mut engine, &desktop(), start);
    engine.on_key(Key::Char(last), Press::First, &desktop());
    engine
}

/// The copies in the answer `suggestion` after the user typed `typed`.
fn copies_after(typed: &str, answer: Completion) -> Vec<SuggestionCopy> {
    let mut engine = engine_waiting_after(typed);
    engine.on_completion(Ok(answer));
    take_copies(&mut engine)
}

fn take_copies(engine: &mut Engine) -> Vec<SuggestionCopy> {
    engine
        .take_log_facts()
        .into_iter()
        .filter_map(|fact| match fact {
            LogFact::SuggestionCopy(copy) => Some(copy),
            _ => None,
        })
        .collect()
}

fn text(text: &str) -> Completion {
    completion(text).expect("a completion")
}

/// The words of the longest run and its parts, then the whole copies, of each copy.
fn runs_and_whole_copies(typed: &str, suggestion: &str) -> Vec<(usize, Vec<PromptPart>, Vec<PromptPart>)> {
    copies_after(typed, text(suggestion))
        .into_iter()
        .map(|copy| {
            let (words, parts) = copy.run.map_or((0, Vec::new()), |run| (run.words, run.parts));
            (words, parts, copy.whole_copies)
        })
        .collect()
}

#[test]
fn copy_gives_its_longest_run_of_words_and_the_parts_that_hold_it() {
    let copies = copies_after("We", text(" said: bring the cake please, Tom"));

    let expected = SuggestionCopy {
        preface: PrefaceNumber(1),
        suggested_words: 6,
        run: Some(CopiedRun {
            words: 4,
            chars: 21,
            parts: vec![PromptPart::AboveField, PromptPart::LastLineAbove],
        }),
        whole_copies: Vec::new(),
    };
    assert_eq!(copies, [expected]);
}

#[test]
fn each_part_of_the_prompt_can_be_the_source_of_a_copy() {
    let cases = [
        (" i type the text below", PromptPart::Frame),
        (" the part of my writing", PromptPart::Label),
        (" a small book shop", PromptPart::Notes),
        (" leaves the depot on Tuesday", PromptPart::Clipboard),
    ];

    let parts = cases.map(|(suggestion, _)| {
        runs_and_whole_copies("We", suggestion)
            .into_iter()
            .flat_map(|(_, parts, _)| parts)
            .collect::<Vec<_>>()
    });

    assert_eq!(parts, cases.map(|(_, part)| vec![part]));
}

#[test]
fn run_of_two_words_is_no_copy() {
    assert_eq!(runs_and_whole_copies("We", " like the cake"), []);
}

#[test]
fn whole_name_whole_title_and_label_of_the_place_are_copies_of_any_length() {
    let cases = [
        (" are Sara Novak", vec![PromptPart::WriterName]),
        (" read harbor budget", vec![PromptPart::WindowTitle]),
        (" Title: plan", vec![PromptPart::Label]),
        (" Title plan", Vec::new()),
        (" are Sara", Vec::new()),
    ];

    let whole_copies = cases.clone().map(|(suggestion, _)| {
        runs_and_whole_copies("We", suggestion)
            .into_iter()
            .flat_map(|(_, _, whole_copies)| whole_copies)
            .collect::<Vec<_>>()
    });

    assert_eq!(whole_copies, cases.map(|(_, whole_copies)| whole_copies));
}

#[test]
fn whole_name_counts_next_to_a_longer_run_of_another_part() {
    let copies = runs_and_whole_copies("We", " are Sara Novak. Bring the cake, please.");

    assert_eq!(
        copies,
        [(
            4,
            vec![PromptPart::AboveField, PromptPart::LastLineAbove],
            vec![PromptPart::WriterName]
        )]
    );
}

#[test]
fn letters_of_the_cut_word_before_the_caret_belong_to_the_copy() {
    let copies = runs_and_whole_copies("I am Sa", "ra Novak");

    assert_eq!(copies, [(0, Vec::new(), vec![PromptPart::WriterName])]);
}

#[test]
fn finished_word_before_the_caret_does_not_belong_to_the_copy() {
    assert_eq!(runs_and_whole_copies("Bring", " the cake"), []);
}

#[test]
fn fixed_word_belongs_to_the_copy() {
    let answer = Completion {
        correction: Some(Correction {
            typed: "Saar".to_owned(),
            fixed: "Sara".to_owned(),
        }),
        ..text(" Novak")
    };

    let whole_copies = copies_after("I am Saar", answer)
        .into_iter()
        .map(|copy| copy.whole_copies)
        .collect::<Vec<_>>();

    assert_eq!(whole_copies, [[PromptPart::WriterName]]);
}

#[test]
fn repeat_of_the_text_before_the_caret_is_a_copy_of_that_text() {
    let copies = runs_and_whole_copies("My train leaves early. O", "h, my train leaves early");

    assert_eq!(copies, [(4, vec![PromptPart::TextBeforeCaret], Vec::new())]);
}

#[test]
fn completion_of_an_older_request_gives_no_copy() {
    let mut engine = engine_waiting_after("We");
    engine.on_key(Key::Char(' '), Press::First, &desktop());

    engine.on_completion(completion(" bring the cake, please"));

    assert_eq!(take_copies(&mut engine), []);
}
