//! Tests of the screen text of the previous app in a session of another app.

use crate::app::{App, SettledWork};
use crate::desktop::{
    Confidence, CopiedText, Desktop, Field, FieldText, ScreenLine, ScreenRead, ScreenRect, ScreenText,
    Surroundings, Timestamp,
};
use crate::engine::Reaction;
use crate::history::HistoryEntry;
use crate::inference::{Backend, InferenceRequest, Prompt};
use crate::key::{Key, Press};
use crate::log_facts::{LogFact, NewPreface, NoScreenReason, PrefaceCause, PromptPart};
use crate::settings::{
    HistoryAccess, HistoryScope, PersonalizationSettings, PreviousAppText, PrivateWindowRule,
    PromptPreparation, RecentTerminalText, ScreenTextAccess, ScreenTextApp, ScreenTextSettings, Settings,
    SuggestionPlaces, SuggestionSite, WriterName,
};
use crate::suggestion_log::SuggestionLog;
use crate::test_support::{completion, history_app};

const DOCUMENT_APP: &str = "com.apple.iWork.Pages";
const CHAT_APP: &str = "com.tinyspeck.slackmacgap";
const PASSWORD_MANAGER: &str = "com.1password.1password";
const BROWSER: &str = "com.apple.Safari";
const START: Timestamp = Timestamp(1_793_890_800);
const MINUTE: u64 = 60;
const NORTH: &str = "North region total: 4,200 units";
const SOUTH: &str = "South region total: 3,150 units";
const BLOCK: &str = "The screen of the app that I used just before: Pages\n“North region total: 4,200 units\nSouth region total: 3,150 units\n”";

/// A focused field of a window of an app at a moment.
#[derive(Clone)]
struct Window {
    app_id: &'static str,
    app_name: &'static str,
    title: &'static str,
    domain: Option<&'static str>,
    field: Field,
    is_search_field: bool,
    is_terminal_panel: bool,
    typed: &'static str,
    now: Option<Timestamp>,
}

impl Window {
    fn of(app_id: &'static str, app_name: &'static str) -> Self {
        Self {
            app_id,
            app_name,
            title: "Q3 budget",
            domain: None,
            field: Field::Open,
            is_search_field: false,
            is_terminal_panel: false,
            typed: "",
            now: Some(START),
        }
    }

    fn after(mut self, seconds: u64) -> Self {
        self.now = Some(Timestamp(START.0 + seconds));
        self
    }
}

impl Desktop for Window {
    fn field(&self) -> Field {
        self.field
    }

    fn surroundings(&self) -> Surroundings {
        Surroundings {
            app_name: Some(self.app_name.to_owned()),
            app_id: Some(self.app_id.to_owned()),
            window_title: Some(self.title.to_owned()),
            domain: self.domain.map(str::to_owned),
            field_text: Some(FieldText {
                before_caret: self.typed.to_owned(),
                ..FieldText::default()
            }),
            is_search_field: self.is_search_field,
            is_caret_line_hidden: self.is_terminal_panel,
            ..Surroundings::default()
        }
    }

    fn copied_text(&self) -> Option<CopiedText> {
        None
    }

    fn now(&self) -> Option<Timestamp> {
        self.now
    }
}

fn document() -> Window {
    Window::of(DOCUMENT_APP, "Pages")
}

/// A chat in which the user already wrote about the units of [`document_screen`] and [`long_screen`].
fn chat() -> Window {
    Window {
        typed: "The units ",
        ..empty_chat()
    }
}

fn empty_chat() -> Window {
    Window::of(CHAT_APP, "Slack").after(MINUTE)
}

fn document_screen() -> ScreenText {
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
    ScreenText {
        lines: vec![line(NORTH, 100), line(SOUTH, 140)],
        caret: None,
        field: ScreenRect {
            left: 0,
            top: 200,
            right: 500,
            bottom: 240,
        },
    }
}

fn settings_with(screen_text: ScreenTextSettings) -> Settings {
    Settings {
        prompt_preparation: PromptPreparation::OnFirstKey,
        screen_text,
        ..Settings::default()
    }
}

fn app_with(screen_text: ScreenTextSettings) -> App {
    let mut app = App::new();
    app.use_settings(&settings_with(screen_text));
    app
}

fn app() -> App {
    app_with(ScreenTextSettings::default())
}

/// A screen of `line_count` lines of about 10 tokens, each with `word`, above the field.
fn long_screen(word: &str, line_count: usize) -> ScreenText {
    let text = format!("{word} total of the week: 4,200 units");
    let line = document_screen().lines[0].clone();
    ScreenText {
        lines: (0..line_count)
            .map(|index| ScreenLine {
                text: format!("{text} {index}"),
                frame: ScreenRect {
                    top: 20 * i32::try_from(index).unwrap(),
                    bottom: 20 * i32::try_from(index).unwrap() + 18,
                    ..line.frame
                },
                ..line.clone()
            })
            .collect(),
        field: ScreenRect {
            left: 0,
            top: 2000,
            right: 500,
            bottom: 2040,
        },
        ..document_screen()
    }
}

/// Reads the screen of the settled field of `window`, gives the answer `text`, then moves the
/// focus away.
fn read_and_leave(app: &mut App, window: &Window, text: ScreenText) {
    read_and_stay(app, window, text);
    app.on_context_lost();
}

/// Reads the screen of the settled field of `window`, and gives the answer `text`.
fn read_and_stay(app: &mut App, window: &Window, text: ScreenText) {
    let work = app.on_input_settled(window);
    let Some(SettledWork::ReadScreen { read, .. }) = work else {
        panic!("a settled text field reads the screen: {work:?}");
    };

    app.on_screen_read(
        ScreenRead {
            id: read,
            text: Some(text),
            cursor: None,
        },
        window,
    );
}

/// Returns the prompt of the request of the first key in `window`.
fn prompt_after_key(app: &mut App, window: &Window) -> String {
    prompt_of(&app.on_key(Key::Char('S'), Press::First, window))
}

fn prompt_of(reaction: &Reaction) -> String {
    let Reaction::Request(InferenceRequest::Complete { prompt, .. }) = reaction else {
        panic!("the key asks for a suggestion: {reaction:?}");
    };
    prompt.0.clone()
}

/// The prompt of the first key in the chat after a read of the document with `screen_text`, then the
/// settings `later`.
fn chat_prompt_after_document(screen_text: ScreenTextSettings, later: Option<ScreenTextSettings>) -> String {
    let mut app = app_with(screen_text);
    read_and_leave(&mut app, &document(), document_screen());
    if let Some(later) = later {
        app.use_settings(&settings_with(later));
    }
    prompt_after_key(&mut app, &chat())
}

#[test]
fn session_in_another_app_shows_the_screen_of_the_previous_app_after_the_place() {
    let mut app = app();
    read_and_leave(&mut app, &document(), document_screen());

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(prompt.contains(&format!("Title: Q3 budget\n{BLOCK}")), "{prompt}");
}

#[test]
fn click_in_the_new_app_keeps_the_screen_of_the_previous_app() {
    let mut app = app();
    read_and_leave(&mut app, &document(), document_screen());
    app.on_context_lost();

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(prompt.contains(BLOCK), "{prompt}");
}

#[test]
fn previous_app_screen_stays_out_while_its_switch_is_off() {
    let off = ScreenTextSettings {
        previous_app: PreviousAppText::Off,
        ..ScreenTextSettings::default()
    };

    let prompt = chat_prompt_after_document(off, None);

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn previous_app_screen_stays_out_after_its_switch_turns_off() {
    let off = ScreenTextSettings {
        previous_app: PreviousAppText::Off,
        ..ScreenTextSettings::default()
    };

    let prompt = chat_prompt_after_document(ScreenTextSettings::default(), Some(off));

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn previous_app_screen_stays_out_after_the_screen_text_turns_off() {
    let off = ScreenTextSettings {
        access: ScreenTextAccess::Denied,
        ..ScreenTextSettings::default()
    };

    let prompt = chat_prompt_after_document(ScreenTextSettings::default(), Some(off));

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn previous_app_screen_stays_out_after_its_app_turns_off_for_the_screen_text() {
    let document_off = ScreenTextSettings {
        apps: vec![ScreenTextApp {
            app_id: DOCUMENT_APP.to_owned(),
            app_name: "Pages".to_owned(),
            app_path: None,
            is_on: false,
        }],
        ..ScreenTextSettings::default()
    };

    let prompt = chat_prompt_after_document(ScreenTextSettings::default(), Some(document_off));

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn previous_app_screen_stays_out_after_its_website_turns_off() {
    let page = Window {
        domain: Some("bank.example"),
        ..Window::of(BROWSER, "Safari")
    };
    let mut app = app();
    read_and_leave(&mut app, &page, document_screen());
    app.use_settings(&Settings {
        suggestion_places: SuggestionPlaces {
            sites: vec![SuggestionSite {
                host: "bank.example".to_owned(),
                is_on: false,
            }],
            ..SuggestionPlaces::default()
        },
        ..settings_with(ScreenTextSettings::default())
    });

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn password_manager_screen_never_shows_in_another_app() {
    let mut app = app_with(ScreenTextSettings {
        apps: vec![ScreenTextApp {
            app_id: PASSWORD_MANAGER.to_owned(),
            app_name: "1Password".to_owned(),
            app_path: None,
            is_on: true,
        }],
        ..ScreenTextSettings::default()
    });
    read_and_leave(
        &mut app,
        &Window::of(PASSWORD_MANAGER, "1Password"),
        document_screen(),
    );

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn private_window_screen_never_shows_in_another_app() {
    let private_window = Window {
        title: "Trip notes, Private Browsing",
        ..Window::of(BROWSER, "Safari")
    };
    let mut app = app();
    app.use_settings(&Settings {
        suggestion_places: SuggestionPlaces {
            private_windows: PrivateWindowRule::KeepSuggestions,
            ..SuggestionPlaces::default()
        },
        ..settings_with(ScreenTextSettings::default())
    });
    read_and_leave(&mut app, &private_window, document_screen());

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn screen_read_that_answers_in_a_field_without_suggestions_never_shows_in_another_app() {
    let fields = [
        Window {
            field: Field::Excluded,
            ..document()
        },
        Window {
            is_search_field: true,
            ..document()
        },
    ];

    let prompts = fields.map(|field| {
        let mut app = app();
        let Some(SettledWork::ReadScreen { read, .. }) = app.on_input_settled(&document()) else {
            panic!("a settled text field reads the screen");
        };
        app.on_screen_read(
            ScreenRead {
                id: read,
                text: Some(document_screen()),
                cursor: None,
            },
            &field,
        );
        app.on_context_lost();
        prompt_after_key(&mut app, &chat())
    });

    assert_eq!(prompts.map(|prompt| prompt.contains(NORTH)), [false; 2]);
}

#[test]
fn screen_of_an_app_where_the_user_typed_a_secret_never_shows_in_another_app() {
    let password_field = Window {
        field: Field::Excluded,
        ..document()
    };
    let mut app = app();
    read_and_leave(&mut app, &document(), document_screen());
    app.on_key(Key::Char('k'), Press::First, &password_field);
    app.on_context_lost();

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn space_in_a_field_without_suggestions_keeps_the_screen_of_the_app() {
    let excluded = Window {
        field: Field::Excluded,
        ..document()
    };
    let mut app = app();
    read_and_leave(&mut app, &document(), document_screen());
    app.on_key(Key::Char(' '), Press::First, &excluded);
    app.on_context_lost();

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(prompt.contains(BLOCK), "{prompt}");
}

#[test]
fn navigation_key_or_shortcut_in_a_field_without_suggestions_keeps_the_screen_of_the_app() {
    let excluded = Window {
        field: Field::Excluded,
        ..document()
    };
    let keys = [
        ("arrow down", Key::Char('\u{1f}')),
        ("Home", Key::Char('\u{1}')),
        ("End", Key::Char('\u{4}')),
        ("Page Down", Key::Char('\u{c}')),
        ("delete forward", Key::Char('\u{7f}')),
        ("function key", Key::Char('\u{10}')),
        ("Control and C", Key::Char('\u{3}')),
        ("Escape", Key::Escape),
        ("Command and C", Key::Other),
    ];

    let prompts = keys.map(|(name, key)| {
        let mut app = app();
        read_and_leave(&mut app, &document(), document_screen());
        app.on_key(key, Press::First, &excluded);
        app.on_context_lost();
        (name, prompt_after_key(&mut app, &chat()).contains(BLOCK))
    });

    assert_eq!(prompts, keys.map(|(name, _)| (name, true)));
}

#[test]
fn session_in_the_same_app_shows_no_screen_of_a_previous_app() {
    let mut app = app();
    read_and_leave(&mut app, &document(), document_screen());

    let prompt = prompt_after_key(&mut app, &document().after(MINUTE));

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn previous_app_screen_shows_until_its_max_age() {
    let ages = [10 * MINUTE, 10 * MINUTE + 1];

    let shown = ages.map(|age| {
        let mut app = app();
        read_and_leave(&mut app, &document(), document_screen());
        prompt_after_key(&mut app, &chat().after(age)).contains(NORTH)
    });

    assert_eq!(shown, [true, false]);
}

#[test]
fn previous_app_screen_needs_a_clock() {
    let mut app = app();
    read_and_leave(
        &mut app,
        &Window {
            now: None,
            ..document()
        },
        document_screen(),
    );

    let prompt = prompt_after_key(&mut app, &chat());

    assert!(!prompt.contains(NORTH), "{prompt}");
}

#[test]
fn return_to_the_same_app_keeps_the_screen_of_the_previous_app() {
    let mut app = app();
    read_and_leave(&mut app, &document(), document_screen());
    read_and_leave(&mut app, &chat(), ScreenText::default());

    let prompt = prompt_after_key(&mut app, &chat().after(2 * MINUTE));

    assert!(prompt.contains(BLOCK), "{prompt}");
}

/// The earlier writing of the chat, with words of the screen of the document.
fn chat_history() -> Vec<HistoryEntry> {
    [
        "The North region total looks right to me.",
        "See you at the review.",
    ]
    .map(|text| HistoryEntry {
        text: text.to_owned(),
        app_id: CHAT_APP.to_owned(),
        domain: None,
        written_at: Some(START),
        reply_to: Vec::new(),
        typing_context: None,
    })
    .to_vec()
}

/// The reaction to the first key in the chat, and the earlier writing that the typing there
/// keeps, with or without a read of the document before.
fn chat_typing(reads_document: bool) -> (Reaction, Vec<HistoryEntry>) {
    let mut app = app();
    app.use_history(chat_history());
    if reads_document {
        read_and_leave(&mut app, &document(), document_screen());
    }
    let reaction = app.on_key(Key::Char('S'), Press::First, &chat());
    app.on_key(Key::Char('o'), Press::First, &chat());
    app.on_context_lost();
    let history = app
        .history_to_save()
        .map(<[HistoryEntry]>::to_vec)
        .unwrap_or_default();
    (reaction, history)
}

#[test]
fn previous_app_screen_changes_no_other_part_of_the_request() {
    let (with_document, _) = chat_typing(true);
    let (without_document, _) = chat_typing(false);

    let Reaction::Request(InferenceRequest::Complete { prompt, .. }) = &with_document else {
        panic!("the key asks for a suggestion: {with_document:?}");
    };
    let mut expected = with_document.clone();
    if let Reaction::Request(InferenceRequest::Complete {
        prompt: expected_prompt,
        ..
    }) = &mut expected
    {
        *expected_prompt = Prompt(prompt.0.replace(&format!("{BLOCK}\n"), ""));
    }
    assert_eq!(expected, without_document);
}

#[test]
fn earlier_writing_keeps_none_of_the_previous_app_screen() {
    let (_, with_document) = chat_typing(true);
    let (_, without_document) = chat_typing(false);

    assert_eq!(with_document, without_document);
}

#[test]
fn session_keeps_the_screen_of_the_previous_app_when_its_own_screen_read_answers() {
    let mut app = app();
    read_and_leave(&mut app, &document(), document_screen());
    let first = prompt_after_key(&mut app, &chat());
    let Some(SettledWork::ReadScreen { read, .. }) = app.start_session_screen_read(&chat()) else {
        panic!("the first key reads the screen");
    };
    app.on_screen_read(
        ScreenRead {
            id: read,
            text: Some(ScreenText::default()),
            cursor: None,
        },
        &chat(),
    );

    let second = prompt_after_key(&mut app, &chat());

    let start = |prompt: &str| prompt.split_once(BLOCK).map(|(start, _)| start.to_owned());
    assert_eq!((start(&second), second.contains(BLOCK)), (start(&first), true));
}

/// The prompt of the first key in the chat after a read of the document, with `personalization`.
fn chat_prompt_with(personalization: PersonalizationSettings) -> String {
    let mut app = App::new();
    app.use_settings(&Settings {
        personalization,
        ..settings_with(ScreenTextSettings::default())
    });
    read_and_leave(&mut app, &document(), document_screen());
    prompt_after_key(&mut app, &chat())
}

/// The personalization where the earlier writing of the app with `app_id` has `scope`.
fn with_scope(app_id: &str, app_name: &str, scope: HistoryScope) -> PersonalizationSettings {
    PersonalizationSettings {
        apps: vec![history_app(app_id, app_name, scope)],
        ..PersonalizationSettings::default()
    }
}

#[test]
fn screen_of_an_app_that_shares_no_earlier_writing_with_all_apps_never_shows_in_another_app() {
    let scopes = [HistoryScope::Off, HistoryScope::ThisApp];

    let prompts = scopes.map(|scope| chat_prompt_with(with_scope(DOCUMENT_APP, "Pages", scope)));

    assert_eq!(prompts.map(|prompt| prompt.contains(NORTH)), [false, false]);
}

#[test]
fn app_that_shares_no_earlier_writing_with_all_apps_shows_no_screen_of_the_previous_app() {
    let scopes = [HistoryScope::Off, HistoryScope::ThisApp];

    let prompts = scopes.map(|scope| chat_prompt_with(with_scope(CHAT_APP, "Slack", scope)));

    assert_eq!(prompts.map(|prompt| prompt.contains(NORTH)), [false, false]);
}

#[test]
fn previous_app_screen_stays_out_while_earlier_writing_is_off() {
    let off = PersonalizationSettings {
        history: HistoryAccess::Off,
        ..PersonalizationSettings::default()
    };

    let prompt = chat_prompt_with(off);

    assert!(!prompt.contains(NORTH), "{prompt}");
}

const OTHER_APPS: [(&str, &str); 4] = [
    ("com.example.first", "First"),
    ("com.example.second", "Second"),
    ("com.example.third", "Third"),
    ("com.example.fourth", "Fourth"),
];

/// The prompt of the first key in the chat after the reads of the `screens` of the apps of
/// [`OTHER_APPS`], in their order, in an app with `settings`.
fn prompt_after_reads(settings: &Settings, screens: &[ScreenText]) -> String {
    let mut app = App::new();
    app.use_settings(settings);
    for (&(app_id, app_name), screen) in OTHER_APPS.iter().zip(screens) {
        read_and_leave(&mut app, &Window::of(app_id, app_name), screen.clone());
    }
    prompt_after_key(&mut app, &chat())
}

/// Returns the count of the lines of `prompt` that hold `word`.
fn count_of_lines_with(prompt: &str, word: &str) -> usize {
    prompt.lines().filter(|line| line.contains(word)).count()
}

fn settings_on(backend: Backend) -> Settings {
    Settings {
        backend,
        ..settings_with(ScreenTextSettings::default())
    }
}

#[test]
fn session_shows_the_screens_of_the_last_three_apps_from_the_newest() {
    let screens = ["alpha", "beta", "gamma", "delta"].map(|word| long_screen(word, 1));

    let prompt = prompt_after_reads(&settings_on(Backend::Metal), &screens);

    let blocks = "The screen of the app that I used just before: Fourth\n\
        “delta total of the week: 4,200 units 0\n”\n\
        The screen of the app that I used before that: Third\n\
        “gamma total of the week: 4,200 units 0\n”\n\
        The screen of the app that I used before that: Second\n\
        “beta total of the week: 4,200 units 0\n”\n";
    assert!(prompt.contains(blocks) && !prompt.contains("alpha"), "{prompt}");
}

#[test]
fn session_on_the_processor_shows_only_the_screen_of_the_newest_app() {
    let screens = ["alpha", "beta"].map(|word| long_screen(word, 1));

    let prompt = prompt_after_reads(&settings_on(Backend::Cpu), &screens);

    assert!(prompt.contains("beta") && !prompt.contains("alpha"), "{prompt}");
}

#[test]
fn return_to_an_app_makes_its_screen_the_newest() {
    let mut app = App::new();
    app.use_settings(&settings_on(Backend::Metal));
    let [first, second] = [OTHER_APPS[0], OTHER_APPS[1]].map(|(id, name)| Window::of(id, name));
    read_and_leave(&mut app, &first, long_screen("alpha", 1));
    read_and_leave(&mut app, &second, long_screen("beta", 1));
    read_and_leave(&mut app, &first, long_screen("gamma", 1));

    let prompt = prompt_after_key(&mut app, &chat());

    let positions = ["gamma", "beta", "alpha"].map(|word| prompt.find(word));
    assert!(positions[0] < positions[1] && positions[2].is_none(), "{prompt}");
}

#[test]
fn app_without_lines_takes_no_place_of_another_app() {
    let screens = [
        long_screen("alpha", 1),
        ScreenText::default(),
        long_screen("beta", 1),
        long_screen("gamma", 1),
    ];

    let prompt = prompt_after_reads(&settings_on(Backend::Metal), &screens);

    assert!(prompt.contains("alpha"), "{prompt}");
}

#[test]
fn older_apps_share_the_rest_of_the_lines_on_a_graphics_card_and_get_none_on_the_processor() {
    let screens = ["alpha", "beta", "gamma"].map(|word| long_screen(word, 40));

    let line_counts = [Backend::Metal, Backend::Cpu].map(|backend| {
        let prompt = prompt_after_reads(&settings_on(backend), &screens);
        ["gamma", "beta", "alpha"].map(|word| count_of_lines_with(&prompt, word))
    });

    assert_eq!(line_counts, [[23, 11, 11], [23, 0, 0]]);
}

/// An app on a graphics card, after a screen about a garden, one about a harbor and one about a
/// watermill,
/// each in another app. The user is Sara Novak.
fn app_after_three_topics() -> App {
    let mut app = App::new();
    app.use_suggestion_log(SuggestionLog::On);
    app.use_settings(&Settings {
        writer_name: WriterName("Sara Novak".to_owned()),
        ..settings_on(Backend::Metal)
    });
    let screens = ["garden plan of Sara Novak", "harbor", "watermill"].map(|topic| ScreenText {
        lines: vec![ScreenLine {
            text: format!("The {topic} has 42 visitors"),
            ..document_screen().lines[0].clone()
        }],
        ..document_screen()
    });
    for (&(app_id, app_name), screen) in OTHER_APPS.iter().zip(screens) {
        read_and_leave(&mut app, &Window::of(app_id, app_name), screen);
    }
    app
}

/// Whether `prompt` has the screens about the garden, the harbor and the watermill.
fn topics_in(prompt: &str) -> [bool; 3] {
    ["The garden", "The harbor", "The watermill has"].map(|start| prompt.contains(start))
}

#[test]
fn recent_app_shows_only_when_the_text_of_the_user_shares_a_long_word_with_it() {
    let cases = [
        ("", [false, false, false]),
        ("I have the plan of my mum ", [false, false, false]),
        ("Our garden is ", [true, false, false]),
        ("OUR HARBOR, ", [false, true, false]),
        ("Garden or harbor? ", [true, true, false]),
        ("The watermill ", [false, false, true]),
        ("Our harbor\nis\nfar\naway ", [false, false, false]),
        ("I am Sara Novak ", [false, false, false]),
    ];
    for (typed, expected) in cases {
        let window = Window {
            typed,
            ..empty_chat()
        };

        let prompt = prompt_after_key(&mut app_after_three_topics(), &window);

        assert_eq!(topics_in(&prompt), expected, "{typed}");
    }
}

#[test]
fn recent_app_shows_when_a_new_message_above_the_field_names_its_topic() {
    let mut app = app_after_three_topics();
    let message = ScreenText {
        lines: vec![ScreenLine {
            text: "How many people came to the garden?".to_owned(),
            ..document_screen().lines[0].clone()
        }],
        ..document_screen()
    };
    read_and_stay(&mut app, &empty_chat(), message);

    let prompt = prompt_after_key(&mut app, &empty_chat());

    assert_eq!(topics_in(&prompt), [true, false, false], "{prompt}");
}

#[test]
fn recent_app_shows_after_a_pause_when_the_user_typed_its_topic_and_then_stays() {
    let mut app = app_after_three_topics();
    app.use_settings(&Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        ..settings_on(Backend::Metal)
    });
    let before = prompt_after_key(&mut app, &empty_chat());
    for character in "o the harbor ".chars() {
        app.on_key(Key::Char(character), Press::First, &empty_chat());
    }
    app.take_log_facts();

    app.on_input_settled(&Window {
        typed: "So the harbor ",
        ..empty_chat()
    });

    let causes = take_prefaces(&mut app)
        .iter()
        .map(|preface| preface.cause)
        .collect::<Vec<_>>();
    let after = prompt_of(&app.on_key(Key::Char('h'), Press::First, &empty_chat()));
    assert_eq!(
        (topics_in(&before), causes, topics_in(&after)),
        ([false; 3], vec![PrefaceCause::RelatedApp], [false, true, false])
    );
}

/// The prompt of the suggestion that comes again when the input settles in a field with `text`,
/// after the user typed `typed`, saw the suggestion "harbor opens", and pressed `keys`. `None` when
/// the shown suggestion stays.
fn suggestion_prompt_after_pause(typed: &str, keys: &[Key], text: &'static str) -> Option<String> {
    let mut app = app_after_three_topics();
    app.use_settings(&Settings {
        prompt_preparation: PromptPreparation::OnFocus,
        ..settings_on(Backend::Metal)
    });
    for character in typed.chars() {
        app.on_completion(completion(""));
        app.on_key(Key::Char(character), Press::First, &empty_chat());
    }
    let shown = app.on_completion(completion("harbor opens"));
    assert!(matches!(shown, Reaction::Show(_)), "{shown:?}");
    for &key in keys {
        app.on_key(key, Press::First, &empty_chat());
    }
    let settled = Window {
        typed: text,
        ..empty_chat()
    };
    match app.on_input_settled(&settled) {
        Some(SettledWork::Suggest(reaction)) => Some(prompt_of(&reaction)),
        _ => None,
    }
}

#[test]
fn shown_suggestion_comes_again_when_the_user_named_an_app_and_did_not_accept_it() {
    let along = "harbor".chars().map(Key::Char).collect::<Vec<_>>();
    let cases: [(&str, &[Key], &'static str); 4] = [
        ("Our harbor ", &[], "Our harbor "),
        ("So the ", &along, "So the harbor"),
        ("So the ", &[Key::Tab], "So the harbor "),
        ("The bakery ", &[], "The bakery "),
    ];

    let topics = cases.map(|(typed, keys, text)| {
        suggestion_prompt_after_pause(typed, keys, text).map(|prompt| topics_in(&prompt))
    });

    let harbor = Some([false, true, false]);
    assert_eq!(topics, [harbor, harbor, None, None]);
}

#[test]
fn suggestion_log_tells_that_a_recent_app_has_another_topic() {
    let left_out = left_out_after_key(&mut app_after_three_topics(), &empty_chat());

    assert_eq!(left_out, [1, 2, 3].map(|rank| (rank, NoScreenReason::Unrelated)));
}

/// The facts of the prefaces that `app` built since the last call.
fn take_prefaces(app: &mut App) -> Vec<NewPreface> {
    app.take_log_facts()
        .into_iter()
        .filter_map(|fact| match fact {
            LogFact::NewPreface(preface) => Some(preface),
            _ => None,
        })
        .collect()
}

/// An app on a graphics card with a suggestion log that is on.
fn logging_app() -> App {
    let mut app = App::new();
    app.use_suggestion_log(SuggestionLog::On);
    app.use_settings(&settings_on(Backend::Metal));
    app
}

/// Reads a screen of each app of [`OTHER_APPS`], with a line count of `line_counts` and 10 seconds
/// between the reads.
fn read_other_apps(app: &mut App, line_counts: [usize; 4]) {
    for ((&(app_id, app_name), line_count), seconds) in
        OTHER_APPS.iter().zip(line_counts).zip([0, 10, 20, 30])
    {
        let window = Window::of(app_id, app_name).after(seconds);
        read_and_leave(app, &window, long_screen("alpha", line_count));
    }
}

#[test]
fn suggestion_log_gives_the_rank_the_size_and_the_age_of_each_other_app_in_the_prompt() {
    let mut app = logging_app();
    read_other_apps(&mut app, [40, 40, 0, 40]);
    app.take_log_facts();

    prompt_after_key(&mut app, &chat());

    let other_apps = take_prefaces(&mut app)
        .into_iter()
        .flat_map(|preface| preface.other_apps.in_prompt)
        .map(|other| (other.rank, other.tokens.0, other.read_age.as_secs(), other.is_cut))
        .collect::<Vec<_>>();
    assert_eq!(
        other_apps,
        [(1, 307, 30, false), (3, 149, 50, true), (4, 149, 60, true)]
    );
}

#[test]
fn suggestion_log_gives_the_other_apps_again_when_the_screen_changes_the_prompt() {
    let mut app = logging_app();
    read_and_leave(&mut app, &document(), document_screen());
    prompt_after_key(&mut app, &chat());
    let at_start = take_prefaces(&mut app);

    read_and_leave(&mut app, &chat(), long_screen("alpha", 3));

    let after_read = take_prefaces(&mut app);
    let other_apps = |prefaces: &[NewPreface]| {
        prefaces
            .iter()
            .map(|preface| {
                (
                    preface.other_apps.clone(),
                    preface.tokens_of(PromptPart::OtherApp(1)) > 0,
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(at_start[0].other_apps.in_prompt.len(), 1);
    assert_eq!(other_apps(&after_read), other_apps(&at_start));
}

/// The rank and the reason of each app whose screen the session of `window` does not get, after a
/// key there.
fn left_out_after_key(app: &mut App, window: &Window) -> Vec<(usize, NoScreenReason)> {
    prompt_after_key(app, window);
    take_prefaces(app)
        .into_iter()
        .flat_map(|preface| preface.other_apps.left_out)
        .map(|left_out| (left_out.rank, left_out.reason))
        .collect()
}

/// Why the chat does not get the screen of `window` after a read there, with the settings `later`
/// after that read.
fn left_out_with(window: &Window, later: Settings) -> Vec<(usize, NoScreenReason)> {
    let mut app = logging_app();
    read_and_leave(&mut app, window, document_screen());
    app.use_settings(&Settings {
        backend: Backend::Metal,
        ..later
    });
    left_out_after_key(&mut app, &chat())
}

#[test]
fn suggestion_log_names_the_setting_that_keeps_the_screen_of_an_app_out() {
    let default_settings = || settings_with(ScreenTextSettings::default());
    let document_off = settings_with(ScreenTextSettings {
        apps: vec![ScreenTextApp {
            app_id: DOCUMENT_APP.to_owned(),
            app_name: "Pages".to_owned(),
            app_path: None,
            is_on: false,
        }],
        ..ScreenTextSettings::default()
    });
    let website_off = Settings {
        suggestion_places: SuggestionPlaces {
            sites: vec![SuggestionSite {
                host: "bank.example".to_owned(),
                is_on: false,
            }],
            ..SuggestionPlaces::default()
        },
        ..default_settings()
    };
    let page = Window {
        domain: Some("bank.example"),
        ..Window::of(BROWSER, "Safari")
    };
    let scope_of = |app_id, app_name| Settings {
        personalization: with_scope(app_id, app_name, HistoryScope::ThisApp),
        ..default_settings()
    };

    let reasons = [
        left_out_with(&document(), document_off),
        left_out_with(&page, website_off),
        left_out_with(&document(), scope_of(DOCUMENT_APP, "Pages")),
        left_out_with(&document(), scope_of(CHAT_APP, "Slack")),
        left_out_with(&Window::of("com.apple.Terminal", "Terminal"), default_settings()),
    ];

    assert_eq!(
        reasons,
        [
            NoScreenReason::ScreenTextOff,
            NoScreenReason::WebsiteOff,
            NoScreenReason::HistoryScope,
            NoScreenReason::SessionScope,
            NoScreenReason::TerminalTextOff,
        ]
        .map(|reason| [(1, reason)])
    );
}

#[test]
fn suggestion_log_tells_that_an_app_without_a_read_was_left_too_soon_was_private_or_had_a_secret() {
    let password_field = Window {
        field: Field::Excluded,
        ..document()
    };
    let private_window = Window {
        title: "Trip notes, Private Browsing",
        ..Window::of(BROWSER, "Safari")
    };
    let [mut left_too_soon, mut private, mut with_secret] = [(); 3].map(|()| logging_app());
    left_too_soon.on_input_settled(&document());
    private.on_input_settled(&private_window);
    read_and_leave(&mut with_secret, &document(), document_screen());
    with_secret.on_key(Key::Char('k'), Press::First, &password_field);

    let reasons = [left_too_soon, private, with_secret].map(|mut app| {
        app.on_context_lost();
        left_out_after_key(&mut app, &chat())
    });

    assert_eq!(
        reasons,
        [
            NoScreenReason::NoRead,
            NoScreenReason::HiddenWindow,
            NoScreenReason::TypedSecret,
        ]
        .map(|reason| [(1, reason)])
    );
}

#[test]
fn suggestion_log_tells_that_the_read_of_an_app_has_no_lines() {
    let mut app = logging_app();
    read_and_leave(&mut app, &document(), ScreenText::default());

    let left_out = left_out_after_key(&mut app, &chat());

    assert_eq!(left_out, [(1, NoScreenReason::NoLines)]);
}

#[test]
fn suggestion_log_tells_that_the_read_of_an_app_is_too_old() {
    let mut app = logging_app();
    read_and_leave(&mut app, &document(), document_screen());

    let left_out = left_out_after_key(&mut app, &chat().after(11 * MINUTE));

    assert_eq!(left_out, [(1, NoScreenReason::TooOld)]);
}

#[test]
fn suggestion_log_tells_whether_the_read_of_the_window_of_an_app_answered() {
    let answers = [false, true];

    let reasons = answers.map(|is_answered| {
        let mut app = logging_app();
        app.use_settings(&Settings {
            prompt_preparation: PromptPreparation::OnFocus,
            ..settings_on(Backend::Metal)
        });
        app.on_input_settled(&Window {
            field: Field::Excluded,
            ..document()
        });
        app.on_context_lost();
        let Some(SettledWork::ReadAppWindow { read, .. }) = app.on_input_settled(&Window {
            field: Field::Excluded,
            ..chat()
        }) else {
            panic!("the next app reads the window of the document");
        };
        if is_answered {
            let without_text = ScreenRead {
                id: read,
                text: None,
                cursor: None,
            };
            app.on_app_window_read(without_text, &chat());
        }
        left_out_after_key(&mut app, &chat())
    });

    assert_eq!(
        reasons,
        [
            [(1, NoScreenReason::ReadNotAnswered)],
            [(1, NoScreenReason::ReadWithoutText)]
        ]
    );
}

#[test]
fn suggestion_log_names_the_apps_that_the_processor_has_no_place_for() {
    let mut app = logging_app();
    app.use_settings(&settings_on(Backend::Cpu));
    read_other_apps(&mut app, [1, 1, 0, 1]);

    let left_out = left_out_after_key(&mut app, &chat());

    assert_eq!(
        left_out,
        [2, 3, 4].map(|rank| (rank, NoScreenReason::MoreAppsThanLimit))
    );
}

#[test]
fn terminal_shows_in_the_next_app_only_while_the_user_allows_it() {
    let terminal_app = Window::of("com.apple.Terminal", "Terminal");
    let panel_of_an_editor = Window {
        is_terminal_panel: true,
        ..document()
    };
    let cases = [
        (&terminal_app, RecentTerminalText::Off, HistoryAccess::On, false),
        (&terminal_app, RecentTerminalText::On, HistoryAccess::On, true),
        (&terminal_app, RecentTerminalText::On, HistoryAccess::Off, false),
        (
            &panel_of_an_editor,
            RecentTerminalText::Off,
            HistoryAccess::On,
            false,
        ),
        (
            &panel_of_an_editor,
            RecentTerminalText::On,
            HistoryAccess::On,
            true,
        ),
    ];

    let shown = cases.map(|(terminal, recent_terminals, history, _)| {
        let mut app = App::new();
        app.use_settings(&Settings {
            personalization: PersonalizationSettings {
                history,
                ..PersonalizationSettings::default()
            },
            ..settings_with(ScreenTextSettings {
                recent_terminals,
                ..ScreenTextSettings::default()
            })
        });
        read_and_leave(&mut app, terminal, long_screen("alpha", 1));
        prompt_after_key(&mut app, &chat()).contains("alpha")
    });

    assert_eq!(shown, cases.map(|(.., is_shown)| is_shown));
}

#[test]
fn terminal_text_stays_out_after_the_user_turns_its_switch_off() {
    let settings_of = |recent_terminals| {
        settings_with(ScreenTextSettings {
            recent_terminals,
            ..ScreenTextSettings::default()
        })
    };
    let panel_of_an_editor = Window {
        is_terminal_panel: true,
        ..document()
    };
    let mut app = App::new();
    app.use_settings(&settings_of(RecentTerminalText::On));
    read_and_leave(&mut app, &panel_of_an_editor, long_screen("alpha", 1));

    app.use_settings(&settings_of(RecentTerminalText::Off));

    let prompt = prompt_after_key(&mut app, &chat());
    assert!(!prompt.contains("alpha"), "{prompt}");
}

#[test]
fn terminal_without_a_caret_shows_its_newest_output_in_the_next_app() {
    let terminal = Window::of("com.apple.Terminal", "Terminal");
    let output = long_screen("alpha", 40);
    let window_frame = ScreenRect {
        left: 0,
        top: 0,
        right: 500,
        bottom: 820,
    };
    let screen = ScreenText {
        field: window_frame,
        ..output
    };
    let mut app = App::new();
    app.use_settings(&Settings {
        personalization: with_scope(terminal.app_id, terminal.app_name, HistoryScope::AllApps),
        ..settings_with(ScreenTextSettings::default())
    });
    read_and_leave(&mut app, &terminal, screen);

    let prompt = prompt_after_key(&mut app, &chat());

    let has_line = |index: usize| prompt.contains(&format!("4,200 units {index}\n"));
    assert_eq!([0, 39].map(has_line), [false, true], "{prompt}");
}
