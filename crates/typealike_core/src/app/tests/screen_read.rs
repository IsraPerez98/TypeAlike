//! Tests of the screen reads that the app starts and the answers that it uses.

use super::fixtures::{FakeDesktop, MAIL, TextField, app_preparing_on_first_key, app_preparing_on_focus};
use crate::app::{App, SettledWork, TrayCommand};
use crate::desktop::{
    Confidence, Field, OcrAvailability, OcrRead, OcrStart, ReadArea, ScreenLine, ScreenRead, ScreenReadId,
    ScreenRect, ScreenSource, ScreenText, TreeRead,
};
use crate::engine::Reaction;
use crate::history::HistoryEntry;
use crate::key::{Key, Press};
use crate::settings::{
    HistoryAccess, PersonalizationSettings, PromptPreparation, ScreenTextAccess, ScreenTextSettings, Settings,
};
use crate::test_support::{WINDOW_TREE_READ, completion, mail_app, preparation_request, suggestion_request};

const MAIL_WITH_OCR: TextField = TextField {
    ocr: OcrAvailability::Ready,
    ocr_start: OcrStart::AfterWarmUp,
    ..MAIL
};

fn screen_read(app: &mut App) -> ScreenReadId {
    match app.on_input_settled(&MAIL) {
        Some(SettledWork::ReadScreen {
            read,
            source: ScreenSource::Accessibility(_),
        }) => read,
        work => panic!("a settled text field reads the screen: {work:?}"),
    }
}

/// Starts the read of the screen for the session of the last key, and returns its id.
fn session_read(app: &mut App) -> ScreenReadId {
    match app.start_session_screen_read(&MAIL) {
        Some(SettledWork::ReadScreen { read, .. }) => read,
        work => panic!("the first key reads the screen: {work:?}"),
    }
}

/// Answers `read` without lines in a field where the OCR can run, and returns the id of the OCR
/// read that the answer starts.
fn ocr_read(app: &mut App, read: ScreenReadId) -> ScreenReadId {
    match app.on_screen_read(answer(read), &MAIL_WITH_OCR) {
        Some(SettledWork::ReadScreen { read: ocr, .. }) => ocr,
        work => panic!("an answer without lines starts an OCR read: {work:?}"),
    }
}

fn answer(read: ScreenReadId) -> ScreenRead {
    ScreenRead {
        id: read,
        text: Some(ScreenText::default()),
        cursor: None,
    }
}

#[test]
fn settled_text_field_reads_the_screen_with_each_preparation() {
    let mut first_key = App::new();
    let mut on_focus = app_preparing_on_focus();

    let works = [&mut first_key, &mut on_focus].map(|app| app.on_input_settled(&MAIL));

    assert!(
        works
            .iter()
            .all(|work| matches!(work, Some(SettledWork::ReadScreen { .. }))),
        "{works:?}"
    );
}

#[test]
fn settled_field_without_text_reads_no_screen() {
    let mut app = app_preparing_on_first_key();

    let work = app.on_input_settled(&FakeDesktop(Field::Open));

    assert_eq!(work, None);
}

/// A field that shows its text only on the screen, as a terminal does.
const TERMINAL: TextField = TextField {
    has_readable_text: false,
    has_unreadable_text: true,
    shows_text_only_on_screen: true,
    ..MAIL_WITH_OCR
};

fn source_of(work: Option<&SettledWork>) -> Option<ScreenSource> {
    match work {
        Some(SettledWork::ReadScreen { source, .. }) => Some(*source),
        _ => None,
    }
}

const FIELD_OCR: ScreenSource = ScreenSource::Ocr(OcrRead {
    area: ReadArea::Field,
});
const FIELD_TREE_READ: ScreenSource = ScreenSource::Accessibility(TreeRead {
    area: ReadArea::Field,
});

#[test]
fn settled_field_that_shows_its_text_only_on_the_screen_reads_the_screen() {
    let mut app = app_preparing_on_first_key();

    let work = app.on_input_settled(&TERMINAL);

    assert!(matches!(work, Some(SettledWork::ReadScreen { .. })), "{work:?}");
}

#[test]
fn field_that_shows_its_text_only_on_the_screen_reads_with_the_ocr_at_once_when_the_ocr_needs_no_warm_up() {
    let without_warm_up = TextField {
        ocr_start: OcrStart::Immediate,
        ..TERMINAL
    };
    let text_field = TextField {
        ocr_start: OcrStart::Immediate,
        ..MAIL_WITH_OCR
    };
    let without_ocr = TextField {
        ocr: OcrAvailability::Unsupported,
        ..without_warm_up
    };

    let sources = [without_warm_up, text_field, without_ocr]
        .map(|field| source_of(app_preparing_on_first_key().on_input_settled(&field).as_ref()));

    assert_eq!(
        sources,
        [Some(FIELD_OCR), Some(WINDOW_TREE_READ), Some(FIELD_TREE_READ)]
    );
}

#[test]
fn field_that_shows_its_text_only_on_the_screen_reads_the_tree_until_the_ocr_warm_up_ends() {
    let mut app = app_preparing_on_first_key();
    let before_warm_up = app.on_input_settled(&TERMINAL);
    let Some(SettledWork::ReadScreen { read, .. }) = before_warm_up else {
        panic!("a settled field reads the screen: {before_warm_up:?}");
    };
    let warm_up_started = app.start_ocr_warm_up(&answer(read), &TERMINAL);
    app.on_screen_read(answer(read), &TERMINAL);
    let during_warm_up = app.on_input_settled(&TERMINAL);
    app.on_ocr_wait_end();
    let third_settle = app.on_input_settled(&TERMINAL);

    let after_warm_up = app.on_input_settled(&TERMINAL);

    assert!(warm_up_started);
    assert_eq!(third_settle, Some(SettledWork::Wait));
    assert_eq!(
        [
            source_of(before_warm_up.as_ref()),
            source_of(during_warm_up.as_ref()),
            source_of(after_warm_up.as_ref())
        ],
        [Some(FIELD_TREE_READ), Some(FIELD_TREE_READ), Some(FIELD_OCR)]
    );
}

#[test]
fn session_in_a_field_that_shows_its_text_only_on_the_screen_reads_with_the_ocr_at_its_first_key() {
    let without_warm_up = TextField {
        ocr_start: OcrStart::Immediate,
        ..TERMINAL
    };
    let mut app = App::new();
    app.on_key(Key::Char('H'), Press::First, &without_warm_up);

    let work = app.start_session_screen_read(&without_warm_up);

    assert_eq!(source_of(work.as_ref()), Some(FIELD_OCR));
}

#[test]
fn session_in_a_field_that_shows_its_text_only_on_the_screen_reads_at_the_first_key() {
    let mut app = App::new();
    app.on_key(Key::Char('H'), Press::First, &TERMINAL);

    let work = app.start_session_screen_read(&TERMINAL);

    assert!(matches!(work, Some(SettledWork::ReadScreen { .. })), "{work:?}");
}

#[test]
fn settled_password_field_and_control_read_no_screen() {
    let works = [Field::Excluded, Field::Control]
        .map(|field| App::new().on_input_settled(&TextField { field, ..MAIL }));

    assert_eq!(works, [None, None]);
}

#[test]
fn settled_field_of_a_password_manager_reads_no_screen() {
    let mut app = app_preparing_on_first_key();

    let work = app.on_input_settled(&TextField {
        app_id: "com.1password.1password",
        ..MAIL
    });

    assert_eq!(work, None);
}

#[test]
fn screen_text_off_prepares_on_focus_at_once() {
    let mut app = App::new();
    app.use_settings(&Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        screen_text: ScreenTextSettings {
            access: ScreenTextAccess::Denied,
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    });

    let work = app.on_input_settled(&MAIL);

    assert_eq!(
        work,
        Some(SettledWork::Prepare(preparation_request(
            &["Where I am typing: Format: email"],
            ""
        )))
    );
}

fn answer_with(read: ScreenReadId, line: &str) -> ScreenRead {
    ScreenRead {
        id: read,
        text: Some(ScreenText {
            lines: vec![ScreenLine {
                text: line.to_owned(),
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
        }),
        cursor: None,
    }
}

#[test]
fn settled_input_during_a_session_without_screen_text_reads_the_screen() {
    let mut app = App::new();
    app.on_key(Key::Char('H'), Press::First, &MAIL);

    let work = app.on_input_settled(&MAIL);

    assert!(matches!(work, Some(SettledWork::ReadScreen { .. })), "{work:?}");
}

#[test]
fn settled_input_during_a_session_with_its_screen_text_reads_no_screen() {
    let mut app = App::new();
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    let read = session_read(&mut app);
    app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    let work = app.on_input_settled(&MAIL);

    assert_eq!(work, None);
}

#[test]
fn first_key_starts_a_read_when_the_session_uses_stored_text() {
    let mut app = App::new();
    let read = screen_read(&mut app);
    app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);
    app.on_key(Key::Char('H'), Press::First, &MAIL);

    let work = app.start_session_screen_read(&MAIL);

    assert!(
        matches!(
            work,
            Some(SettledWork::ReadScreen {
                source: ScreenSource::Accessibility(_),
                ..
            })
        ),
        "{work:?}"
    );
}

#[test]
fn session_without_stored_text_reads_at_the_first_key() {
    let mut app = App::new();
    app.on_key(Key::Char('H'), Press::First, &MAIL);

    let work = app.start_session_screen_read(&MAIL);

    assert!(
        matches!(
            work,
            Some(SettledWork::ReadScreen {
                source: ScreenSource::Accessibility(_),
                ..
            })
        ),
        "{work:?}"
    );
}

#[test]
fn no_read_starts_at_the_first_key_in_an_app_that_is_off() {
    let mut app = App::new();
    app.use_settings(&Settings {
        screen_text: ScreenTextSettings {
            apps: vec![mail_app(false)],
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    });
    app.on_key(Key::Char('H'), Press::First, &MAIL);

    let work = app.start_session_screen_read(&MAIL);

    assert_eq!(work, None);
}

#[test]
fn no_read_starts_at_the_first_key_in_a_field_without_readable_text() {
    let mut app = App::new();
    app.on_key(
        Key::Char('H'),
        Press::First,
        &TextField {
            has_readable_text: false,
            ..MAIL
        },
    );

    let work = app.start_session_screen_read(&MAIL);

    assert_eq!(work, None);
}

#[test]
fn no_read_starts_without_a_session() {
    let mut app = App::new();

    let work = app.start_session_screen_read(&MAIL);

    assert_eq!(work, None);
}

#[test]
fn settled_input_during_a_session_prepares_nothing() {
    let mut app = App::new();
    app.use_settings(&Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        screen_text: ScreenTextSettings {
            access: ScreenTextAccess::Denied,
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    });
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    app.on_completion(completion(""));

    let work = app.on_input_settled(&MAIL);

    assert_eq!(work, None);
}

#[test]
fn answer_during_a_session_prepares_its_prompt_with_the_screen_text() {
    let mut app = app_preparing_on_focus();
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    app.on_completion(completion(""));
    let read = screen_read(&mut app);

    let request = app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    assert_eq!(
        request,
        Some(SettledWork::Prepare(preparation_request(
            &[
                "Where I am typing: Format: email",
                "Above the field on my screen:\nDinner at 7?",
                "The last line above the field on my screen:\nDinner at 7?"
            ],
            "H"
        )))
    );
}

/// The request for a suggestion after `text_before` in the mail field, with `line` above the field.
fn suggestion_below(line: &str, text_before: &str) -> SettledWork {
    let above = format!("Above the field on my screen:\n{line}");
    let last_line = format!("The last line above the field on my screen:\n{line}");
    SettledWork::Suggest(Reaction::Request(suggestion_request(
        &["Where I am typing: Format: email", &above, &last_line],
        text_before,
    )))
}

#[test]
fn answer_that_changes_the_prompt_of_a_running_suggestion_asks_for_it_again() {
    let mut app = app_preparing_on_first_key();
    let stored = screen_read(&mut app);
    app.on_screen_read(answer_with(stored, "Lunch at 1?"), &MAIL);
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    let read = session_read(&mut app);

    let work = app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    assert_eq!(work, Some(suggestion_below("Dinner at 7?", "H")));
}

/// An answer with `status` in the header of a chat, and the same message just above the field.
fn answer_with_status(read: ScreenReadId, status: &str) -> ScreenRead {
    let mut answer = answer_with(read, "Dinner at 7?");
    if let Some(text) = &mut answer.text {
        text.lines.insert(
            0,
            ScreenLine {
                text: status.to_owned(),
                confidence: Confidence::CERTAIN,
                frame: ScreenRect {
                    left: 0,
                    top: 20,
                    right: 500,
                    bottom: 40,
                },
            },
        );
    }
    answer
}

/// The preparation of the prompt after `text_before` in the mail field, below `status` and the
/// message of [`answer_with_status`].
fn preparation_below_status(status: &str, text_before: &str) -> SettledWork {
    let above = format!("Above the field on my screen:\n{status}\nDinner at 7?");
    SettledWork::Prepare(preparation_request(
        &[
            "Where I am typing: Format: email",
            &above,
            "The last line above the field on my screen:\nDinner at 7?",
        ],
        text_before,
    ))
}

/// Returns an app where the user typed `H` below "Ana, last seen today", and then the read of the
/// session found "Ana, online" there.
fn app_with_waiting_status() -> App {
    let mut app = app_preparing_on_focus();
    let stored = screen_read(&mut app);
    app.on_screen_read(answer_with_status(stored, "Ana, last seen today"), &MAIL);
    app.on_completion(completion(""));
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    let read = session_read(&mut app);
    app.on_screen_read(answer_with_status(read, "Ana, online"), &MAIL);
    app
}

#[test]
fn settle_prepares_the_prompt_with_the_few_new_words_and_keeps_the_shown_suggestion() {
    let mut app = app_with_waiting_status();
    app.on_completion(completion("ello"));

    let work = app.on_input_settled(&MAIL);
    app.on_completion(completion(""));
    let next_key = app.on_key(Key::Char('e'), Press::First, &MAIL);

    assert_eq!(
        (work, next_key),
        (
            Some(preparation_below_status("Ana, online", "H")),
            Reaction::Show("llo".to_owned())
        )
    );
}

#[test]
fn few_new_words_wait_for_the_settle_after_the_running_suggestion() {
    let mut app = app_with_waiting_status();

    let during = app.on_input_settled(&MAIL);
    app.on_completion(completion("ello"));
    let after = app.on_input_settled(&MAIL);

    assert_eq!(
        (during, after),
        (None, Some(preparation_below_status("Ana, online", "H")))
    );
}

#[test]
fn few_new_words_after_the_settle_change_the_prompt_at_once() {
    let mut app = app_preparing_on_focus();
    let stored = screen_read(&mut app);
    app.on_screen_read(answer_with_status(stored, "Ana, last seen today"), &MAIL);
    app.on_completion(completion(""));
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    app.on_completion(completion(""));
    let read = session_read(&mut app);
    app.on_input_settled(&MAIL);

    let work = app.on_screen_read(answer_with_status(read, "Ana, online"), &MAIL);

    assert_eq!(work, Some(preparation_below_status("Ana, online", "H")));
}

#[test]
fn answer_that_changes_the_prompt_of_a_shown_suggestion_asks_for_it_again() {
    let mut app = app_preparing_on_first_key();
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    app.on_completion(completion("ello"));
    let read = session_read(&mut app);

    let work = app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    assert_eq!(work, Some(suggestion_below("Dinner at 7?", "H")));
}

#[test]
fn answer_that_changes_the_prompt_in_a_paused_field_asks_for_no_suggestion() {
    let mut app = app_preparing_on_first_key();
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    let read = session_read(&mut app);
    app.on_completion(completion("ello"));
    app.on_key(Key::Escape, Press::First, &MAIL);

    let work = app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    assert_eq!(work, None);
}

#[test]
fn answer_that_keeps_the_prompt_asks_for_no_suggestion_again() {
    let mut app = app_preparing_on_first_key();
    let stored = screen_read(&mut app);
    app.on_screen_read(answer_with(stored, "Dinner at 7?"), &MAIL);
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    let read = session_read(&mut app);

    let work = app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    assert_eq!(work, None);
}

#[test]
fn answer_that_changes_the_prompt_after_a_key_that_took_the_suggestion_asks_for_no_suggestion_again() {
    let mut app = app_preparing_on_first_key();
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    app.on_completion(completion("ello"));
    app.on_key(Key::Char('e'), Press::First, &MAIL);
    let read = session_read(&mut app);

    let work = app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    assert_eq!(work, None);
}

#[test]
fn answer_to_the_screen_read_prepares_on_focus() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);

    let request = app.on_screen_read(answer(read), &MAIL);

    assert_eq!(
        request,
        Some(SettledWork::Prepare(preparation_request(
            &["Where I am typing: Format: email"],
            ""
        )))
    );
}

#[test]
fn answer_to_the_screen_read_prepares_nothing_before_the_first_key() {
    let mut app = app_preparing_on_first_key();
    let read = screen_read(&mut app);

    let request = app.on_screen_read(answer(read), &MAIL);

    assert_eq!(request, None);
}

fn app_with_earlier_writing(history: HistoryAccess, app_id: &str) -> App {
    let mut app = App::new();
    app.use_settings(&Settings {
        personalization: PersonalizationSettings {
            history,
            ..PersonalizationSettings::default()
        },
        prompt_preparation: PromptPreparation::OnFirstKey,
        ..Settings::default()
    });
    app.use_history(vec![HistoryEntry {
        text: "Dear Ana, the report is ready.".to_owned(),
        app_id: app_id.to_owned(),
        domain: None,
        written_at: None,
        reply_to: Vec::new(),
        typing_context: None,
    }]);
    app
}

#[test]
fn answer_to_the_screen_read_prepares_a_place_with_earlier_writing_before_the_first_key() {
    let mut app = app_with_earlier_writing(HistoryAccess::On, "com.apple.mail");
    let read = screen_read(&mut app);

    let request = app.on_screen_read(answer(read), &MAIL);

    assert_eq!(
        request,
        Some(SettledWork::Prepare(preparation_request(
            &[
                "Where I am typing: Format: email",
                "My earlier writing:\n“Dear Ana, the report is ready.\n”"
            ],
            ""
        )))
    );
}

#[test]
fn answer_to_the_screen_read_prepares_nothing_in_a_place_without_earlier_writing() {
    let mut app = app_with_earlier_writing(HistoryAccess::On, "com.apple.Notes");
    let read = screen_read(&mut app);

    let request = app.on_screen_read(answer(read), &MAIL);

    assert_eq!(request, None);
}

#[test]
fn earlier_writing_that_is_off_prepares_nothing_before_the_first_key() {
    let mut app = app_with_earlier_writing(HistoryAccess::Off, "com.apple.mail");
    let read = screen_read(&mut app);

    let request = app.on_screen_read(answer(read), &MAIL);

    assert_eq!(request, None);
}

#[test]
fn answer_after_a_lost_context_is_dropped() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);
    app.on_context_lost();

    let request = app.on_screen_read(answer(read), &MAIL);

    assert_eq!(request, None);
}

#[test]
fn answer_without_lines_starts_an_ocr_read() {
    let mut app = App::new();
    let read = screen_read(&mut app);

    let work = app.on_screen_read(answer(read), &MAIL_WITH_OCR);

    assert!(
        matches!(
            work,
            Some(SettledWork::ReadScreen {
                source: ScreenSource::Ocr(_),
                ..
            })
        ),
        "{work:?}"
    );
}

/// The step of the warm-up of the OCR before an answer that needs an OCR.
#[derive(Clone, Copy)]
enum WarmUp {
    NotStarted,
    Started,
    Ended,
}

/// Whether an answer without lines starts an OCR read at the step `warm_up` of the warm-up.
fn starts_ocr_read_at(warm_up: WarmUp) -> bool {
    let mut app = App::new();
    app.use_settings(&Settings::default());
    let read = screen_read(&mut app);
    let answer = answer(read);
    if !matches!(warm_up, WarmUp::NotStarted) {
        app.start_ocr_warm_up(&answer, &MAIL_WITH_OCR);
    }
    if matches!(warm_up, WarmUp::Ended) {
        app.on_ocr_wait_end();
    }
    matches!(
        app.on_screen_read(answer, &MAIL_WITH_OCR),
        Some(SettledWork::ReadScreen {
            source: ScreenSource::Ocr(_),
            ..
        })
    )
}

#[test]
fn ocr_reads_nothing_while_its_warm_up_runs() {
    let steps = [WarmUp::NotStarted, WarmUp::Started, WarmUp::Ended];

    let reads = steps.map(starts_ocr_read_at);

    assert_eq!(reads, [true, false, true]);
}

#[test]
fn ocr_warm_up_starts_once_after_an_answer_that_needs_an_ocr() {
    let mut app = App::new();
    app.use_settings(&Settings::default());
    let read = screen_read(&mut app);
    let message = "word ".repeat(40);
    let immediate_ocr = TextField {
        ocr_start: OcrStart::Immediate,
        ..MAIL_WITH_OCR
    };

    let starts = [
        app.start_ocr_warm_up(&answer_with(read, &message), &MAIL_WITH_OCR),
        app.start_ocr_warm_up(&answer(read), &MAIL),
        app.start_ocr_warm_up(&answer(read), &immediate_ocr),
        app.start_ocr_warm_up(&answer(read), &MAIL_WITH_OCR),
        app.start_ocr_warm_up(&answer(read), &MAIL_WITH_OCR),
    ];

    assert_eq!(starts, [false, false, false, true, false]);
}

#[test]
fn read_of_the_tree_keeps_the_area_of_the_ocr() {
    let places = [
        MAIL_WITH_OCR,
        TextField {
            app_id: "com.google.Chrome",
            domain: Some("shop.example"),
            ..MAIL_WITH_OCR
        },
        TextField {
            app_id: "com.apple.TextEdit",
            ..MAIL_WITH_OCR
        },
    ];

    let sources = places.map(|place| source_of(App::new().on_input_settled(&place).as_ref()));

    assert_eq!(
        sources,
        [ReadArea::Window, ReadArea::Content, ReadArea::Content]
            .map(|area| Some(ScreenSource::Accessibility(TreeRead { area })))
    );
}

/// Returns the area of the OCR read that an answer without lines starts in `place`.
fn ocr_area_in(place: &TextField) -> Option<ReadArea> {
    let mut app = App::new();
    let Some(SettledWork::ReadScreen { read, .. }) = app.on_input_settled(place) else {
        return None;
    };
    match app.on_screen_read(answer(read), place) {
        Some(SettledWork::ReadScreen {
            source: ScreenSource::Ocr(ocr),
            ..
        }) => Some(ocr.area),
        _ => None,
    }
}

#[test]
fn ocr_read_covers_the_whole_window_only_in_a_chat_or_an_email_app() {
    let places = [
        MAIL_WITH_OCR,
        TextField {
            app_id: "com.tinyspeck.slackmacgap",
            ..MAIL_WITH_OCR
        },
        TextField {
            app_id: "com.google.Chrome",
            domain: Some("shop.example"),
            ..MAIL_WITH_OCR
        },
        TextField {
            app_id: "com.google.Chrome",
            domain: Some("mail.google.com"),
            ..MAIL_WITH_OCR
        },
        TextField {
            app_id: "com.apple.TextEdit",
            ..MAIL_WITH_OCR
        },
    ];

    let areas = places.each_ref().map(ocr_area_in);

    assert_eq!(
        areas,
        [
            Some(ReadArea::Window),
            Some(ReadArea::Window),
            Some(ReadArea::Content),
            Some(ReadArea::Content),
            Some(ReadArea::Content),
        ]
    );
}

#[test]
fn answer_with_few_words_starts_an_ocr_read() {
    let mut app = App::new();
    let read = screen_read(&mut app);

    let work = app.on_screen_read(
        answer_with(read, "EXPLORER RELEASE.md 1 5 OUTLINE"),
        &MAIL_WITH_OCR,
    );

    assert!(
        matches!(
            work,
            Some(SettledWork::ReadScreen {
                source: ScreenSource::Ocr(_),
                ..
            })
        ),
        "{work:?}"
    );
}

#[test]
fn answer_with_enough_words_starts_no_ocr_read() {
    let mut app = app_preparing_on_first_key();
    let read = screen_read(&mut app);
    let message = "word ".repeat(40);

    let work = app.on_screen_read(answer_with(read, &message), &MAIL_WITH_OCR);

    assert_eq!(work, None);
}

#[test]
fn answer_with_enough_words_starts_an_ocr_read_in_a_field_that_hides_its_text() {
    let mut app = App::new();
    let read = screen_read(&mut app);
    let editor = TextField {
        has_unreadable_text: true,
        ..MAIL_WITH_OCR
    };

    let work = app.on_screen_read(answer_with(read, &"word ".repeat(40)), &editor);

    assert!(
        matches!(
            work,
            Some(SettledWork::ReadScreen {
                source: ScreenSource::Ocr(_),
                ..
            })
        ),
        "{work:?}"
    );
}

#[test]
fn ocr_line_of_the_caret_in_a_field_that_hides_its_text_goes_into_the_prompt() {
    let mut app = app_preparing_on_focus();
    let editor = TextField {
        has_unreadable_text: true,
        ..MAIL_WITH_OCR
    };
    let read = screen_read(&mut app);
    let Some(SettledWork::ReadScreen { read: ocr, .. }) = app.on_screen_read(answer(read), &editor) else {
        panic!("a field that hides its text reads the screen with an OCR");
    };
    let line = |text: &str, top: i32| ScreenLine {
        text: text.to_owned(),
        confidence: Confidence::CERTAIN,
        frame: ScreenRect {
            left: 0,
            top,
            right: 500,
            bottom: top + 20,
        },
    };
    let ocr_answer = ScreenRead {
        id: ocr,
        text: Some(ScreenText {
            lines: vec![
                line("49. Parking is free after six.", 170),
                line("The build is 2.4.0-rc3, and QA signs off on", 210),
            ],
            caret: None,
            field: ScreenRect {
                left: 0,
                top: 200,
                right: 500,
                bottom: 240,
            },
        }),
        cursor: None,
    };

    let work = app.on_screen_read(ocr_answer, &editor);

    assert_eq!(
        work,
        Some(SettledWork::Prepare(preparation_request(
            &[
                "Where I am typing: Format: email",
                "Above the field on my screen:\n49. Parking is free after six.\nThe build is 2.4.0-rc3, and QA signs off on",
                "The last line above the field on my screen:\nThe build is 2.4.0-rc3, and QA signs off on"
            ],
            ""
        )))
    );
}

#[test]
fn answer_of_the_ocr_without_lines_keeps_the_lines_of_the_tree() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);
    let Some(SettledWork::ReadScreen { read: ocr, .. }) =
        app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL_WITH_OCR)
    else {
        panic!("an answer with few words starts an OCR read");
    };

    let work = app.on_screen_read(answer(ocr), &MAIL_WITH_OCR);

    assert_eq!(
        work,
        Some(SettledWork::Prepare(preparation_request(
            &[
                "Where I am typing: Format: email",
                "Above the field on my screen:\nDinner at 7?",
                "The last line above the field on my screen:\nDinner at 7?"
            ],
            ""
        )))
    );
}

#[test]
fn answer_without_lines_starts_no_ocr_read_when_the_ocr_cannot_run() {
    let mut app = app_preparing_on_first_key();
    let read = screen_read(&mut app);

    let work = app.on_screen_read(
        answer(read),
        &TextField {
            ocr: OcrAvailability::NotPermitted,
            ..MAIL
        },
    );

    assert_eq!(work, None);
}

#[test]
fn answer_of_the_ocr_without_lines_starts_no_other_read() {
    let mut app = app_preparing_on_first_key();
    let read = screen_read(&mut app);
    let ocr = ocr_read(&mut app, read);

    let work = app.on_screen_read(answer(ocr), &MAIL_WITH_OCR);

    assert_eq!(work, None);
}

#[test]
fn answer_of_the_ocr_goes_into_the_prompt() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);
    let ocr = ocr_read(&mut app, read);

    let work = app.on_screen_read(answer_with(ocr, "Dinner at 7?"), &MAIL_WITH_OCR);

    assert_eq!(
        work,
        Some(SettledWork::Prepare(preparation_request(
            &[
                "Where I am typing: Format: email",
                "Above the field on my screen:\nDinner at 7?",
                "The last line above the field on my screen:\nDinner at 7?"
            ],
            ""
        )))
    );
}

#[test]
fn typing_names_the_typed_app() {
    let mut app = App::new();

    app.on_key(Key::Char('H'), Press::First, &MAIL);

    assert_eq!(
        app.typed_app().map(|typed| typed.app_id.as_str()),
        Some("com.apple.mail")
    );
}

#[test]
fn paused_app_reads_no_screen() {
    let mut app = app_preparing_on_focus();
    app.on_tray_command(TrayCommand::TogglePause);

    let work = app.on_input_settled(&MAIL);

    assert_eq!(work, None);
}

#[test]
fn key_while_paused_reads_no_screen() {
    let mut app = App::new();
    app.on_tray_command(TrayCommand::TogglePause);
    app.on_key(Key::Char('H'), Press::First, &MAIL);

    let work = app.start_session_screen_read(&MAIL);

    assert_eq!(work, None);
}

#[test]
fn answer_after_the_pause_starts_no_ocr() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);
    app.on_tray_command(TrayCommand::TogglePause);

    let work = app.on_screen_read(answer(read), &MAIL_WITH_OCR);

    assert_eq!(work, None);
}

#[test]
fn screen_read_waits_for_its_answer_until_the_answer_comes() {
    let mut app = App::new();
    let before = app.waiting_screen_read();
    let read = screen_read(&mut app);
    let during = app.waiting_screen_read();

    app.on_screen_read(answer(read), &MAIL);

    assert_eq!(
        [before, during, app.waiting_screen_read()],
        [None, Some(WINDOW_TREE_READ), None]
    );
}

#[test]
fn end_of_an_unanswered_read_prepares_the_prompt() {
    let mut app = app_preparing_on_focus();
    screen_read(&mut app);

    let work = app.end_unanswered_screen_reads(&MAIL);

    assert_eq!(
        work,
        Some(SettledWork::Prepare(preparation_request(
            &["Where I am typing: Format: email"],
            ""
        )))
    );
}

#[test]
fn end_of_an_unanswered_read_starts_no_ocr_read() {
    let mut app = app_preparing_on_first_key();
    screen_read(&mut app);

    let work = app.end_unanswered_screen_reads(&MAIL_WITH_OCR);

    assert_eq!(work, None);
}

#[test]
fn end_of_an_unanswered_ocr_read_keeps_the_lines_of_the_tree() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);
    app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL_WITH_OCR);

    let work = app.end_unanswered_screen_reads(&MAIL_WITH_OCR);

    assert_eq!(
        work,
        Some(SettledWork::Prepare(preparation_request(
            &[
                "Where I am typing: Format: email",
                "Above the field on my screen:\nDinner at 7?",
                "The last line above the field on my screen:\nDinner at 7?"
            ],
            ""
        )))
    );
}

#[test]
fn session_reads_the_screen_again_after_the_end_of_its_unanswered_read() {
    let mut app = App::new();
    app.on_key(Key::Char('H'), Press::First, &MAIL);
    session_read(&mut app);
    let settled_while_waiting = app.on_input_settled(&MAIL);
    app.end_unanswered_screen_reads(&MAIL);

    let settled_after_the_end = app.on_input_settled(&MAIL);

    assert_eq!(settled_while_waiting, None);
    assert!(
        matches!(settled_after_the_end, Some(SettledWork::ReadScreen { .. })),
        "{settled_after_the_end:?}"
    );
}

#[test]
fn answer_after_the_end_of_its_read_is_dropped() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);
    app.end_unanswered_screen_reads(&MAIL);

    let work = app.on_screen_read(answer_with(read, "Dinner at 7?"), &MAIL);

    assert_eq!(work, None);
}

#[test]
fn end_without_an_unanswered_read_does_nothing() {
    let mut app = app_preparing_on_focus();
    let read = screen_read(&mut app);
    app.on_screen_read(answer(read), &MAIL);

    let work = app.end_unanswered_screen_reads(&MAIL);

    assert_eq!(work, None);
}
