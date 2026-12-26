//! Tests of the first key in another window, tab or pane of the app that had the focus before.

use super::harness::{Call, Harness, completed};
use crate::controller::{CaretLook, CaretRead, Delivery, FocusChange};
use crate::desktop::{
    Confidence, FieldText, OcrAvailability, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenText,
    Surroundings, Timestamp,
};
use crate::inference::InferenceRequest;
use crate::key::Key;
use crate::settings::Settings;

const FIELD: ScreenRect = ScreenRect {
    left: 0,
    top: 60,
    right: 1000,
    bottom: 760,
};
const EARLIER_TAB_LINE: &str = "The nightly backup of the harbor archive took nine hours";
const OLDER_MESSAGE: &str = "Can you book the big room for the harbor workshop?";
const MESSAGE: &str = "Owen asked for a room with a large screen and coffee";
const NEWEST_MESSAGE: &str = "The caterer needs the number of guests by noon";

/// The screen text of a field with `lines` above its input line.
fn screen(lines: &[&str]) -> ScreenText {
    ScreenText {
        lines: (100..)
            .step_by(20)
            .zip(lines)
            .map(|(top, line)| ScreenLine {
                text: (*line).to_owned(),
                frame: ScreenRect {
                    left: 20,
                    top,
                    right: 620,
                    bottom: top + 16,
                },
                confidence: Confidence::CERTAIN,
            })
            .collect(),
        field: ScreenRect { top: 720, ..FIELD },
        ..ScreenText::default()
    }
}

/// A harness in a field of `surroundings`, on a platform with a clock.
fn harness_in(surroundings: Surroundings) -> Harness {
    let mut harness = Harness::new(Settings::default());
    harness.shell.surroundings = surroundings;
    harness.shell.caret_look = CaretLook::Now(CaretRead {
        field: Some(FIELD),
        ..CaretRead::default()
    });
    harness.shell.now = Some(Timestamp(1_795_100_400));
    harness
}

/// A harness in a terminal that shows its text only on the screen, on a platform whose OCR reads.
fn terminal_harness() -> Harness {
    let mut harness = harness_in(Surroundings {
        app_id: Some("com.mitchellh.ghostty".to_owned()),
        app_name: Some("Ghostty".to_owned()),
        window_title: Some("sara@harbor".to_owned()),
        has_unreadable_text: true,
        shows_text_only_on_screen: true,
        ..Surroundings::default()
    });
    harness.shell.ocr = OcrAvailability::Ready;
    harness
}

fn chat() -> Surroundings {
    Surroundings {
        app_id: Some("com.tinyspeck.slackmacgap".to_owned()),
        app_name: Some("Slack".to_owned()),
        window_title: Some("harbor-workshop - Slack".to_owned()),
        field_text: Some(FieldText::default()),
        ..Surroundings::default()
    }
}

/// The read of the screen that the controller asked for since the last call, if any.
fn started_read(harness: &mut Harness) -> Option<ScreenReadId> {
    harness.take_calls().into_iter().find_map(|call| match call {
        Call::ReadScreen(read, _) => Some(read),
        _ => None,
    })
}

fn answer_read(harness: &mut Harness, read: ScreenReadId, text: ScreenText) {
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: Some(text),
            cursor: None,
        }),
        &mut harness.shell,
    );
}

/// Types `text`, whose first key reads the screen, and answers that read with `lines`.
fn type_and_read(harness: &mut Harness, text: &str, lines: &[&str]) {
    harness.type_text(text);
    let read = started_read(harness).expect("the first key reads the screen");
    answer_read(harness, read, screen(lines));
}

/// Settles the input, and answers the read of the screen with `lines`.
fn read_at_settle(harness: &mut Harness, lines: &[&str]) {
    harness.settle_input();
    let read = started_read(harness).expect("the settle of the input reads the screen");
    answer_read(harness, read, screen(lines));
}

fn last_prompt(harness: &Harness) -> String {
    match harness.last_request() {
        Some(InferenceRequest::Complete { prompt, .. }) => prompt.0,
        request => panic!("the key asks for a completion: {request:?}"),
    }
}

#[test]
fn first_key_in_another_tab_uses_no_screen_text_of_the_tab_before() {
    let mut harness = terminal_harness();
    type_and_read(&mut harness, "ls", &[EARLIER_TAB_LINE]);
    harness.press(Key::Other);
    harness.shell.focus_change = FocusChange::Changed;

    harness.press(Key::Char('g'));

    let prompt = last_prompt(&harness);
    assert!(!prompt.contains(EARLIER_TAB_LINE), "{prompt}");
}

#[test]
fn first_key_in_another_tab_drops_the_answer_of_a_read_in_the_tab_before() {
    let mut harness = terminal_harness();
    harness.settle_input();
    let earlier_read = started_read(&mut harness).expect("the settle of the input reads the screen");
    harness.press(Key::Other);
    harness.shell.focus_change = FocusChange::Changed;
    harness.press(Key::Char('g'));
    let own_read = started_read(&mut harness);

    answer_read(&mut harness, earlier_read, screen(&[EARLIER_TAB_LINE]));

    harness.press(Key::Char('i'));
    let prompt = last_prompt(&harness);
    assert!(
        own_read.is_some() && !prompt.contains(EARLIER_TAB_LINE),
        "own read: {own_read:?}, prompt: {prompt}"
    );
}

#[test]
fn key_in_a_prepared_tab_after_a_late_move_of_the_focus_uses_no_text_of_the_tab_before() {
    let mut harness = terminal_harness();
    harness.press(Key::Other);
    read_at_settle(&mut harness, &[EARLIER_TAB_LINE]);
    harness.answer(completed(""));
    harness.shell.focus_change = FocusChange::Changed;

    harness.press(Key::Char('g'));

    let prompt = last_prompt(&harness);
    assert!(!prompt.contains(EARLIER_TAB_LINE), "{prompt}");
}

#[test]
fn shortcut_in_the_same_window_keeps_the_chat_lines_that_the_user_scrolled_past() {
    let mut harness = harness_in(chat());
    type_and_read(&mut harness, "Yes", &[OLDER_MESSAGE, MESSAGE, NEWEST_MESSAGE]);
    harness.press(Key::Other);
    read_at_settle(&mut harness, &[MESSAGE, NEWEST_MESSAGE]);

    harness.press(Key::Char('Y'));

    let prompt = last_prompt(&harness);
    assert!(prompt.contains(OLDER_MESSAGE), "{prompt}");
}
