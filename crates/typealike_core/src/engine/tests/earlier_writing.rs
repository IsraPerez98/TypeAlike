//! Tests the earlier writing that a prompt shows and the texts that the history keeps.

use crate::desktop::{Confidence, ScreenLine, ScreenRead, ScreenRect, ScreenText, Timestamp};
use crate::engine::Engine;
use crate::history::HistoryEntry;
use crate::key::{Key, Press};
use crate::settings::{HistoryAccess, HistoryScope, KeptTexts, ReplyWords, Settings};
use crate::test_support::{MAIL_APP, WINDOW_TREE_READ, history_app, mail_entry, mail_history_app};

use super::support::{
    FakeDesktop, GREETING, Suggestion, TYPED_TEXT, engine_with, engine_with_history, finish_typing,
    finish_typing_text, history_settings, mail_field, request_with, type_text, type_text_in,
};

#[test]
fn earlier_writing_of_the_app_comes_before_the_text() {
    let mut engine = engine_with_history(
        &history_settings(HistoryAccess::On, Vec::new()),
        vec![mail_entry("Cheers,\nTom")],
    );

    let reaction = engine.on_key(Key::Char('h'), Press::First, &mail_field());

    assert_eq!(
        reaction,
        request_with(
            &[
                "Where I am typing: Format: email",
                "My earlier writing:\n“Cheers,\nTom\n”"
            ],
            "h"
        )
    );
}

#[test]
fn earlier_writing_stays_out_when_the_history_or_the_app_is_off() {
    let settings = [
        history_settings(HistoryAccess::Off, Vec::new()),
        history_settings(HistoryAccess::On, vec![mail_history_app(HistoryScope::Off)]),
    ];

    let reactions = settings.map(|settings| {
        engine_with_history(&settings, vec![mail_entry("Cheers,\nTom")]).on_key(
            Key::Char('h'),
            Press::First,
            &mail_field(),
        )
    });

    assert_eq!(
        reactions,
        [
            request_with(&["Where I am typing: Format: email"], "h"),
            request_with(&["Where I am typing: Format: email"], "h")
        ]
    );
}

const EARLIER_TEXT: &str = "Hi Ana,\n\nThe report is ready, and the numbers look goo";

fn kept_settings(kept_texts: KeptTexts) -> Settings {
    let mut settings = history_settings(HistoryAccess::On, Vec::new());
    settings.personalization.kept_texts = kept_texts;
    settings
}

#[test]
fn finished_text_with_an_accepted_suggestion_is_kept() {
    let mut engine = engine_with(&kept_settings(KeptTexts::AcceptedOnly));

    let saved = finish_typing(&mut engine, &mail_desktop(GREETING), Suggestion::Accepted);

    assert_eq!(saved, Some(vec![mail_entry(&format!("{EARLIER_TEXT}d."))]));
}

#[test]
fn finished_text_without_an_accepted_suggestion_is_kept_only_when_all_texts_are_kept() {
    let settings = [KeptTexts::AcceptedOnly, KeptTexts::All].map(kept_settings);

    let saved = settings.map(|settings| {
        finish_typing(
            &mut engine_with(&settings),
            &mail_desktop(GREETING),
            Suggestion::Ignored,
        )
    });

    assert_eq!(saved, [None, Some(vec![mail_entry(&format!("{EARLIER_TEXT}d"))])]);
}

#[test]
fn kept_text_has_the_time_when_its_session_started() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    let desktop = mail_desktop(GREETING).at(Timestamp(1_793_199_600));

    let saved = finish_typing(&mut engine, &desktop, Suggestion::Ignored);

    assert_eq!(
        saved,
        Some(vec![HistoryEntry {
            written_at: Some(Timestamp(1_793_199_600)),
            ..mail_entry(&format!("{EARLIER_TEXT}d"))
        }])
    );
}

#[test]
fn kept_text_has_the_typing_context_of_its_window() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    let mut desktop = mail_desktop(GREETING);
    desktop.surroundings.app_name = Some("Mail".to_owned());
    desktop.surroundings.window_title = Some("Re: Garden party".to_owned());

    let saved = finish_typing(&mut engine, &desktop, Suggestion::Ignored);

    assert_eq!(
        saved,
        Some(vec![HistoryEntry {
            typing_context: Some("garden party".to_owned()),
            ..mail_entry(&format!("{EARLIER_TEXT}d"))
        }])
    );
}

const CHAT_APP: &str = "net.whatsapp.WhatsApp";

fn screen_with(line: &str) -> ScreenText {
    ScreenText {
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
    }
}

fn read_screen(engine: &mut Engine, line: &str) {
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("no session waits for a read");
    engine.on_screen_read(
        ScreenRead {
            id,
            text: Some(screen_with(line)),
            cursor: None,
        },
        &FakeDesktop::default(),
    );
}

fn chat_entry(text: &str, reply_to: &[&str]) -> HistoryEntry {
    HistoryEntry {
        app_id: CHAT_APP.to_owned(),
        reply_to: reply_to.iter().map(|&word| word.to_owned()).collect(),
        ..mail_entry(text)
    }
}

#[test]
fn kept_chat_text_has_the_words_of_the_message_that_it_answers() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    read_screen(&mut engine, "Standup in 5? Same room");
    let desktop = FakeDesktop::with_field_text(GREETING).in_app(CHAT_APP);

    let saved = finish_typing(&mut engine, &desktop, Suggestion::Ignored);

    assert_eq!(
        saved,
        Some(vec![chat_entry(
            &format!("{EARLIER_TEXT}d"),
            &["room", "same", "standup"]
        )])
    );
}

#[test]
fn kept_chat_text_answers_the_message_of_the_screen_read_of_its_session() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    read_screen(&mut engine, "Lunch at noon?");
    let desktop = FakeDesktop::with_field_text(GREETING).in_app(CHAT_APP);
    engine.on_key(Key::Char('S'), Press::First, &desktop);
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("the session has no read of its own");
    engine.on_screen_read(
        ScreenRead {
            id,
            text: Some(screen_with("Standup in 5? Same room")),
            cursor: None,
        },
        &desktop,
    );

    let saved = finish_typing(&mut engine, &desktop, Suggestion::Ignored);

    assert_eq!(
        saved,
        Some(vec![chat_entry(
            &format!("{GREETING}S{TYPED_TEXT}d"),
            &["room", "same", "standup"]
        )])
    );
}

fn reply_words_settings(reply_words: ReplyWords) -> Settings {
    let mut settings = kept_settings(KeptTexts::All);
    settings.personalization.reply_words = reply_words;
    settings
}

#[test]
fn kept_chat_text_has_no_reply_words_while_they_are_off() {
    let mut engine = engine_with(&reply_words_settings(ReplyWords::Off));
    read_screen(&mut engine, "Standup in 5? Same room");
    let desktop = FakeDesktop::with_field_text(GREETING).in_app(CHAT_APP);

    let saved = finish_typing(&mut engine, &desktop, Suggestion::Ignored);

    assert_eq!(saved, Some(vec![chat_entry(&format!("{EARLIER_TEXT}d"), &[])]));
}

#[test]
fn turning_off_the_reply_words_drops_them_from_the_earlier_writing() {
    let mut engine = engine_with_history(
        &reply_words_settings(ReplyWords::On),
        vec![chat_entry("omw, two minutes", &["standup"])],
    );

    engine.use_settings(&reply_words_settings(ReplyWords::Off));

    assert_eq!(
        engine.history_to_save(),
        Some([chat_entry("omw, two minutes", &[])].as_slice())
    );
}

#[test]
fn earlier_writing_keeps_no_reply_words_while_they_are_off() {
    let mut engine = engine_with(&reply_words_settings(ReplyWords::Off));

    engine.use_history(vec![chat_entry("omw, two minutes", &["standup"])]);

    assert_eq!(
        engine.history_to_save(),
        Some([chat_entry("omw, two minutes", &[])].as_slice())
    );
}

#[test]
fn earlier_writing_without_reply_words_needs_no_save() {
    let mut engine = engine_with(&reply_words_settings(ReplyWords::Off));

    engine.use_history(vec![chat_entry("omw, two minutes", &[])]);

    assert_eq!(engine.history_to_save(), None);
}

#[test]
fn finished_text_is_not_kept_where_the_rules_forbid_it() {
    let cases = [
        (
            history_settings(HistoryAccess::Off, Vec::new()),
            mail_desktop(GREETING),
        ),
        (
            history_settings(HistoryAccess::On, vec![mail_history_app(HistoryScope::Off)]),
            mail_desktop(GREETING),
        ),
        (
            kept_settings(KeptTexts::All),
            FakeDesktop::with_field_text(GREETING).in_app("com.apple.Terminal"),
        ),
        (
            kept_settings(KeptTexts::All),
            FakeDesktop::with_field_text(GREETING),
        ),
        (
            kept_settings(KeptTexts::All),
            mail_desktop(GREETING).with_field_name("Subject"),
        ),
        (kept_settings(KeptTexts::All), terminal_of_an_editor()),
        (
            kept_settings(KeptTexts::All),
            FakeDesktop::default().in_app(EDITOR_APP),
        ),
    ];

    let saved = cases.map(|(settings, desktop)| {
        finish_typing(&mut engine_with(&settings), &desktop, Suggestion::Accepted)
    });

    assert_eq!(saved, [None, None, None, None, None, None, None]);
}

#[test]
fn text_of_an_editor_that_hides_its_text_is_kept() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));

    let saved = finish_typing(&mut engine, &editor_with_hidden_text(), Suggestion::Ignored);

    assert_eq!(saved.map(|entries| entries.len()), Some(1));
}

const EDITOR_APP: &str = "com.microsoft.VSCode";

/// The field of a code editor that shows its text only on the screen, as the editor of VS Code
/// does while its screen reader mode is off.
fn editor_with_hidden_text() -> FakeDesktop {
    let mut desktop = FakeDesktop::default().in_app(EDITOR_APP);
    desktop.surroundings.has_unreadable_text = true;
    desktop
}

/// The input box of a terminal panel in a code editor, which hides the line of its caret.
fn terminal_of_an_editor() -> FakeDesktop {
    let mut desktop = editor_with_hidden_text();
    desktop.surroundings.is_caret_line_hidden = true;
    desktop
}

const SCREEN_TERMINAL_APP: &str = "dev.herdr.app";
const CANVAS_APP: &str = "com.example.canvas";

/// The focused element of `app_id` that shows its text only on the screen: the window of a
/// terminal app that draws its text itself, or such a window of any other app.
fn screen_only_field(app_id: &str) -> FakeDesktop {
    let mut desktop = FakeDesktop::default().in_app(app_id);
    desktop.surroundings.has_unreadable_text = true;
    desktop.surroundings.shows_text_only_on_screen = true;
    desktop
}

#[test]
fn text_of_a_field_that_shows_it_only_on_the_screen_is_kept_only_in_a_terminal_app() {
    let mut settings = kept_settings(KeptTexts::All);
    settings.personalization.apps = vec![history_app(
        SCREEN_TERMINAL_APP,
        "Terminal app",
        HistoryScope::AllApps,
    )];
    let fields = [
        screen_only_field(SCREEN_TERMINAL_APP),
        screen_only_field(CANVAS_APP),
    ];

    let saved = fields.map(|field| {
        finish_typing(&mut engine_with(&settings), &field, Suggestion::Ignored).map(|entries| entries.len())
    });

    assert_eq!(saved, [Some(1), None]);
}

#[test]
fn session_in_a_window_without_a_field_takes_the_field_that_a_read_shows() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    type_text_in(&mut engine, &screen_only_field(CANVAS_APP), TYPED_TEXT);
    engine.follow_field(&FakeDesktop::with_field_text(TYPED_TEXT).in_app(CANVAS_APP));

    engine.reset();

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![HistoryEntry {
            app_id: CANVAS_APP.to_owned(),
            ..mail_entry(TYPED_TEXT)
        }])
    );
}

fn long_field() -> String {
    "The terms of the lease are in force. ".repeat(6)
}

fn mail_desktop(before_caret: &str) -> FakeDesktop {
    FakeDesktop::with_field_text(before_caret).in_app(MAIL_APP)
}

#[test]
fn finished_text_of_one_word_is_not_kept() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));

    let saved = finish_typing_text(
        &mut engine,
        &mail_desktop(GREETING),
        "Thanks",
        Suggestion::Accepted,
    );

    assert_eq!(saved, None);
}

#[test]
fn text_that_the_field_held_before_the_session_is_not_kept() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));

    let saved = finish_typing_text(
        &mut engine,
        &mail_desktop(&long_field()),
        TYPED_TEXT,
        Suggestion::Ignored,
    );

    assert_eq!(saved, Some(vec![mail_entry(&format!("{TYPED_TEXT}d"))]));
}

#[test]
fn a_few_words_that_the_user_adds_to_a_long_field_are_not_kept() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));

    let saved = finish_typing_text(
        &mut engine,
        &mail_desktop(&long_field()),
        "Thanks",
        Suggestion::Ignored,
    );

    assert_eq!(saved, None);
}

#[test]
fn draft_that_an_entry_holds_is_kept_with_the_new_text_in_one_entry() {
    let mut engine = engine_with_history(
        &kept_settings(KeptTexts::All),
        vec![mail_entry(long_field().trim())],
    );

    let saved = finish_typing_text(
        &mut engine,
        &mail_desktop(&long_field()),
        TYPED_TEXT,
        Suggestion::Ignored,
    );

    assert_eq!(
        saved,
        Some(vec![mail_entry(&format!("{}{TYPED_TEXT}d", long_field()))])
    );
}

#[test]
fn message_that_the_user_types_again_is_kept_again() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    finish_typing(&mut engine, &mail_desktop(""), Suggestion::Ignored);

    let saved = finish_typing(&mut engine, &mail_desktop(""), Suggestion::Ignored);

    let message = mail_entry(&format!("{TYPED_TEXT}d"));
    assert_eq!(saved, Some(vec![message.clone(), message]));
}

fn press_repeatedly(engine: &mut Engine, key: Key, count: usize, desktop: &FakeDesktop) {
    for _ in 0..count {
        engine.on_key(key, Press::First, desktop);
    }
}

#[test]
fn backspace_into_the_text_of_the_field_makes_it_count_less() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    let desktop = mail_desktop(&long_field());
    press_repeatedly(&mut engine, Key::Backspace, 190, &desktop);

    let saved = finish_typing_text(&mut engine, &desktop, TYPED_TEXT, Suggestion::Ignored);

    assert_eq!(
        saved,
        Some(vec![mail_entry(&format!("{}{TYPED_TEXT}d", &long_field()[..32]))])
    );
}

#[test]
fn cut_of_the_start_for_the_token_limit_makes_the_text_of_the_field_count_less() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    let desktop = mail_desktop(&"word ".repeat(798));

    let saved = finish_typing_text(&mut engine, &desktop, TYPED_TEXT, Suggestion::Ignored);

    assert_eq!(saved, Some(vec![mail_entry(&format!("{TYPED_TEXT}d"))]));
}

#[test]
fn pasted_text_is_not_kept() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    finish_typing(&mut engine, &mail_desktop(GREETING), Suggestion::Ignored);
    let pasted = "Pasted line from a web page that the user did not write. ".repeat(3);
    let desktop = mail_desktop(&format!("{EARLIER_TEXT}d{pasted}"));

    let saved = finish_typing_text(&mut engine, &desktop, "", Suggestion::Ignored);

    assert_eq!(saved, None);
}

#[test]
fn session_with_two_lines_is_kept_in_one_entry() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    let first_line = "Hi Ana,";
    engine.prepare(&mail_desktop(""));
    type_text(&mut engine, first_line);
    engine.on_key(Key::Enter, Press::First, &mail_desktop(""));
    let new_line = mail_desktop(&format!("{first_line}\n"));
    engine.suggest_on_new_line(&new_line);

    let saved = finish_typing_text(&mut engine, &new_line, TYPED_TEXT, Suggestion::Ignored);

    assert_eq!(
        saved,
        Some(vec![mail_entry(&format!("{first_line}\n{TYPED_TEXT}d"))])
    );
}

#[test]
fn history_to_save_comes_once_for_each_change() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    finish_typing(&mut engine, &mail_desktop(GREETING), Suggestion::Ignored);

    let saved_again = engine.history_to_save().is_some();

    assert!(!saved_again);
}

#[test]
fn forgetting_an_app_drops_its_texts() {
    let mut engine = engine_with_history(
        &kept_settings(KeptTexts::All),
        vec![
            mail_entry("Cheers,\nTom"),
            HistoryEntry {
                app_id: "com.apple.Notes".to_owned(),
                ..mail_entry("Shopping list")
            },
        ],
    );

    engine.forget_history_of(MAIL_APP);

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![HistoryEntry {
            app_id: "com.apple.Notes".to_owned(),
            ..mail_entry("Shopping list")
        }])
    );
}

const LETTER: &str = "The report is ready. Sorry for the delay";

/// Types [`LETTER`] in the mail app, then presses a shortcut that the app handles after the engine,
/// such as Option+Backspace.
fn engine_after_a_shortcut() -> Engine {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    type_text_in(&mut engine, &mail_desktop(""), LETTER);
    engine.on_key(Key::Other, Press::First, &mail_desktop(LETTER));
    engine
}

#[test]
fn text_of_a_session_that_a_shortcut_ended_is_kept_as_far_as_its_field_still_holds_it() {
    let next_fields = [
        mail_desktop("The report is ready. Sorry for the "),
        FakeDesktop::with_text_around("The report is ready. Sorry for the de", "lay").in_app(MAIL_APP),
        FakeDesktop::with_text_around("", "").in_app(MAIL_APP),
        mail_field(),
        mail_desktop("").with_field_name("Subject"),
    ];

    let saved = next_fields.map(|next_field| {
        let mut engine = engine_after_a_shortcut();
        engine.on_key(Key::Char('x'), Press::First, &next_field);
        engine.history_to_save().map(<[HistoryEntry]>::to_vec)
    });

    assert_eq!(
        saved,
        [
            Some(vec![mail_entry("The report is ready. Sorry for the")]),
            Some(vec![mail_entry(LETTER)]),
            None,
            Some(vec![mail_entry(LETTER)]),
            Some(vec![mail_entry(LETTER)]),
        ]
    );
}

#[test]
fn text_of_a_session_waits_for_the_last_shortcut_in_its_field() {
    let mut engine = engine_after_a_shortcut();
    engine.on_key(
        Key::Other,
        Press::First,
        &mail_desktop("The report is ready. Sorry for the "),
    );
    engine.on_key(
        Key::Other,
        Press::First,
        &mail_desktop("The report is ready. Sorry for "),
    );

    engine.on_key(
        Key::Char('x'),
        Press::First,
        &mail_desktop("The report is ready. "),
    );

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![mail_entry("The report is ready.")])
    );
}

#[test]
fn text_of_a_session_that_a_shortcut_ended_is_kept_whole_at_a_click() {
    let mut engine = engine_after_a_shortcut();

    engine.reset();

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![mail_entry(LETTER)])
    );
}

#[test]
fn text_that_a_shortcut_deleted_before_the_input_settled_is_not_kept_at_a_click() {
    let mut engine = engine_after_a_shortcut();
    engine.follow_key_ended_session(&mail_desktop("The report is ready. Sorry for the "));

    engine.reset();

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![mail_entry("The report is ready. Sorry for the")])
    );
}

const SHEET_APP: &str = "com.microsoft.Excel";
const BROWSER_APP: &str = "com.google.Chrome";

/// The grid of a spreadsheet, which holds no text. A typed key there opens the editor of the cell.
fn sheet_grid() -> FakeDesktop {
    FakeDesktop::default().in_app(SHEET_APP)
}

/// The editor of a cell of a spreadsheet, with `before_caret` before the caret.
fn cell_editor(before_caret: &str) -> FakeDesktop {
    FakeDesktop::with_field_text(before_caret).in_app(SHEET_APP)
}

fn sheet_entry(text: &str) -> HistoryEntry {
    HistoryEntry {
        app_id: SHEET_APP.to_owned(),
        ..mail_entry(text)
    }
}

/// Types [`TYPED_TEXT`] in the grid of a spreadsheet, takes the read `field_read` of the field when
/// the input settles, and ends the session with a click. Returns the history to save.
fn kept_after_typing_in_the_grid_and_a_read_of(field_read: &FakeDesktop) -> Option<Vec<HistoryEntry>> {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    type_text_in(&mut engine, &sheet_grid(), TYPED_TEXT);
    engine.follow_field(field_read);
    engine.reset();
    engine.history_to_save().map(<[HistoryEntry]>::to_vec)
}

#[test]
fn field_that_shows_text_after_a_start_without_text_keeps_only_its_typed_end() {
    let field_reads = [
        cell_editor(TYPED_TEXT),
        cell_editor(&format!("{}{TYPED_TEXT}", long_field())),
        cell_editor("Total due"),
        mail_desktop(TYPED_TEXT),
        sheet_grid(),
    ];

    let saved = field_reads.map(|field_read| kept_after_typing_in_the_grid_and_a_read_of(&field_read));

    assert_eq!(
        saved,
        [
            Some(vec![sheet_entry(TYPED_TEXT)]),
            Some(vec![sheet_entry(TYPED_TEXT)]),
            None,
            None,
            None
        ]
    );
}

#[test]
fn session_that_started_without_field_text_takes_the_place_of_the_field_that_a_read_shows() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    type_text_in(
        &mut engine,
        &FakeDesktop::default().in_app(BROWSER_APP),
        TYPED_TEXT,
    );
    let mut text_area = FakeDesktop::with_field_text(TYPED_TEXT).in_app(BROWSER_APP);
    text_area.surroundings.domain = Some("notes.example".to_owned());
    text_area.surroundings.window_title = Some("Garden party".to_owned());
    engine.follow_field(&text_area);

    engine.reset();

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![HistoryEntry {
            app_id: BROWSER_APP.to_owned(),
            domain: Some("notes.example".to_owned()),
            typing_context: Some("garden party".to_owned()),
            ..mail_entry(TYPED_TEXT)
        }])
    );
}

#[test]
fn field_that_hides_the_line_of_its_caret_keeps_nothing_after_a_read_that_shows_text() {
    let mut hidden_line_with_text = FakeDesktop::with_field_text(TYPED_TEXT).in_app(EDITOR_APP);
    hidden_line_with_text.surroundings.is_caret_line_hidden = true;
    let starts = [terminal_of_an_editor(), FakeDesktop::default().in_app(EDITOR_APP)];

    let saved = starts.map(|start| {
        let mut engine = engine_with(&kept_settings(KeptTexts::All));
        type_text_in(&mut engine, &start, TYPED_TEXT);
        engine.follow_field(&hidden_line_with_text);
        engine.reset();
        engine.history_to_save().map(<[HistoryEntry]>::to_vec)
    });

    assert_eq!(saved, [None, None]);
}

#[test]
fn read_of_a_new_cell_that_shows_only_the_newest_keys_keeps_the_text_of_each_cell_apart() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    type_text_in(&mut engine, &cell_editor(""), "Quarterly revenue by region");
    engine.follow_field(&cell_editor("Quarterly revenue by region"));
    engine.on_key(Key::Escape, Press::First, &sheet_grid());
    type_text_in(&mut engine, &sheet_grid(), "Total due");
    engine.follow_field(&cell_editor("Total due"));
    type_text_in(&mut engine, &cell_editor("Total due"), " in March");

    engine.reset();

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![
            sheet_entry("Quarterly revenue by region"),
            sheet_entry("Total due in March")
        ])
    );
}

#[test]
fn read_that_shows_the_typed_text_late_or_without_its_list_mark_keeps_the_session() {
    let field_reads = ["- Buy milk and eggs", "- Buy milk and", "", "Buy milk and eggs"];

    let saved = field_reads.map(|field_read| {
        let mut engine = engine_with(&kept_settings(KeptTexts::All));
        type_text_in(&mut engine, &mail_desktop(""), "- Buy milk and eggs");
        engine.follow_field(&mail_desktop(field_read));
        type_text_in(&mut engine, &mail_desktop(""), " today");
        engine.reset();
        engine.history_to_save().map(<[HistoryEntry]>::to_vec)
    });

    assert_eq!(
        saved,
        field_reads.map(|_| Some(vec![mail_entry("- Buy milk and eggs today")]))
    );
}

#[test]
fn read_of_a_field_that_shows_only_the_end_of_its_text_near_the_caret_keeps_the_session() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    type_text_in(&mut engine, &mail_desktop(""), "Hi Ana, the plan is ready");
    engine.follow_field(&mail_desktop("Hi Ana, the plan is ready"));
    type_text_in(&mut engine, &mail_desktop(""), " today");
    engine.follow_field(&mail_desktop("plan is ready today"));

    engine.reset();

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![mail_entry("Hi Ana, the plan is ready today")])
    );
}

#[test]
fn session_on_the_new_line_after_enter_stays_one_text_after_the_reads_of_the_settles() {
    let mut engine = engine_with(&kept_settings(KeptTexts::All));
    type_text_in(&mut engine, &mail_desktop(""), "Hi Ana,");
    engine.follow_field(&mail_desktop("Hi Ana,"));
    engine.on_key(Key::Enter, Press::First, &mail_desktop("Hi Ana,"));
    engine.suggest_on_new_line(&mail_desktop("Hi Ana,\n"));
    engine.follow_field(&mail_desktop("Hi Ana,\n"));
    type_text_in(&mut engine, &mail_desktop(""), TYPED_TEXT);
    engine.follow_field(&mail_desktop(&format!("Hi Ana,\n{TYPED_TEXT}")));

    engine.reset();

    assert_eq!(
        engine.history_to_save().map(<[HistoryEntry]>::to_vec),
        Some(vec![mail_entry(&format!("Hi Ana,\n{TYPED_TEXT}"))])
    );
}

#[test]
fn kept_items_count_the_texts_and_the_words_of_the_earlier_writing() {
    let engine = engine_with_history(
        &history_settings(HistoryAccess::On, Vec::new()),
        vec![mail_entry("Cheers,\nTom"), mail_entry("Cheers, Ana")],
    );

    let kept = engine.kept_items();

    assert_eq!((kept.history_entries, kept.history_words), (2, 3));
}
