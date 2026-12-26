//! The tests of the examples that a prompt shows.

use super::*;
use crate::desktop::{Confidence, ScreenLine, ScreenRect};
use crate::history::reply_words_of;
use crate::history::store::session_texts;
use crate::history::test_support::{entry, mail, shared};

fn field_in(app_id: &str, domain: Option<&str>, before_caret: &str) -> Surroundings {
    Surroundings {
        app_id: Some(app_id.to_owned()),
        domain: domain.map(str::to_owned),
        field_text: Some(FieldText {
            before_caret: before_caret.to_owned(),
            after_caret: String::new(),
        }),
        ..Surroundings::default()
    }
}

fn examples_with(
    entries: &[HistoryEntry],
    surroundings: &Surroundings,
    screen: Option<&ScreenText>,
    matching_examples: usize,
) -> Vec<String> {
    examples_after_typing(entries, surroundings, "", screen, matching_examples)
}

fn examples_after_typing(
    entries: &[HistoryEntry],
    surroundings: &Surroundings,
    typed: &str,
    screen: Option<&ScreenText>,
    matching_examples: usize,
) -> Vec<String> {
    let texts = session_texts(entries, surroundings, &shared());
    examples(&texts, surroundings, typed, screen, matching_examples)
        .into_iter()
        .map(|example| example.text)
        .collect()
}

fn examples_in(entries: &[HistoryEntry], surroundings: &Surroundings) -> Vec<String> {
    examples_with(entries, surroundings, None, 2)
}

fn field_with_title(app_id: &str, before_caret: &str, window_title: Option<&str>) -> Surroundings {
    Surroundings {
        window_title: window_title.map(str::to_owned),
        ..field_in(app_id, None, before_caret)
    }
}

fn bluefin_entries() -> Vec<HistoryEntry> {
    vec![
        mail("Bluefin launch plan: the budget goes to the demo."),
        entry("Text of another app", "com.apple.Notes", None),
        mail("Weekend trip to the lake with the kids, back on Sunday."),
        mail("Bluefin budget review with Dana tomorrow morning."),
    ]
}

#[test]
fn examples_are_the_two_texts_of_the_app_that_match_the_text_near_the_caret_oldest_first() {
    let examples = examples_in(
        &bluefin_entries(),
        &field_in("com.apple.mail", None, "Update on the Bluefin budget"),
    );

    assert_eq!(
        examples,
        [
            "Bluefin launch plan: the budget goes to the demo.",
            "Bluefin budget review with Dana tomorrow morning."
        ]
    );
}

#[test]
fn examples_are_the_two_newest_texts_of_the_app_when_no_text_matches() {
    let examples = examples_in(&bluefin_entries(), &field_in("com.apple.mail", None, "Hi Sam"));

    assert_eq!(
        examples,
        [
            "Weekend trip to the lake with the kids, back on Sunday.",
            "Bluefin budget review with Dana tomorrow morning."
        ]
    );
}

fn large_mail_place() -> Vec<HistoryEntry> {
    let mut entries = bluefin_entries();
    entries.extend([
        mail("Dinner with Ana and Leo on Friday at eight."),
        mail("The printer on the second floor works again."),
        entry("Text of another mail app", "OUTLOOK.EXE", None),
    ]);
    entries
}

#[test]
fn one_wanted_match_gives_only_the_best_matching_text_of_a_large_place() {
    let surroundings = field_in("com.apple.mail", None, "Update on the Bluefin budget");

    let examples = examples_with(&large_mail_place(), &surroundings, None, 1);

    assert_eq!(examples, ["Bluefin budget review with Dana tomorrow morning."]);
}

#[test]
fn newest_texts_of_a_small_place_fill_the_second_example() {
    let surroundings = field_in("com.apple.mail", None, "Update on the Bluefin budget");

    let examples = examples_with(&bluefin_entries(), &surroundings, None, 1);

    assert_eq!(
        examples,
        [
            "Weekend trip to the lake with the kids, back on Sunday.",
            "Bluefin budget review with Dana tomorrow morning."
        ]
    );
}

const CHAT_APP: &str = "net.whatsapp.WhatsApp";

fn chat_in(window_title: &str, text: &str) -> HistoryEntry {
    HistoryEntry {
        typing_context: Some(window_title.to_lowercase()),
        ..entry(text, CHAT_APP, None)
    }
}

fn family_chats() -> Vec<HistoryEntry> {
    vec![
        chat_in("Mamá", "Hola mami! Ya llegué a Lima, el hotel está lindo."),
        chat_in("Nacho", "Wena hermanito, la mamá llega el sábado a almorzar."),
        chat_in("Mamá", "Mami, el dentista me cambió la hora para el jueves."),
        chat_in("Nacho", "Hermanito, ¿me ayudas con el camión de la mudanza?"),
        entry("Wena, el camión está listo para el sábado.", CHAT_APP, None),
    ]
}

fn chat_in_window(window_title: &str, before_caret: &str) -> Surroundings {
    Surroundings {
        app_name: Some("WhatsApp".to_owned()),
        ..field_with_title(CHAT_APP, before_caret, Some(window_title))
    }
}

#[test]
fn title_word_does_not_match_a_text_of_another_typing_context() {
    let surroundings = chat_in_window("Mamá", "Ok ");

    let examples = examples_in(&family_chats(), &surroundings);

    assert_eq!(examples, ["Mami, el dentista me cambió la hora para el jueves."]);
}

#[test]
fn title_word_that_names_the_app_matches_no_text() {
    let mut entries = family_chats();
    entries.push(entry("Te mando las fotos por WhatsApp.", CHAT_APP, None));
    let surroundings = chat_in_window("WhatsApp", "Ok ");

    let examples = examples_in(&entries, &surroundings);

    assert_eq!(examples, Vec::<&str>::new());
}

#[test]
fn text_of_another_typing_context_matches_the_words_of_the_field() {
    let surroundings = chat_in_window("Mamá", "La mamá llega el sábado a ");

    let examples = examples_with(&family_chats(), &surroundings, None, 1);

    assert_eq!(examples, ["Wena hermanito, la mamá llega el sábado a almorzar."]);
}

fn notes(text: &str) -> HistoryEntry {
    entry(text, "com.apple.Notes", None)
}

const KESTREL_NOTE: &str = "Kestrel portal: carrier sign-in goes through the Pinwheel gateway.";

#[test]
fn matching_text_of_another_app_fills_a_free_example() {
    let mut entries = large_mail_place();
    entries.push(notes(KESTREL_NOTE));
    let surroundings = field_in(
        "com.apple.mail",
        None,
        "Update on the Kestrel portal: carrier sign-in",
    );

    let examples = examples_with(&entries, &surroundings, None, 1);

    assert_eq!(examples, [KESTREL_NOTE]);
}

#[test]
fn matching_text_of_another_app_never_takes_the_place_of_a_text_of_the_place() {
    let mut entries = large_mail_place();
    entries.push(notes(
        "Update: Bluefin budget review, the Bluefin budget goes to the launch demo.",
    ));
    let surroundings = field_in("com.apple.mail", None, "Update on the Bluefin budget");

    let examples = examples_with(&entries, &surroundings, None, 1);

    assert_eq!(examples, ["Bluefin budget review with Dana tomorrow morning."]);
}

#[test]
fn text_of_another_app_needs_three_topic_words_of_the_field() {
    let mut entries = large_mail_place();
    entries.push(notes("Kestrel portal ideas for the lake trip this week."));
    let surroundings = field_in(
        "com.apple.mail",
        None,
        "Update on the Kestrel portal: carrier sign-in",
    );

    let examples = examples_with(&entries, &surroundings, None, 1);

    assert_eq!(examples, Vec::<&str>::new());
}

const TERMINAL_APP: &str = "com.example.console";
const INVOICE_PROMPT: &str = "make the invoice export stream the CSV rows";

fn terminal_texts() -> Vec<HistoryEntry> {
    [
        "add my console theme to the dotfiles repo",
        INVOICE_PROMPT,
        "git push origin main",
        "yes, go ahead",
        "explain the cleanup cron",
    ]
    .map(|text| entry(text, TERMINAL_APP, None))
    .to_vec()
}

fn terminal_window() -> Surroundings {
    Surroundings {
        app_name: Some("Console".to_owned()),
        app_id: Some(TERMINAL_APP.to_owned()),
        window_title: Some("Console".to_owned()),
        has_unreadable_text: true,
        shows_text_only_on_screen: true,
        ..Surroundings::default()
    }
}

#[test]
fn typed_text_of_a_screen_only_field_picks_the_matching_text() {
    let typed = "The invoice export times out. ";

    let examples = examples_after_typing(&terminal_texts(), &terminal_window(), typed, None, 2);

    assert_eq!(examples, [INVOICE_PROMPT]);
}

#[test]
fn newest_texts_fill_the_examples_of_a_screen_only_field_without_a_match() {
    let typed = "Fix the login page. ";

    let examples = examples_after_typing(&terminal_texts(), &terminal_window(), typed, None, 2);

    assert_eq!(examples, ["yes, go ahead", "explain the cleanup cron"]);
}

#[test]
fn typed_text_of_a_field_that_the_platform_reads_matches_no_text() {
    let surroundings = field_in("com.apple.mail", None, "Hi Sam");

    let examples = examples_after_typing(&large_mail_place(), &surroundings, "Bluefin budget", None, 2);

    assert_eq!(examples, Vec::<&str>::new());
}

#[test]
fn large_place_without_matching_texts_has_no_examples() {
    let examples = examples_in(&large_mail_place(), &field_in("com.apple.mail", None, "Hi Sam"));

    assert_eq!(examples, Vec::<&str>::new());
}

#[test]
fn title_of_the_window_tells_the_topic_and_the_newest_text_fills_the_second_place() {
    let surroundings = field_with_title("com.apple.mail", "Hi Sam", Some("Launch"));

    let examples = examples_in(&bluefin_entries(), &surroundings);

    assert_eq!(
        examples,
        [
            "Bluefin launch plan: the budget goes to the demo.",
            "Bluefin budget review with Dana tomorrow morning."
        ]
    );
}

#[test]
fn title_words_beside_the_name_of_the_app_tell_the_topic() {
    let surroundings = Surroundings {
        app_name: Some("Mail".to_owned()),
        ..field_with_title(
            "com.apple.mail",
            "Hi Sam",
            Some("Mail merge for the Bluefin launch"),
        )
    };

    let examples = examples_in(&large_mail_place(), &surroundings);

    assert_eq!(
        examples,
        [
            "Bluefin launch plan: the budget goes to the demo.",
            "Bluefin budget review with Dana tomorrow morning."
        ]
    );
}

#[test]
fn text_on_the_screen_tells_the_topic_and_the_newest_text_fills_the_second_place() {
    let screen = ScreenText {
        lines: vec![ScreenLine {
            text: "Launch".to_owned(),
            confidence: Confidence::CERTAIN,
            frame: ScreenRect::default(),
        }],
        ..ScreenText::default()
    };

    let examples = examples_with(
        &bluefin_entries(),
        &field_in("com.apple.mail", None, "Hi Sam"),
        Some(&screen),
        2,
    );

    assert_eq!(
        examples,
        [
            "Bluefin launch plan: the budget goes to the demo.",
            "Bluefin budget review with Dana tomorrow morning."
        ]
    );
}

#[test]
fn text_beside_the_field_on_the_screen_tells_no_topic() {
    let screen = ScreenText {
        lines: vec![ScreenLine {
            text: "Launch".to_owned(),
            confidence: Confidence::CERTAIN,
            frame: ScreenRect {
                left: 0,
                top: 100,
                right: 250,
                bottom: 120,
            },
        }],
        caret: None,
        field: ScreenRect {
            left: 300,
            top: 500,
            right: 1400,
            bottom: 600,
        },
    };

    let examples = examples_with(
        &bluefin_entries(),
        &field_in("com.apple.mail", None, "Hi Sam"),
        Some(&screen),
        2,
    );

    assert_eq!(
        examples,
        [
            "Weekend trip to the lake with the kids, back on Sunday.",
            "Bluefin budget review with Dana tomorrow morning."
        ]
    );
}

#[test]
fn rare_word_counts_more_than_a_word_of_many_texts() {
    let entries = [
        mail("Meeting notes on the roof"),
        mail("Meeting notes on the garden"),
        mail("Meeting notes on the garage"),
        mail("A zebra at the zoo"),
        entry("Text of another app", "com.apple.Notes", None),
    ];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, "meeting zebra"));

    assert_eq!(examples, ["Meeting notes on the garage", "A zebra at the zoo"]);
}

#[test]
fn examples_in_a_browser_come_from_the_same_domain_in_any_browser() {
    let entries = [
        entry("Review from Safari", "com.apple.Safari", Some("github.com")),
        entry(
            "Mail in the same browser",
            "com.google.Chrome",
            Some("mail.google.com"),
        ),
    ];

    let examples = examples_in(
        &entries,
        &field_in("com.google.Chrome", Some("github.com"), "LGTM"),
    );

    assert_eq!(examples, ["Review from Safari"]);
}

#[test]
fn text_of_a_web_page_is_no_example_in_its_browser_outside_of_a_page() {
    let entries = [entry(
        "Review of the pull request",
        "com.google.Chrome",
        Some("github.com"),
    )];

    let examples = examples_in(&entries, &field_in("com.google.Chrome", None, "Hi"));

    assert_eq!(examples, Vec::<&str>::new());
}

#[test]
fn example_keeps_the_start_and_the_end_of_a_long_text_from_a_word() {
    let entries = [mail(&format!("Hola equipo, {}fin", "word ".repeat(120)))];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, ""));

    assert_eq!(
        examples,
        [format!(
            "Hola equipo, {} … {}fin",
            "word ".repeat(17).trim_end(),
            "word ".repeat(75)
        )]
    );
}

#[test]
fn example_of_a_text_with_wide_characters_keeps_fewer_characters() {
    let entries = [mail(&format!("Hola equipo, {}fin", "ñu ".repeat(200)))];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, ""));

    assert_eq!(
        examples,
        [format!(
            "Hola equipo, {} … {}fin",
            "ñu ".repeat(17).trim_end(),
            "ñu ".repeat(75)
        )]
    );
}

#[test]
fn example_keeps_all_of_a_text_that_fits() {
    let text = format!("Hola equipo, {}fin", "word ".repeat(90));
    let entries = [mail(&text)];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, ""));

    assert_eq!(examples, [text]);
}

#[test]
fn place_without_texts_gets_the_newest_text_of_another_app_with_the_same_format() {
    let entries = [
        entry("Chat text of the writer", "net.whatsapp.WhatsApp", None),
        entry("Mail text of the writer", "com.apple.mail", None),
        entry("Newest chat text of the writer", "com.hnc.Discord", None),
        entry("Newest mail text of the writer", "OUTLOOK.EXE", None),
    ];

    let examples = examples_in(&entries, &field_in("com.tinyspeck.slackmacgap", None, "Hi"));

    assert_eq!(examples, ["Newest chat text of the writer"]);
}

#[test]
fn place_without_texts_gets_no_text_of_another_format() {
    let entries = [entry("Mail text of the writer", "com.apple.mail", None)];

    let examples = examples_in(&entries, &field_in("com.tinyspeck.slackmacgap", None, "Hi"));

    assert_eq!(examples, Vec::<&str>::new());
}

#[test]
fn web_page_without_texts_gets_no_text_of_another_web_page() {
    let entries = [entry(
        "Review from Safari",
        "com.apple.Safari",
        Some("github.com"),
    )];

    let examples = examples_in(
        &entries,
        &field_in("com.google.Chrome", Some("news.example.com"), "Hi"),
    );

    assert_eq!(examples, Vec::<&str>::new());
}

#[test]
fn text_that_the_field_holds_is_no_example() {
    let earlier = "Dear Ana,\n\nThe report is ready and the numbers look good.";
    let entries = [mail(earlier), mail("Other text.")];

    let examples = examples_in(
        &entries,
        &field_in("com.apple.mail", None, &format!("{earlier}\n\nBest,")),
    );

    assert_eq!(examples, ["Other text."]);
}

#[test]
fn text_that_holds_a_long_field_is_no_example() {
    let field = "Dear Ana,\n\nThe report is ready and the numbers look";
    let entries = [mail(&format!("{field} good. Best, Tom")), mail("Other text.")];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, field));

    assert_eq!(examples, ["Other text."]);
}

#[test]
fn two_examples_never_hold_the_same_text() {
    let entries = [
        mail("Dear Ana, the report is ready."),
        mail("Dear Ana, the report"),
    ];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, "Hi"));

    assert_eq!(examples, ["Dear Ana, the report"]);
}

#[test]
fn place_without_entries_has_no_examples() {
    let entries = [entry("Text of another app", "com.apple.Notes", None)];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, "Hi"));

    assert_eq!(examples, Vec::<&str>::new());
}

fn chat(text: &str) -> HistoryEntry {
    entry(text, "net.whatsapp.WhatsApp", None)
}

fn chat_field(before_caret: &str) -> Surroundings {
    field_in("net.whatsapp.WhatsApp", None, before_caret)
}

const DINNER: &str = "Dinner with Ana and Leo on Friday at eight.";
const PRINTER: &str = "The printer on the second floor works again.";

fn chat_line(text: &str) -> ScreenText {
    ScreenText {
        lines: vec![ScreenLine {
            text: text.to_owned(),
            confidence: Confidence::CERTAIN,
            frame: ScreenRect::default(),
        }],
        ..ScreenText::default()
    }
}

fn replying_to(message: &str, entry: HistoryEntry) -> HistoryEntry {
    HistoryEntry {
        reply_to: reply_words_of(message),
        ..entry
    }
}

fn large_chat_place() -> Vec<HistoryEntry> {
    vec![
        chat(DINNER),
        chat(PRINTER),
        replying_to("Standup in 5? Same room", chat("omw, two minutes")),
        replying_to(
            "Did you see the game last night?",
            chat("No, I fell asleep early"),
        ),
        chat("Happy birthday! Have a great day"),
    ]
}

#[test]
fn text_whose_answered_message_shares_words_with_the_screen_is_an_example() {
    let screen = chat_line("Standup moved to the small room today");

    let examples = examples_with(&large_chat_place(), &chat_field("o"), Some(&screen), 1);

    assert_eq!(examples, ["omw, two minutes"]);
}

#[test]
fn text_of_another_answered_message_is_no_example() {
    let screen = chat_line("Are you coming to the barbecue?");

    let examples = examples_with(&large_chat_place(), &chat_field("o"), Some(&screen), 1);

    assert_eq!(examples, Vec::<&str>::new());
}

#[test]
fn text_with_more_copies_is_the_first_example_among_texts_that_match_the_same() {
    let entries = [
        chat("Hola chiquillas, ¿cómo están?"),
        chat("Hola chiquillas, ¿cómo están?"),
        chat(DINNER),
        chat(PRINTER),
        chat("Hola chiquillas, nos vemos el jueves"),
    ];

    let examples = examples_with(&entries, &chat_field("Hola chiquillas, "), None, 1);

    assert_eq!(examples, ["Hola chiquillas, ¿cómo están?"]);
}

#[test]
fn near_copy_of_a_picked_example_is_no_example_and_the_next_match_takes_its_place() {
    let entries = [
        chat("Vale, nos vemos el lunes en la oficina"),
        chat(DINNER),
        chat(PRINTER),
        chat("Vale, perfecto, nos vemos mañana"),
        chat("Vale, perfeto, nos vemos mañana"),
    ];

    let examples = examples_in(&entries, &chat_field("Vale, "));

    assert_eq!(
        examples,
        [
            "Vale, nos vemos el lunes en la oficina",
            "Vale, perfeto, nos vemos mañana"
        ]
    );
}

#[test]
fn near_copy_with_more_copies_stays_also_when_the_other_text_is_newer() {
    let entries = [
        chat("Vale, perfecto, nos vemos mañana"),
        chat("Vale, perfecto, nos vemos mañana"),
        chat(DINNER),
        chat(PRINTER),
        chat("Vale, perfeto, nos vemos mañana"),
    ];

    let examples = examples_in(&entries, &chat_field("Vale, "));

    assert_eq!(examples, ["Vale, perfecto, nos vemos mañana"]);
}

#[test]
fn two_mails_with_the_same_long_closing_are_both_examples() {
    let closing = "\n\nQuedo atenta a cualquier duda o comentario. Un abrazo grande y que tengan muy buena semana,\nAna";
    let first = format!("Hola equipo, el taller del sábado cambia de sala y empieza a las diez.{closing}");
    let second = format!("Hola equipo, mañana llegan los esmaltes nuevos para la clase del jueves.{closing}");
    let entries = [mail(&first), mail(&second)];

    let examples = examples_in(&entries, &field_in("com.apple.mail", None, "Hi"));

    assert_eq!(examples, [first, second]);
}

#[test]
fn texts_that_differ_in_at_most_two_or_a_tenth_of_their_characters_are_near_copies() {
    let cases = [
        ("Hola chiquillas, ¿cómo están?", "Hola chiquillas, ¿cmo están?", 1),
        (
            "Vale, perfecto, nos vemos mañana",
            "Vale, perfeto, nos vemos mañana",
            1,
        ),
        (
            "thanks so much, see you tomorrow!",
            "thnaks so much, see you tomorow!",
            1,
        ),
        ("Call me at noon", "Call me at moon!", 1),
        ("Call me at noon", "Call me at nine", 2),
    ];

    let counts = cases.map(|(older, newer, _)| {
        examples_in(
            &[mail(older), mail(newer)],
            &field_in("com.apple.mail", None, "Hi"),
        )
        .len()
    });

    assert_eq!(counts, cases.map(|(_, _, count)| count));
}
