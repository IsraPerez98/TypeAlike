//! Tests of the prompt and its preface.

use super::*;
use crate::desktop::{Confidence, FieldLabels, FieldText, MAX_CHARS_AFTER_CARET, ScreenLine, ScreenRect};
use crate::inference::Backend;
use crate::localization::UiLanguage;
use crate::settings::{Settings, SuggestionLength};

fn notes(text: &str) -> Writer<'_> {
    Writer {
        notes: text,
        ..Writer::default()
    }
}

fn examples<'text>(examples: &[&str]) -> Writer<'text> {
    Writer {
        examples: examples.iter().map(|text| example(text)).collect(),
        ..Writer::default()
    }
}

fn example(text: &str) -> Example {
    Example {
        text: text.to_owned(),
        days_ago: None,
    }
}

/// Returns the preface that has `lines` after the frame.
fn framed(lines: &str) -> String {
    format!("{FRAME}\n{lines}")
}

/// Returns surroundings whose place line leaves `tokens` of the preface for the parts after
/// it.
fn surroundings_leaving(tokens: u32) -> Surroundings {
    let place_tokens = PREFACE_TOKENS.0 - estimated_tokens(FRAME).0 - tokens;
    let app_name = "a".repeat(3 * usize::try_from(place_tokens).unwrap() - "App: ".len());
    surroundings(Some(&app_name), None)
}

fn named_field(name: &str) -> FieldLabels {
    FieldLabels {
        name: Some(name.to_owned()),
        ..FieldLabels::default()
    }
}

fn surroundings(app_name: Option<&str>, window_title: Option<&str>) -> Surroundings {
    Surroundings {
        app_name: app_name.map(str::to_owned),
        window_title: window_title.map(str::to_owned),
        ..Surroundings::default()
    }
}

/// Returns `character` as many times as fit in `tokens`, then `extra` times more.
fn ascii_text(character: char, tokens: TokenCount, extra: usize) -> String {
    character
        .to_string()
        .repeat(3 * usize::try_from(tokens.0).unwrap() + extra)
}

fn with_text_after(text: &str) -> Surroundings {
    Surroundings {
        field_text: Some(FieldText {
            before_caret: "Hi ".to_owned(),
            after_caret: text.to_owned(),
        }),
        ..Surroundings::default()
    }
}

#[test]
fn debug_of_the_writer_hides_the_text() {
    let writer = Writer {
        notes: "I am a nurse.",
        name: "Sara Novak",
        examples: vec![example("Cheers,\nTom")],
        ..Writer::default()
    };

    let debug = format!("{writer:?}");

    assert_eq!(
        debug,
        "Writer { notes: 13, name: 10, examples: 1, notes_origin: Own }"
    );
}

#[test]
fn preface_goes_from_the_frame_to_text_after_the_caret() {
    let surroundings = Surroundings {
        app_id: Some("com.apple.mail".to_owned()),
        field_labels: named_field("Message"),
        field_text: Some(FieldText {
            before_caret: "Hi ".to_owned(),
            after_caret: "\n\n> Priya wrote\n".to_owned(),
        }),
        ..surroundings(Some("Mail"), Some("Re: Budget"))
    };

    let preface = preface(&notes(" I am a nurse. "), &surroundings, Some(" 1Z999 "), None);

    assert_eq!(
        preface,
        framed(
            "Notes about me: “I am a nurse.”\nWhere I am typing: Format: email; App: Mail; Title: Re: Budget; Field: Message\nText on my clipboard: “1Z999”\nThe text that comes right after the part that I am typing now: “> Priya wrote”"
        )
    );
}

#[test]
fn empty_parts_are_left_out() {
    let writer = Writer {
        notes: " \n ",
        name: " ",
        ..Writer::default()
    };

    let preface = preface(&writer, &with_text_after(" \n "), Some(" "), None);

    assert_eq!(preface, FRAME);
}

#[test]
fn name_of_the_writer_comes_after_the_notes_on_one_line() {
    let writer = Writer {
        notes: "I am a nurse.",
        name: "  Sara \n Novak ",
        ..Writer::default()
    };

    let preface = preface(&writer, &Surroundings::default(), None, None);

    assert_eq!(
        preface,
        framed("Notes about me: “I am a nurse.”\nMy name is Sara Novak.")
    );
}

#[test]
fn notes_stay_on_one_line() {
    let preface = preface(
        &notes("I am a nurse.\n\n  I write in Spanish."),
        &Surroundings::default(),
        None,
        None,
    );

    assert_eq!(
        preface,
        framed("Notes about me: “I am a nurse. I write in Spanish.”")
    );
}

#[test]
fn long_notes_keep_their_start() {
    let long_notes = ascii_text('n', NOTES_TOKENS, 1);

    let preface = preface(&notes(&long_notes), &Surroundings::default(), None, None);

    assert_eq!(
        preface,
        framed(&format!("Notes about me: “{}”", ascii_text('n', NOTES_TOKENS, 0)))
    );
}

#[test]
fn place_names_the_app_and_the_window() {
    let cases = [
        (
            Some("Mail"),
            Some("Re: Budget"),
            "Where I am typing: App: Mail; Title: Re: Budget",
        ),
        (
            Some("Slack"),
            Some("#design - Acme - Slack"),
            "Where I am typing: Title: #design - Acme - Slack",
        ),
        (Some("Notes"), None, "Where I am typing: App: Notes"),
        (None, Some("Re: Budget"), "Where I am typing: Title: Re: Budget"),
        (
            Some(" "),
            Some("Re: Budget"),
            "Where I am typing: Title: Re: Budget",
        ),
    ];

    let prefaces =
        cases.map(|(app, window, _)| preface(&Writer::default(), &surroundings(app, window), None, None));

    assert_eq!(prefaces, cases.map(|(_, _, place)| framed(place)));
}

#[test]
fn web_page_gives_the_format_of_the_place() {
    let surroundings = Surroundings {
        app_id: Some("com.google.Chrome".to_owned()),
        domain: Some("mail.google.com".to_owned()),
        field_labels: named_field("Message Body"),
        ..surroundings(Some("Google Chrome"), Some("Inbox - Gmail - Google Chrome"))
    };

    let preface = preface(&Writer::default(), &surroundings, None, None);

    assert_eq!(
        preface,
        framed("Where I am typing: Format: email; Title: Inbox - Gmail - Google Chrome; Field: Message Body")
    );
}

#[test]
fn field_that_hides_its_text_gives_no_labels() {
    let surroundings = Surroundings {
        field_labels: named_field("The editor is not accessible at this time."),
        field_text: Some(FieldText::default()),
        has_unreadable_text: true,
        ..surroundings(None, Some("RELEASE.md - project"))
    };

    let preface = preface(&Writer::default(), &surroundings, None, None);

    assert_eq!(preface, framed("Where I am typing: Title: RELEASE.md - project"));
}

#[test]
fn field_with_unreadable_text_keeps_its_labels_while_it_gives_text() {
    let surroundings = Surroundings {
        field_labels: named_field("Editor content"),
        field_text: Some(FieldText {
            before_caret: "fn main() {".to_owned(),
            after_caret: String::new(),
        }),
        has_unreadable_text: true,
        ..surroundings(None, Some("main.rs"))
    };

    let preface = preface(&Writer::default(), &surroundings, None, None);

    assert!(preface.contains("Field: Editor content"), "{preface}");
}

#[test]
fn other_labels_of_the_field_give_a_hint() {
    let surroundings = Surroundings {
        field_labels: FieldLabels {
            caption: Some("Message".to_owned()),
            name: Some("message".to_owned()),
            placeholder: Some("Message Priya Shah".to_owned()),
            help: Some("Shift+Enter adds a line".to_owned()),
        },
        ..surroundings(None, Some("Priya Shah"))
    };

    let preface = preface(&Writer::default(), &surroundings, None, None);

    assert_eq!(
        preface,
        framed(
            "Where I am typing: Title: Priya Shah; Field: Message; Hint: Message Priya Shah, Shift+Enter adds a line"
        )
    );
}

#[test]
fn place_stays_on_one_line() {
    let surroundings = Surroundings {
        field_labels: named_field(" Message\n  body "),
        ..surroundings(None, Some("Re:\tBudget"))
    };

    let preface = preface(&Writer::default(), &surroundings, None, None);

    assert_eq!(
        preface,
        framed("Where I am typing: Title: Re: Budget; Field: Message body")
    );
}

#[test]
fn long_parts_keep_their_start() {
    let title = ascii_text('t', WINDOW_TITLE_TOKENS, 1);
    let label = ascii_text('l', FIELD_LABEL_TOKENS, 1);
    let hint = ascii_text('h', FIELD_LABEL_TOKENS, 1);
    let clipboard = ascii_text('c', CLIPBOARD_TOKENS, 1);
    let after = ascii_text('a', AFTER_CARET_TOKENS, 1);
    let surroundings = Surroundings {
        window_title: Some(title),
        field_labels: FieldLabels {
            name: Some(label),
            placeholder: Some(hint),
            ..FieldLabels::default()
        },
        ..with_text_after(&after)
    };

    let preface = preface(&Writer::default(), &surroundings, Some(&clipboard), None);

    assert_eq!(
        preface,
        framed(&format!(
            "Where I am typing: Title: {}; Field: {}; Hint: {}\nText on my clipboard: “{}”\nThe text that comes right after the part that I am typing now: “{}”",
            ascii_text('t', WINDOW_TITLE_TOKENS, 0),
            ascii_text('l', FIELD_LABEL_TOKENS, 0),
            ascii_text('h', FIELD_LABEL_TOKENS, 0),
            ascii_text('c', CLIPBOARD_TOKENS, 0),
            ascii_text('a', AFTER_CARET_TOKENS, 0)
        ))
    );
}

/// Returns the estimated tokens of the text after the caret in `preface`.
fn tokens_after_caret(preface: &str) -> u32 {
    let (_, after) = preface
        .split_once("The text that comes right after the part that I am typing now: “")
        .expect("the preface has text after the caret");
    estimated_tokens(after.trim_end_matches('”')).0
}

#[test]
fn text_after_the_caret_keeps_300_tokens_in_an_email_and_100_in_other_places() {
    let places = ["com.apple.mail", "com.apple.notes"].map(|app_id| Surroundings {
        app_id: Some(app_id.to_owned()),
        ..with_text_after(&"a".repeat(1500))
    });

    let kept_tokens =
        places.map(|place| tokens_after_caret(&preface(&Writer::default(), &place, None, None)));

    assert_eq!(kept_tokens, [300, 100]);
}

#[test]
fn platform_reads_the_text_after_the_caret_that_fills_the_budget_of_an_email() {
    let read = "a".repeat(MAX_CHARS_AFTER_CARET);

    let tokens = estimated_tokens(&read);

    assert_eq!(tokens, TokenCount(300));
}

fn screen(lines: &[(&str, i32)]) -> ScreenText {
    let line = |&(text, top): &(&str, i32)| ScreenLine {
        text: text.to_owned(),
        confidence: Confidence::CERTAIN,
        frame: ScreenRect {
            left: 0,
            top,
            right: 600,
            bottom: top + 20,
        },
    };
    ScreenText {
        lines: lines.iter().map(line).collect(),
        caret: None,
        field: ScreenRect {
            left: 0,
            top: 500,
            right: 600,
            bottom: 540,
        },
    }
}

fn screen_part(text: &ScreenText) -> ScreenPart<'_> {
    ScreenPart {
        text,
        max_tokens: TokenCount(300),
        shown_above: &[],
        typed: "",
    }
}

#[test]
fn text_after_the_caret_goes_last_after_the_screen_text_below_and_above_the_field() {
    let screen = screen(&[
        ("See you at 7?", 400),
        ("Sent from my phone", 600),
        ("From: Sam", 300),
    ]);

    let preface = preface(
        &Writer::default(),
        &with_text_after("Best, Ana"),
        Some("1Z999"),
        Some(screen_part(&screen)),
    );

    assert_eq!(
        preface,
        framed(
            "Text on my clipboard: “1Z999”\nBelow the field on my screen:\nSent from my phone\nAbove the field on my screen:\nFrom: Sam\nSee you at 7?\nThe last line above the field on my screen:\nSee you at 7?\nThe text that comes right after the part that I am typing now: “Best, Ana”"
        )
    );
}

#[test]
fn screen_text_stands_without_quotes_on_the_lines_after_its_label() {
    let screen = screen(&[("See you at 7?", 400), ("Sent from my phone", 600)]);

    let preface = preface(
        &Writer::default(),
        &Surroundings::default(),
        None,
        Some(screen_part(&screen)),
    );

    assert_eq!(
        preface,
        framed(
            "Below the field on my screen:\nSent from my phone\nAbove the field on my screen:\nSee you at 7?\nThe last line above the field on my screen:\nSee you at 7?"
        )
    );
}

#[test]
fn last_line_above_the_field_comes_again_after_the_screen_text() {
    let screen = screen(&[("From: Sam", 300), ("See you at 7?", 400)]);

    let preface = preface(
        &Writer::default(),
        &Surroundings::default(),
        None,
        Some(screen_part(&screen)),
    );

    assert_eq!(
        preface,
        framed(
            "Above the field on my screen:\nFrom: Sam\nSee you at 7?\nThe last line above the field on my screen:\nSee you at 7?"
        )
    );
}

#[test]
fn last_line_above_the_field_that_comes_again_is_the_nearest_line_with_a_letter() {
    let screens = [
        screen(&[("See you at 7?", 400), ("2", 440)]),
        screen(&[("Вечером увидимся", 400), ("12 + 3", 440)]),
    ];

    let last_lines = screens.each_ref().map(|screen| {
        preface(
            &Writer::default(),
            &Surroundings::default(),
            None,
            Some(screen_part(screen)),
        )
        .rsplit('\n')
        .next()
        .map(str::to_owned)
    });

    assert_eq!(
        last_lines,
        [
            Some("See you at 7?".to_owned()),
            Some("Вечером увидимся".to_owned())
        ]
    );
}

#[test]
fn screen_text_without_a_letter_above_the_field_has_no_last_line_above_the_field() {
    let screen = screen(&[("12", 400), ("3", 440)]);

    let preface = preface(
        &Writer::default(),
        &Surroundings::default(),
        None,
        Some(screen_part(&screen)),
    );

    assert_eq!(preface, framed("Above the field on my screen:\n12\n3"));
}

/// A terminal without a caret: its field is the whole screen and hides its text.
fn terminal() -> (Surroundings, ScreenText) {
    let surroundings = Surroundings {
        has_unreadable_text: true,
        ..Surroundings::default()
    };
    let screen = ScreenText {
        field: ScreenRect {
            left: 0,
            top: 0,
            right: 600,
            bottom: 800,
        },
        ..screen(&[
            ("Build finished", 300),
            ("$ git sta", 320),
            ("main | 3 agents", 760),
        ])
    };
    (surroundings, screen)
}

#[test]
fn terminal_screen_without_the_row_of_the_caret_has_no_last_line_above_the_field() {
    let (surroundings, screen) = terminal();

    let preface = preface(
        &Writer::default(),
        &surroundings,
        None,
        Some(screen_part(&screen)),
    );

    assert_eq!(
        preface,
        framed("Above the field on my screen:\nBuild finished\n$ git sta\nmain | 3 agents")
    );
}

#[test]
fn terminal_line_with_the_typed_text_gives_the_last_line_above_the_field() {
    let (surroundings, screen) = terminal();
    let part = ScreenPart {
        typed: "git sta",
        ..screen_part(&screen)
    };

    let preface = preface(&Writer::default(), &surroundings, None, Some(part));

    assert_eq!(
        preface,
        framed(
            "Below the field on my screen:\nmain | 3 agents\nAbove the field on my screen:\nBuild finished\nThe last line above the field on my screen:\nBuild finished"
        )
    );
}

#[test]
fn screen_text_below_the_field_has_no_last_line_above_the_field() {
    let screen = screen(&[("Sent from my phone", 600)]);

    let preface = preface(
        &Writer::default(),
        &Surroundings::default(),
        None,
        Some(screen_part(&screen)),
    );

    assert_eq!(
        preface,
        framed("Below the field on my screen:\nSent from my phone")
    );
}

#[test]
fn last_line_above_the_field_comes_again_only_when_it_fits() {
    let screen = screen(&[("Dinner on Saturday?", 300), ("Hi", 480)]);

    let preface = preface(
        &Writer::default(),
        &surroundings_leaving(1),
        None,
        Some(screen_part(&screen)),
    );

    assert!(
        preface.ends_with("\nAbove the field on my screen:\nHi"),
        "{preface}"
    );
}

#[test]
fn screen_text_fits_in_what_the_preface_has_left() {
    let screen = screen(&[("Dinner on Saturday?", 300), ("Hi", 480)]);

    let preface = preface(
        &Writer::default(),
        &surroundings_leaving(2),
        None,
        Some(screen_part(&screen)),
    );

    assert!(
        preface.ends_with(
            "\nAbove the field on my screen:\nHi\nThe last line above the field on my screen:\nHi"
        ),
        "{preface}"
    );
}

#[test]
fn screen_text_keeps_whole_lines() {
    let screen = screen(&[("abc", 400), ("def", 420)]);

    let preface = preface(
        &Writer::default(),
        &surroundings_leaving(2),
        None,
        Some(screen_part(&screen)),
    );

    assert!(
        preface.ends_with("\nAbove the field on my screen:\nabc\ndef"),
        "{preface}"
    );
}

#[test]
fn screen_without_lines_adds_nothing() {
    let preface = preface(
        &Writer::default(),
        &Surroundings::default(),
        None,
        Some(screen_part(&screen(&[]))),
    );

    assert_eq!(preface, FRAME);
}

#[test]
fn earlier_writing_goes_between_the_place_and_the_clipboard() {
    let surroundings = Surroundings {
        field_text: Some(FieldText {
            before_caret: "Hi ".to_owned(),
            after_caret: "Best, Ana".to_owned(),
        }),
        ..surroundings(Some("Mail"), None)
    };

    let preface = preface(
        &examples(&["Cheers,\nTom", "See you soon!"]),
        &surroundings,
        Some("1Z999"),
        None,
    );

    assert_eq!(
        preface,
        framed(
            "Where I am typing: App: Mail\nMy earlier writing:\n“Cheers,\nTom\n”\n“See you soon!\n”\nText on my clipboard: “1Z999”\nThe text that comes right after the part that I am typing now: “Best, Ana”"
        )
    );
}

#[test]
fn example_tells_how_many_days_ago_the_writer_wrote_it() {
    let writer = Writer {
        examples: [0, 1, 4, 20]
            .map(|days_ago| Example {
                text: "See you soon!".to_owned(),
                days_ago: Some(days_ago),
            })
            .to_vec(),
        ..Writer::default()
    };

    let preface = preface(&writer, &Surroundings::default(), None, None);

    assert_eq!(
        preface,
        framed(
            "My earlier writing:\n(today) “See you soon!\n”\n(yesterday) “See you soon!\n”\n(4 days ago) “See you soon!\n”\n(2 weeks ago) “See you soon!\n”"
        )
    );
}

#[test]
fn other_examples_are_no_news_and_other_words_around_the_field_are() {
    let preface_with = |example_text: &str, title: &str| {
        let surroundings = surroundings(None, Some(title));
        preface_with_screen_lines(&examples(&[example_text]), &surroundings, None, None, Vec::new()).0
    };
    let older = preface_with("See you soon!", "Lake trip");

    let has_news = [
        preface_with("The invoice of the lodge arrives on Friday.", "Lake trip"),
        preface_with("See you soon!", "Invoice of the lodge near the mountains"),
    ]
    .map(|newer| newer.has_news_since(&older, ""));

    assert_eq!(has_news, [false, true]);
}

/// Whether a read of a terminal tells the row of the caret below its lines.
#[derive(Clone, Copy)]
enum CaretRow {
    Known,
    Unknown,
}

/// Returns the preface in a terminal whose screen shows `lines` from top to bottom.
fn terminal_preface(lines: &[&str], caret_row: CaretRow) -> Preface {
    let (surroundings, screen_of_terminal) = terminal();
    let rows = (0..)
        .zip(lines)
        .map(|(row, &text)| (text, 300 + 20 * row))
        .collect::<Vec<_>>();
    let screen = ScreenText {
        lines: screen(&rows).lines,
        caret: match caret_row {
            CaretRow::Known => Some(ScreenRect {
                left: 20,
                top: 700,
                right: 30,
                bottom: 720,
            }),
            CaretRow::Unknown => None,
        },
        ..screen_of_terminal
    };
    let writer = Writer::default();
    preface_with_screen_lines(
        &writer,
        &surroundings,
        None,
        Some(screen_part(&screen)),
        Vec::new(),
    )
    .0
}

#[test]
fn last_line_above_the_field_is_news_only_when_the_older_preface_did_not_show_it() {
    const BUILD: &str = "Build finished";
    const QUESTION: &str = "Run the tests?";
    const ANSWER: &str = "Yes please";
    let known = |lines: &[&str]| terminal_preface(lines, CaretRow::Known);
    let unknown = |lines: &[&str]| terminal_preface(lines, CaretRow::Unknown);
    let changes = [
        (
            "the last line goes away",
            known(&[BUILD, QUESTION]),
            unknown(&[BUILD, QUESTION]),
        ),
        (
            "the last line comes back",
            unknown(&[BUILD, QUESTION]),
            known(&[BUILD, QUESTION]),
        ),
        (
            "a new line comes",
            known(&[BUILD, QUESTION]),
            known(&[BUILD, QUESTION, ANSWER]),
        ),
        (
            "a new line comes while the row of the caret comes back",
            unknown(&[BUILD, QUESTION]),
            known(&[BUILD, QUESTION, ANSWER]),
        ),
        (
            "the new line goes away",
            known(&[BUILD, QUESTION, ANSWER]),
            known(&[BUILD, QUESTION]),
        ),
        (
            "a new line repeats the text of an older line",
            known(&[ANSWER, QUESTION]),
            known(&[ANSWER, QUESTION, ANSWER]),
        ),
        ("the first line comes", known(&[]), known(&[ANSWER])),
    ];

    let news = changes
        .each_ref()
        .map(|(name, older, newer)| (*name, newer.has_news_since(older, "")));

    assert_eq!(
        news,
        [
            ("the last line goes away", false),
            ("the last line comes back", false),
            ("a new line comes", true),
            ("a new line comes while the row of the caret comes back", true),
            ("the new line goes away", false),
            ("a new line repeats the text of an older line", true),
            ("the first line comes", true),
        ]
    );
}

#[test]
fn line_above_the_typed_line_is_news_when_the_older_preface_took_the_typed_line_for_the_last_line() {
    let older = terminal_preface(&["Run the tests?", "❯ yes, only the"], CaretRow::Known);
    let newer = terminal_preface(&["Run the tests?"], CaretRow::Known);

    let news = ["yes, only the new", "run all"].map(|typed| newer.has_news_since(&older, typed));

    assert_eq!(news, [true, false]);
}

#[test]
fn earlier_writing_drops_the_older_examples_that_do_not_fit() {
    let newest = ascii_text('n', HISTORY_TOKENS, 0);
    let older = format!("{} end", "word ".repeat(30));

    let preface = preface(
        &examples(&[&older, "first words", &newest]),
        &Surroundings::default(),
        None,
        None,
    );

    assert_eq!(preface, framed(&format!("My earlier writing:\n“{newest}\n”")));
}

#[test]
fn earlier_writing_cuts_an_example_at_the_start_of_a_word() {
    let newest = ascii_text('n', TokenCount(HISTORY_TOKENS.0 - 4), 0);

    let preface = preface(
        &examples(&["one two three", "end of the example", &newest]),
        &Surroundings::default(),
        None,
        None,
    );

    assert_eq!(
        preface,
        framed(&format!("My earlier writing:\n“the example\n”\n“{newest}\n”"))
    );
}

#[test]
fn prompt_puts_a_blank_line_and_a_heading_between_preface_and_text() {
    let cases = [
        (
            "Dear Sir",
            "Formal.\n\nThe part of my writing that I am typing now:\nDear Sir",
        ),
        ("", "Formal.\n\nThe part of my writing that I am typing now:\n"),
    ];

    let prompts = cases.map(|(text_before, _)| prompt("Formal.", text_before));

    assert_eq!(prompts, cases.map(|(_, prompt)| Prompt(prompt.to_owned())));
}

#[test]
fn frame_lines_keep_the_label_of_the_place_without_the_place() {
    let place = surroundings(
        Some("Safari"),
        Some("Contact the landlord - 22 Baker Lane, Flat 4"),
    );

    let lines = frame_lines(&Writer::default(), &place, None);

    assert_eq!(lines, [FRAME, "Where I am typing:", TEXT_HEADING]);
}

#[test]
fn earlier_text_ends_with_a_line_break_before_its_closing_quote() {
    let preface = preface(&examples(&["Thanks,\nTom"]), &Surroundings::default(), None, None);

    assert_eq!(preface, framed("My earlier writing:\n“Thanks,\nTom\n”"));
}

#[test]
fn each_topic_word_of_the_labels_is_a_word_of_a_label() {
    let label_words = LABELS
        .iter()
        .flat_map(|label| label.split(|character: char| !character.is_alphanumeric()))
        .map(str::to_lowercase)
        .collect::<Vec<_>>();

    let missing = LABEL_TOPIC_WORDS
        .into_iter()
        .filter(|word| !label_words.iter().any(|label_word| label_word == word))
        .collect::<Vec<_>>();

    assert_eq!(missing, Vec::<&str>::new());
}

#[test]
fn age_label_is_how_the_preface_writes_the_age_of_an_earlier_text() {
    let cases = [
        ("today", true),
        ("yesterday", true),
        ("4 days ago", true),
        ("3 weeks ago", true),
        ("1 days ago", false),
        ("20 days ago", false),
        ("a week ago", false),
        ("Monday", false),
    ];

    let found = cases.map(|(text, _)| is_age_label(text));

    assert_eq!(found, cases.map(|(_, is_age)| is_age));
}

#[test]
fn frame_lines_keep_the_placeholder_of_the_field() {
    let field = Surroundings {
        field_labels: FieldLabels {
            name: Some("Message body".to_owned()),
            placeholder: Some("Write a reply".to_owned()),
            ..FieldLabels::default()
        },
        ..Surroundings::default()
    };

    let lines = frame_lines(&Writer::default(), &field, None);

    assert_eq!(
        lines,
        [FRAME, "Where I am typing:", "Write a reply", TEXT_HEADING]
    );
}

#[test]
fn frame_lines_leave_out_the_other_labels_of_the_field() {
    let named = Surroundings {
        field_labels: named_field("Message body"),
        ..Surroundings::default()
    };

    let lines = frame_lines(&Writer::default(), &named, None);

    assert_eq!(lines, [FRAME, "Where I am typing:", TEXT_HEADING]);
}

#[test]
fn frame_lines_keep_the_notes_of_an_example() {
    let notes = WriterNotes::default();
    let writer = Writer {
        notes: &notes.0,
        notes_origin: NotesOrigin::Example,
        ..Writer::default()
    };

    let lines = frame_lines(&writer, &Surroundings::default(), None);

    assert_eq!(lines, [FRAME, "Notes about me: ", notes.0.as_str(), TEXT_HEADING]);
}

#[test]
fn frame_lines_leave_out_the_own_notes_of_the_writer() {
    let lines = frame_lines(&notes("I am a nurse."), &Surroundings::default(), None);

    assert_eq!(lines, [FRAME, "Notes about me: ", TEXT_HEADING]);
}

#[test]
fn notes_of_an_example_in_any_language_of_the_ui_come_from_the_example() {
    let cases = [
        (WriterNotes::default(), NotesOrigin::Example),
        (
            WriterNotes::default_for(UiLanguage::Spanish),
            NotesOrigin::Example,
        ),
        (WriterNotes("I am a nurse.".to_owned()), NotesOrigin::Own),
    ];

    let origins = cases.each_ref().map(|(notes, _)| NotesOrigin::of(notes));

    assert_eq!(origins, cases.map(|(_, origin)| origin));
}

#[test]
fn frame_lines_leave_out_the_earlier_texts() {
    let writer = examples(&["Hi Tom,\nthe report is ready for you now"]);

    let lines = frame_lines(&writer, &Surroundings::default(), None);

    assert_eq!(lines, [FRAME, "My earlier writing:", TEXT_HEADING]);
}

#[test]
fn frame_lines_keep_the_labels_after_a_clipboard_text_with_an_open_quote() {
    let field = Surroundings {
        field_text: Some(FieldText {
            before_caret: String::new(),
            after_caret: "See you then.".to_owned(),
        }),
        ..Surroundings::default()
    };

    let lines = frame_lines(&Writer::default(), &field, Some("He said “hi"));

    assert_eq!(
        lines,
        [
            FRAME,
            "Text on my clipboard: ",
            "The text that comes right after the part that I am typing now: ",
            TEXT_HEADING
        ]
    );
}

#[test]
fn frame_lines_leave_out_a_clipboard_text_with_a_closing_quote_alone() {
    let clipboard = "the size” of the new office plan";

    let lines = frame_lines(&Writer::default(), &Surroundings::default(), Some(clipboard));

    assert_eq!(lines, [FRAME, "Text on my clipboard: ", TEXT_HEADING]);
}

#[test]
fn frame_lines_leave_out_screen_lines_that_end_with_a_colon_as_a_label_does() {
    let screen = screen(&[("Notes for tomorrow:", 300), ("Plan for the week:", 600)]);

    let lines = preface_with_screen_lines(
        &Writer::default(),
        &with_text_after("Best, Ana"),
        None,
        Some(screen_part(&screen)),
        Vec::new(),
    )
    .0
    .frame_lines;

    assert_eq!(
        lines,
        [
            FRAME,
            "Below the field on my screen:",
            "Above the field on my screen:",
            LAST_LINE_LABEL,
            "The text that comes right after the part that I am typing now: ",
            TEXT_HEADING
        ]
    );
}

/// Returns the frame lines of the preface for the `writer`, the `surroundings` and the
/// `clipboard` text.
fn frame_lines(writer: &Writer<'_>, surroundings: &Surroundings, clipboard: Option<&str>) -> Vec<String> {
    preface_with_screen_lines(writer, surroundings, clipboard, None, Vec::new())
        .0
        .frame_lines
}

/// Returns a preface with each part at its cap, until the parts fill [`PREFACE_TOKENS`], and with
/// the screens of three other apps.
fn full_preface() -> String {
    let notes = ascii_text('n', NOTES_TOKENS, 1);
    let name = ascii_text('m', NAME_TOKENS, 1);
    let earlier_text = "See you soon. ".repeat(100);
    let writer = Writer {
        notes: &notes,
        name: &name,
        examples: vec![example(&earlier_text), example(&earlier_text)],
        ..Writer::default()
    };
    let surroundings = Surroundings {
        app_id: Some("com.apple.mail".to_owned()),
        window_title: Some(ascii_text('t', WINDOW_TITLE_TOKENS, 1)),
        field_labels: FieldLabels {
            name: Some(ascii_text('l', FIELD_LABEL_TOKENS, 1)),
            placeholder: Some(ascii_text('h', FIELD_LABEL_TOKENS, 1)),
            ..FieldLabels::default()
        },
        ..with_text_after(&"a".repeat(MAX_CHARS_AFTER_CARET))
    };
    let line = "See you at the lake on Friday, and bring the red tent. ".repeat(4);
    let lines = (0..24)
        .map(|index| (line.as_str(), 20 * index))
        .collect::<Vec<_>>();
    let screen = screen(&lines);
    let screen_part = ScreenPart {
        text: &screen,
        max_tokens: TokenCount(800),
        shown_above: &[],
        typed: "",
    };
    let clipboard = ascii_text('c', CLIPBOARD_TOKENS, 1);
    preface_with_screen_lines(
        &writer,
        &surroundings,
        Some(&clipboard),
        Some(screen_part),
        full_previous_screens().to_vec(),
    )
    .0
    .text
}

/// Returns the screens of three other apps, each at the cap of the lines of one app.
fn full_previous_screens() -> [PreviousScreen; 3] {
    ["Numbers", "Pages", "Terminal"].map(|app_name| PreviousScreen {
        app_name: Some(app_name.to_owned()),
        lines: ascii_text('s', TokenCount(300), 0),
    })
}

#[test]
fn graphics_card_context_holds_a_full_preface_the_longest_text_and_the_longest_suggestion() {
    let limits = Settings {
        backend: Backend::Metal,
        ..Settings::default()
    }
    .text_limits();
    let longest_text = "a".repeat(limits.max_chars);

    let prompt_tokens = estimated_tokens(&prompt(&full_preface(), &longest_text).0);

    let room = limits.context_tokens.0 - SuggestionLength::VeryLong.max_tokens().0;
    assert!(prompt_tokens.0 <= room, "{prompt_tokens:?} in {room}");
}

#[test]
fn screens_of_earlier_apps_take_no_text_from_another_part() {
    let earlier_text = "See you soon. ".repeat(100);
    let writer = examples(&[&earlier_text]);
    let place = surroundings_leaving(500);
    let screens = full_previous_screens();
    let preface_with = |count: usize| {
        preface_with_screen_lines(&writer, &place, None, None, screens[..count].to_vec())
            .0
            .text
    };

    let with_three = preface_with(3);

    let earlier_screens = ["Pages", "Terminal"]
        .map(|app_name| {
            let lines = &screens[0].lines;
            format!("The screen of the app that I used before that: {app_name}\n“{lines}\n”\n")
        })
        .concat();
    assert_eq!(with_three.replace(&earlier_screens, ""), preface_with(1));
}
