//! Tests the text that the input line of a terminal shows before its block cursor when a session
//! starts there: the session text starts with it, but the earlier writing, the word bias and the
//! typo checks leave it out.

use crate::desktop::{
    Confidence, CursorLook, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenText, Surroundings,
};
use crate::engine::{Engine, InputLineOutcome, NoInputLineText, Reaction};
use crate::inference::{InferenceRequest, TypoCheck};
use crate::key::{Key, Press};
use crate::settings::{HistoryAccess, HistoryScope, KeptTexts, Settings};
use crate::test_support::{WINDOW_TREE_READ, history_app};

use super::support::{FakeDesktop, engine_with, history_settings, type_text_in};

const TERMINAL_APP: &str = "dev.herdr.app";
const FIELD: ScreenRect = rect(0, 0, 1500, 900);
const INPUT_LINE_LEFT: i32 = 240;
/// The width of a cell of the terminal.
const CELL: i32 = 9;

const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

/// The input row of the terminal from `left` to `right`.
const fn on_input_row(left: i32, right: i32) -> ScreenRect {
    rect(left, 800, right, 818)
}

/// A terminal that shows its text only on the screen.
fn terminal() -> FakeDesktop {
    FakeDesktop {
        surroundings: Surroundings {
            app_id: Some(TERMINAL_APP.to_owned()),
            has_unreadable_text: true,
            shows_text_only_on_screen: true,
            ..Surroundings::default()
        },
        ..FakeDesktop::default()
    }
}

/// Types the key `g` in a new session of `desktop`, and answers the read of the screen of that
/// session with the input line `line` and the block cursor right after it.
fn session_after_read_of(engine: &mut Engine, desktop: &FakeDesktop, line: &str) {
    engine.on_key(Key::Char('g'), Press::First, desktop);
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("the session reads the screen");
    answer_with_input_line(engine, desktop, id, line);
}

/// Answers the read `id` with the input line `line` and the block cursor right after it.
fn answer_with_input_line(engine: &mut Engine, desktop: &FakeDesktop, id: ScreenReadId, line: &str) {
    let line_right = INPUT_LINE_LEFT + CELL * i32::try_from(line.chars().count()).expect("a short line");
    let read = ScreenRead {
        id,
        text: Some(ScreenText {
            lines: vec![ScreenLine {
                text: line.to_owned(),
                confidence: Confidence::CERTAIN,
                frame: on_input_row(INPUT_LINE_LEFT, line_right),
            }],
            caret: None,
            field: FIELD,
        }),
        cursor: Some(CursorLook {
            field: FIELD,
            blocks: vec![on_input_row(line_right, line_right + CELL)],
        }),
    };
    engine.on_cursor_look(&read);
    engine.on_screen_read(read, desktop);
}

/// Answers the next look at the cursor with the block cursor right after the input line `line`.
fn answer_look_with_cursor_after(engine: &mut Engine, line: &str) {
    let id = engine
        .start_cursor_look()
        .expect("the session looks at the cursor");
    let line_right = INPUT_LINE_LEFT + CELL * i32::try_from(line.chars().count()).expect("a short line");
    engine.on_cursor_look(&ScreenRead {
        id,
        text: None,
        cursor: Some(CursorLook {
            field: FIELD,
            blocks: vec![on_input_row(line_right, line_right + CELL)],
        }),
    });
}

/// Types `text` in `desktop`, and returns the typo check of the request of the last key.
fn typo_check_after(engine: &mut Engine, desktop: &FakeDesktop, text: &str) -> Option<TypoCheck> {
    let reactions = text
        .chars()
        .map(|character| engine.on_key(Key::Char(character), Press::First, desktop))
        .collect::<Vec<_>>();
    match reactions.last() {
        Some(Reaction::Request(InferenceRequest::Complete { typo_check, .. })) => Some(*typo_check),
        _ => None,
    }
}

#[test]
fn session_starts_with_the_text_before_the_cursor_on_the_input_line() {
    let mut engine = engine_with(&Settings::default());

    session_after_read_of(&mut engine, &terminal(), "❯ fix the bu");

    assert_eq!(engine.text_before_caret(), "fix the bug");
}

#[test]
fn read_that_shows_the_typed_key_adds_no_second_copy_of_it() {
    let mut engine = engine_with(&Settings::default());

    session_after_read_of(&mut engine, &terminal(), "❯ fix the bug");

    assert_eq!(engine.text_before_caret(), "fix the bug");
}

#[test]
fn read_of_the_session_tells_once_what_it_took_from_the_input_line() {
    let rows = ["❯ fix the bu", "❯", "fix the bu"];

    let outcomes = rows.map(|line| {
        let mut engine = engine_with(&Settings::default());
        session_after_read_of(&mut engine, &terminal(), line);
        (engine.take_input_line_outcome(), engine.take_input_line_outcome())
    });

    assert_eq!(
        outcomes,
        [
            (Some(InputLineOutcome::Taken), None),
            (
                Some(InputLineOutcome::NotTaken(NoInputLineText::OnlyPromptMark)),
                None
            ),
            (
                Some(InputLineOutcome::NotTaken(NoInputLineText::NoPromptMark)),
                None
            ),
        ]
    );
}

#[test]
fn read_that_started_in_the_session_before_tells_that_it_gave_no_input_line() {
    let mut engine = engine_with(&Settings::default());
    let desktop = terminal();
    type_text_in(&mut engine, &desktop, "fix the parser");
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("the session reads the screen");
    engine.on_key(Key::Enter, Press::First, &desktop);
    engine.on_key(Key::Char('g'), Press::First, &desktop);

    answer_with_input_line(&mut engine, &desktop, id, "❯ fix the parser");

    assert_eq!(
        engine.take_input_line_outcome(),
        Some(InputLineOutcome::NotTaken(NoInputLineText::EarlierRead))
    );
}

#[test]
fn field_with_readable_text_tells_nothing_about_its_input_line() {
    let mut engine = engine_with(&Settings::default());

    session_after_read_of(&mut engine, &FakeDesktop::default(), "❯ fix the bu");

    assert_eq!(engine.take_input_line_outcome(), None);
}

#[test]
fn taken_input_line_text_makes_no_look_at_the_cursor_due() {
    let mut engine = engine_with(&Settings::default());

    session_after_read_of(
        &mut engine,
        &terminal(),
        "❯ replace the sleep in the checkout spec with a wait",
    );

    assert_eq!(engine.start_cursor_look(), None);
}

#[test]
fn read_that_started_in_the_session_before_adds_no_text() {
    let mut engine = engine_with(&Settings::default());
    let desktop = terminal();
    type_text_in(&mut engine, &desktop, "fix the parser");
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("the session reads the screen");
    engine.on_key(Key::Enter, Press::First, &desktop);
    engine.on_key(Key::Char('g'), Press::First, &desktop);

    answer_with_input_line(&mut engine, &desktop, id, "❯ fix the parser");

    assert_eq!(engine.text_before_caret(), "g");
}

#[test]
fn earlier_writing_keeps_only_the_words_typed_after_the_input_line_text() {
    let terminal_app = history_app(TERMINAL_APP, "Herdr", HistoryScope::AllApps);
    let mut settings = history_settings(HistoryAccess::On, vec![terminal_app]);
    settings.personalization.kept_texts = KeptTexts::All;
    let mut engine = engine_with(&settings);
    let desktop = terminal();
    session_after_read_of(&mut engine, &desktop, "❯ fix the bu");
    type_text_in(&mut engine, &desktop, " in");
    answer_look_with_cursor_after(&mut engine, "❯ fix the bug in");
    type_text_in(&mut engine, &desktop, " the parser");

    engine.reset();

    let kept = engine
        .history_to_save()
        .map(|entries| entries.iter().map(|entry| entry.text.clone()).collect::<Vec<_>>());
    assert_eq!(kept, Some(vec!["in the parser".to_owned()]));
}

#[test]
fn typo_checks_skip_the_words_that_hold_input_line_text() {
    let settings = Settings::default();
    let mut engine = engine_with(&settings);
    let desktop = terminal();
    session_after_read_of(&mut engine, &desktop, "❯ fix the bu");

    let checks = [" in", " the par"].map(|text| typo_check_after(&mut engine, &desktop, text));

    assert_eq!(checks, [Some(TypoCheck::Off), Some(settings.typo_check())]);
}
