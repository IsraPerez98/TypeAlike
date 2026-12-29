//! Tests of the screen reads that the controller starts.

use super::harness::{Call, Harness};
use crate::controller::{Delivery, SCREEN_READ_DEADLINE, SCROLL_SETTLE_DELAY, Timer};
use crate::desktop::{
    Confidence, FieldLabels, FieldText, OcrAvailability, OcrStart, ScreenLine, ScreenRead, ScreenReadId,
    ScreenRect, ScreenSource, ScreenText, Surroundings,
};
use crate::key::Key;
use crate::settings::{PromptPreparation, ScreenTextSettings, Settings};
use crate::settings_window::view::{ControlId, SettingsInput};
use crate::test_support::{WINDOW_TREE_READ, mail_app, preparation_request};

#[test]
fn settled_input_in_a_text_field_reads_the_screen() {
    let mut harness = Harness::new(Settings::default());
    harness.focus_text_field_of("com.apple.mail", "Mail");

    harness.settle_input();

    assert!(matches!(
        harness.take_calls()[..],
        [
            Call::StartTimer(Timer::ScreenReadDeadline, _),
            Call::ReadScreen(..)
        ]
    ));
}

#[test]
fn first_key_in_a_text_field_reads_the_screen() {
    let mut harness = Harness::new(Settings::default());
    harness.focus_text_field_of("com.apple.mail", "Mail");

    harness.press(Key::Char('H'));

    let calls = harness.take_calls();
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, Call::ReadScreen(_, ScreenSource::Accessibility(_)))),
        "{calls:?}"
    );
}

/// Gives the controller the answer to `read` without lines.
fn answer_without_lines(harness: &mut Harness, read: ScreenReadId) {
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: None,
            cursor: None,
        }),
        &mut harness.shell,
    );
}

/// The calls of the controller after a screen answer without lines in Mail, on a platform whose
/// OCR starts at `start`.
fn calls_after_an_empty_screen_answer(start: OcrStart) -> Vec<Call> {
    let mut harness = Harness::new(Settings::default());
    harness.shell.ocr = OcrAvailability::Ready;
    harness.shell.ocr_start = start;
    harness.focus_text_field_of("com.apple.mail", "Mail");
    let read = harness.settle_input_to_read_screen();
    answer_without_lines(&mut harness, read);
    harness.take_calls()
}

#[test]
fn screen_answer_without_lines_reads_the_screen_with_ocr() {
    let calls = calls_after_an_empty_screen_answer(OcrStart::Immediate);

    assert!(
        matches!(
            calls[..],
            [
                Call::StartTimer(Timer::ScreenReadDeadline, _),
                Call::ReadScreen(_, ScreenSource::Ocr(_))
            ]
        ),
        "{calls:?}"
    );
}

#[test]
fn first_ocr_after_a_warm_up_starts_the_warm_up_and_reads_no_ocr() {
    let calls = calls_after_an_empty_screen_answer(OcrStart::AfterWarmUp);

    assert_eq!(calls, [Call::WarmUpOcr]);
}

#[test]
fn screen_answer_prepares_the_prompt_on_focus() {
    let mut harness = Harness::new(Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        ..Settings::default()
    });
    harness.focus_text_field_of("com.apple.mail", "Mail");
    let read = harness.settle_input_to_read_screen();

    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: Some(ScreenText::default()),
            cursor: None,
        }),
        &mut harness.shell,
    );

    assert_eq!(
        harness.last_request(),
        Some(preparation_request(
            &["Where I am typing: Format: email; App: Mail"],
            ""
        ))
    );
}

#[test]
fn app_switched_off_reads_no_screen() {
    let mut harness = Harness::new(Settings {
        screen_text: ScreenTextSettings {
            apps: vec![mail_app(true)],
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    });
    harness.focus_text_field_of("com.apple.mail", "Mail");
    let input = SettingsInput::Toggled {
        id: ControlId::from("screen-text-app:com.apple.mail".to_owned()),
        is_on: false,
    };
    harness.controller.on_settings_input(&input, &mut harness.shell);
    harness.take_calls();

    harness.settle_input();

    assert_eq!(harness.take_calls(), Vec::new());
}

/// Presses `key` and returns the read of the screen that the key started, if any.
fn key_read(harness: &mut Harness, key: Key) -> Option<ScreenReadId> {
    harness.press(key);
    harness.take_calls().into_iter().find_map(|call| match call {
        Call::ReadScreen(read, _) => Some(read),
        _ => None,
    })
}

/// A harness in Mail on a platform whose OCR reads after a warm-up, where the answer to the read of
/// the first key had no lines and started the warm-up, and `deliveries` then came.
fn harness_after_the_warm_up_start(deliveries: &[Delivery]) -> Harness {
    let mut harness = Harness::new(Settings::default());
    harness.shell.ocr = OcrAvailability::Ready;
    harness.shell.ocr_start = OcrStart::AfterWarmUp;
    harness.focus_text_field_of("com.apple.mail", "Mail");
    let read = key_read(&mut harness, Key::Char('H')).expect("the first key reads the screen");
    answer_without_lines(&mut harness, read);
    for delivery in deliveries {
        harness
            .controller
            .on_delivery(delivery.clone(), &mut harness.shell);
    }
    harness
}

#[test]
fn key_after_the_end_of_the_ocr_warm_up_reads_the_screen_again() {
    let harnesses = [
        harness_after_the_warm_up_start(&[]),
        harness_after_the_warm_up_start(&[Delivery::OcrWaitEnded]),
    ];

    let reads = harnesses.map(|mut harness| key_read(&mut harness, Key::Char('i')).is_some());

    assert_eq!(reads, [false, true]);
}

#[test]
fn answer_after_the_end_of_the_ocr_warm_up_reads_the_screen_with_ocr() {
    let mut harness = harness_after_the_warm_up_start(&[Delivery::OcrWaitEnded]);
    let read = key_read(&mut harness, Key::Char('i')).expect("the key after the warm-up reads the screen");

    answer_without_lines(&mut harness, read);

    let calls = harness.take_calls();
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, Call::ReadScreen(_, ScreenSource::Ocr(_)))),
        "{calls:?}"
    );
}

/// A harness as after [`harness_after_the_warm_up_start`] with the end of the warm-up, and the OCR
/// read of its next key.
fn harness_with_an_ocr_read() -> (Harness, ScreenReadId) {
    let mut harness = harness_after_the_warm_up_start(&[Delivery::OcrWaitEnded]);
    let ocr_read = ocr_read_of_the_next_key(&mut harness);
    (harness, ocr_read)
}

/// Gives the controller the answer to `read` with one line of `words` words.
fn answer_with_words(harness: &mut Harness, read: ScreenReadId, words: usize) {
    let line = ScreenLine {
        text: "word ".repeat(words),
        frame: ScreenRect {
            left: 10,
            top: 10,
            right: 400,
            bottom: 30,
        },
        confidence: Confidence::CERTAIN,
    };
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: Some(ScreenText {
                lines: vec![line],
                ..ScreenText::default()
            }),
            cursor: None,
        }),
        &mut harness.shell,
    );
}

/// Presses a key that must read the tree of the window, gives that read no lines, and returns the
/// OCR read that follows.
fn ocr_read_of_the_next_key(harness: &mut Harness) -> ScreenReadId {
    let tree_read = key_read(harness, Key::Char('o')).expect("the key reads the screen");
    answer_without_lines(harness, tree_read);
    started_ocr_read(harness)
}

/// The OCR read that the controller started since the test took its calls.
fn started_ocr_read(harness: &mut Harness) -> ScreenReadId {
    harness
        .take_calls()
        .into_iter()
        .find_map(|call| match call {
            Call::ReadScreen(read, ScreenSource::Ocr(_)) => Some(read),
            _ => None,
        })
        .expect("the controller starts an OCR read")
}

#[test]
fn key_after_the_end_of_an_ocr_wait_reads_nothing_when_the_ocr_gave_lines_before() {
    let (mut harness, ocr_read) = harness_with_an_ocr_read();
    answer_with_words(&mut harness, ocr_read, 3);

    end_ocr_wait(&mut harness);
    let read = key_read(&mut harness, Key::Char('!'));

    assert_eq!(read, None);
}

#[test]
fn key_after_the_end_of_an_ocr_wait_reads_again_when_only_the_tree_gave_some_words() {
    let mut harness = harness_after_the_warm_up_start(&[Delivery::OcrWaitEnded]);
    let tree_read = key_read(&mut harness, Key::Char('i')).expect("the key after the warm-up reads");
    answer_with_words(&mut harness, tree_read, 3);
    let ocr_read = started_ocr_read(&mut harness);
    answer_without_lines(&mut harness, ocr_read);

    end_ocr_wait(&mut harness);
    let read = key_read(&mut harness, Key::Char('!'));

    assert!(read.is_some());
}

#[test]
fn session_whose_ocr_never_answers_reads_again_after_at_most_two_ocr_waits() {
    let (mut harness, first) = harness_with_an_ocr_read();
    answer_without_lines(&mut harness, first);
    end_ocr_wait(&mut harness);
    let second = ocr_read_of_the_next_key(&mut harness);
    answer_without_lines(&mut harness, second);

    end_ocr_wait(&mut harness);
    let read = key_read(&mut harness, Key::Char('!'));

    assert_eq!(read, None);
}

#[test]
fn ocr_answer_lets_a_later_ocr_wait_read_the_screen_again() {
    let (mut harness, first) = harness_with_an_ocr_read();
    answer_without_lines(&mut harness, first);
    end_ocr_wait(&mut harness);
    let second = ocr_read_of_the_next_key(&mut harness);
    answer_with_words(&mut harness, second, 3);
    harness.scroll();
    let third = ocr_read_of_the_next_key(&mut harness);
    answer_without_lines(&mut harness, third);

    end_ocr_wait(&mut harness);
    let read = key_read(&mut harness, Key::Char('!'));

    assert!(read.is_some());
}

fn end_ocr_wait(harness: &mut Harness) {
    harness
        .controller
        .on_delivery(Delivery::OcrWaitEnded, &mut harness.shell);
}

#[test]
fn key_after_a_later_ocr_warm_up_reads_the_screen_again_when_the_ocr_answered_before_its_end() {
    let (mut harness, ocr_read) = harness_with_an_ocr_read();
    answer_without_lines(&mut harness, ocr_read);
    let read_during_the_warm_up = key_read(&mut harness, Key::Char('!'));

    end_ocr_wait(&mut harness);
    let read_after_the_warm_up = key_read(&mut harness, Key::Char('?'));

    assert_eq!(read_during_the_warm_up, None);
    assert!(read_after_the_warm_up.is_some());
}

#[test]
fn key_after_a_later_ocr_warm_up_reads_nothing_when_the_ocr_answered_after_its_end() {
    let (mut harness, ocr_read) = harness_with_an_ocr_read();

    end_ocr_wait(&mut harness);
    answer_without_lines(&mut harness, ocr_read);
    let read = key_read(&mut harness, Key::Char('!'));

    assert_eq!(read, None);
}

#[test]
fn key_after_a_scroll_reads_the_screen_again() {
    let mut harness = Harness::new(Settings::default());
    harness.focus_text_field_of("com.apple.mail", "Mail");
    let read = key_read(&mut harness, Key::Char('H')).expect("the first key reads the screen");
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: Some(ScreenText::default()),
            cursor: None,
        }),
        &mut harness.shell,
    );
    let read_without_scroll = key_read(&mut harness, Key::Char('i'));

    harness.scroll();
    let read_after_scroll = key_read(&mut harness, Key::Char('!'));

    assert_eq!(read_without_scroll, None);
    assert!(read_after_scroll.is_some());
}

/// Scrolls in the focused field, stops the scroll, and returns the reads of the screen that the
/// stop started.
fn scroll_stop_reads(harness: &mut Harness) -> Vec<(ScreenReadId, ScreenSource)> {
    harness.scroll();
    harness.take_calls();
    harness
        .controller
        .on_timer(Timer::ScrollSettle, &mut harness.shell);
    harness
        .take_calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::ReadScreen(read, source) => Some((read, source)),
            _ => None,
        })
        .collect()
}

#[test]
fn scroll_starts_the_timer_of_its_stop_again() {
    let mut harness = Harness::new(Settings::default());
    harness.focus_text_field_of("com.tinyspeck.slackmacgap", "Slack");
    harness.scroll();
    harness.take_calls();

    harness.scroll();

    assert_eq!(
        harness.take_calls(),
        vec![Call::StartTimer(Timer::ScrollSettle, SCROLL_SETTLE_DELAY)]
    );
}

#[test]
fn stop_of_a_scroll_in_a_chat_or_an_email_app_reads_the_tree_once() {
    let places = [("com.tinyspeck.slackmacgap", "Slack"), ("com.apple.mail", "Mail")];

    let sources = places.map(|(app_id, app_name)| {
        let mut harness = Harness::new(Settings::default());
        harness.focus_text_field_of(app_id, app_name);
        scroll_stop_reads(&mut harness)
            .into_iter()
            .map(|(_, source)| source)
            .collect::<Vec<_>>()
    });

    assert_eq!(sources, [[WINDOW_TREE_READ], [WINDOW_TREE_READ]]);
}

#[test]
fn stop_of_a_scroll_reads_no_screen_in_another_place_or_where_the_screen_text_is_off() {
    let mail_off = Settings {
        screen_text: ScreenTextSettings {
            apps: vec![mail_app(false)],
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    };
    let places = [
        (Settings::default(), "com.apple.TextEdit", "TextEdit"),
        (mail_off, "com.apple.mail", "Mail"),
    ];

    let reads = places.map(|(settings, app_id, app_name)| {
        let mut harness = Harness::new(settings);
        harness.focus_text_field_of(app_id, app_name);
        scroll_stop_reads(&mut harness)
    });

    assert_eq!(reads, [Vec::new(), Vec::new()]);
}

#[test]
fn key_after_the_read_of_a_scroll_stop_reads_the_screen_no_more() {
    let mut harness = Harness::new(Settings::default());
    harness.focus_text_field_of("com.apple.mail", "Mail");
    let read = key_read(&mut harness, Key::Char('H')).expect("the first key reads the screen");
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: Some(ScreenText::default()),
            cursor: None,
        }),
        &mut harness.shell,
    );
    let [(stop_read, _)] = scroll_stop_reads(&mut harness)[..] else {
        panic!("the stop of the scroll reads the screen");
    };
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: stop_read,
            text: Some(ScreenText::default()),
            cursor: None,
        }),
        &mut harness.shell,
    );

    let read_after_stop = key_read(&mut harness, Key::Char('i'));

    assert_eq!(read_after_stop, None);
}

/// The fields of Mail that get no suggestions: the address field and a search field.
fn mail_fields_without_suggestions() -> [Surroundings; 2] {
    let mail = Surroundings {
        app_id: Some("com.apple.mail".to_owned()),
        app_name: Some("Mail".to_owned()),
        field_text: Some(FieldText::default()),
        ..Surroundings::default()
    };
    [
        Surroundings {
            field_labels: FieldLabels {
                caption: Some("To:".to_owned()),
                ..FieldLabels::default()
            },
            ..mail.clone()
        },
        Surroundings {
            is_search_field: true,
            ..mail
        },
    ]
}

#[test]
fn settled_input_reads_no_screen_in_a_field_without_suggestions() {
    let reads = mail_fields_without_suggestions().map(|surroundings| {
        let mut harness = Harness::new(Settings::default());
        harness.shell.surroundings = surroundings;
        harness.settle_input();
        harness
            .take_calls()
            .into_iter()
            .filter(|call| matches!(call, Call::ReadScreen(..)))
            .count()
    });

    assert_eq!(reads, [0, 0]);
}

#[test]
fn first_key_reads_no_screen_in_a_field_without_suggestions() {
    let reads = mail_fields_without_suggestions().map(|surroundings| {
        let mut harness = Harness::new(Settings::default());
        harness.shell.surroundings = surroundings;
        key_read(&mut harness, Key::Char('H'))
    });

    assert_eq!(reads, [None, None]);
}

#[test]
fn stop_of_a_scroll_reads_no_screen_in_a_field_without_suggestions() {
    let reads = mail_fields_without_suggestions().map(|surroundings| {
        let mut harness = Harness::new(Settings::default());
        harness.shell.surroundings = surroundings;
        scroll_stop_reads(&mut harness)
    });

    assert_eq!(reads, [Vec::new(), Vec::new()]);
}

#[test]
fn each_screen_read_starts_its_deadline() {
    let mut harness = Harness::new(Settings::default());
    harness.focus_text_field_of("com.apple.mail", "Mail");

    harness.settle_input();

    assert_eq!(
        harness.take_calls().first(),
        Some(&Call::StartTimer(Timer::ScreenReadDeadline, SCREEN_READ_DEADLINE))
    );
}

/// A harness in Mail that prepares the prompt on focus, where the first key started a read of the
/// screen that the shell never answers.
fn harness_with_an_unanswered_session_read() -> Harness {
    let mut harness = Harness::new(Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        ..Settings::default()
    });
    harness.focus_text_field_of("com.apple.mail", "Mail");
    key_read(&mut harness, Key::Char('H')).expect("the first key reads the screen");
    harness
}

#[test]
fn deadline_of_an_unanswered_read_notes_the_read() {
    let mut harness = harness_with_an_unanswered_session_read();

    harness.run_out_screen_read_deadline();

    assert!(
        harness
            .take_calls()
            .iter()
            .any(|call| matches!(call, Call::UnansweredScreenRead(ScreenSource::Accessibility(_))))
    );
}

/// Settles the input, and returns how many reads of the screen the controller started.
fn settled_input_reads(harness: &mut Harness) -> usize {
    harness.settle_input();
    harness
        .take_calls()
        .into_iter()
        .filter(|call| matches!(call, Call::ReadScreen(..)))
        .count()
}

#[test]
fn settled_input_after_the_deadline_of_an_unanswered_read_reads_the_screen_again() {
    let mut harness = harness_with_an_unanswered_session_read();
    let reads_while_waiting = settled_input_reads(&mut harness);
    harness.run_out_screen_read_deadline();
    harness.take_calls();

    let reads_after_the_deadline = settled_input_reads(&mut harness);

    assert_eq!([reads_while_waiting, reads_after_the_deadline], [0, 1]);
}

#[test]
fn deadline_of_an_unanswered_read_prepares_the_prompt() {
    let mut harness = Harness::new(Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        ..Settings::default()
    });
    harness.focus_text_field_of("com.apple.mail", "Mail");
    harness.settle_input_to_read_screen();

    harness.run_out_screen_read_deadline();

    assert_eq!(
        harness.last_request(),
        Some(preparation_request(
            &["Where I am typing: Format: email; App: Mail"],
            ""
        ))
    );
}

#[test]
fn deadline_after_the_answer_does_nothing() {
    let mut harness = Harness::new(Settings::default());
    harness.focus_text_field_of("com.apple.mail", "Mail");
    let read = harness.settle_input_to_read_screen();
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: Some(ScreenText::default()),
            cursor: None,
        }),
        &mut harness.shell,
    );
    harness.take_calls();

    harness.run_out_screen_read_deadline();

    assert_eq!(harness.take_calls(), Vec::new());
}
