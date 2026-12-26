//! Tests the facts of what each new preface of a session is made of, for the suggestion log.

use std::time::Duration;

use crate::desktop::{
    Confidence, OcrRead, ReadArea, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenText, Timestamp,
};
use crate::engine::Engine;
use crate::history::HistoryEntry;
use crate::key::{Key, Press};
use crate::log_facts::{
    ExampleFact, ExampleRule, LogFact, NewPreface, PrefaceCause, PrefaceNumber, PrefaceState, PromptPart,
};
use crate::settings::{HistoryAccess, HistoryScope, Settings, WriterName, WriterNotes};
use crate::suggestion_log::SuggestionLog;
use crate::test_support::{WINDOW_TREE_READ, completion, mail_entry, mail_history_app, on_day};

use super::support::{
    FakeDesktop, engine_with, engine_with_history, history_settings, mail_field, type_text_in,
};

const SECONDS_PER_DAY: u64 = 86_400;
const TODAY: u64 = 20_000;
const NOW: Timestamp = Timestamp(TODAY * SECONDS_PER_DAY + 3600);

fn logging(mut engine: Engine) -> Engine {
    engine.use_suggestion_log(SuggestionLog::On);
    engine
}

/// The facts of the prefaces that the engine built since the last call.
fn take_prefaces(engine: &mut Engine) -> Vec<NewPreface> {
    engine
        .take_log_facts()
        .into_iter()
        .filter_map(|fact| match fact {
            LogFact::NewPreface(preface) => Some(preface),
            LogFact::SuggestionOutcome(_) => None,
        })
        .collect()
}

/// The number, the cause and the state of each preface that the engine built since the last call.
fn take_causes(engine: &mut Engine) -> Vec<(u64, PrefaceCause, PrefaceState)> {
    take_prefaces(engine)
        .into_iter()
        .map(|preface| (preface.number.0, preface.cause, preface.state))
        .collect()
}

fn press_in(engine: &mut Engine, desktop: &FakeDesktop, key: Key) {
    engine.on_key(key, Press::First, desktop);
}

/// A screen with `line` just above the field.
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

fn answer(engine: &mut Engine, desktop: &FakeDesktop, id: ScreenReadId, text: Option<ScreenText>) {
    engine.on_screen_read(
        ScreenRead {
            id,
            text,
            cursor: None,
        },
        desktop,
    );
}

fn read_screen(engine: &mut Engine, desktop: &FakeDesktop, line: &str) -> ScreenReadId {
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("the engine can read the screen");
    answer(engine, desktop, id, Some(screen_with(line)));
    id
}

#[test]
fn first_key_of_a_session_gives_the_size_of_each_part_without_its_label() {
    let settings = Settings {
        writer_name: WriterName("Sara Novak".to_owned()),
        writer_notes: WriterNotes("I run a book shop.".to_owned()),
        ..Settings::default()
    };
    let mut engine = logging(engine_with(&settings));
    let desktop = FakeDesktop::with_text_around("Hi ", "Best, Sara")
        .with_field_name("Reply")
        .with_copy("Order 4471", Some(Duration::from_secs(5)));
    read_screen(&mut engine, &desktop, "Dinner at 7?");

    press_in(&mut engine, &desktop, Key::Char('A'));

    let prefaces = take_prefaces(&mut engine);
    let parts = [
        PromptPart::Notes,
        PromptPart::WriterName,
        PromptPart::Place,
        PromptPart::OtherApp(1),
        PromptPart::EarlierWriting,
        PromptPart::Clipboard,
        PromptPart::BelowField,
        PromptPart::AboveField,
        PromptPart::LastLineAbove,
        PromptPart::AfterCaret,
    ];
    let sizes = prefaces
        .iter()
        .map(|preface| parts.map(|part| preface.tokens_of(part)))
        .collect::<Vec<_>>();
    assert_eq!(sizes, [[6, 4, 4, 0, 0, 4, 0, 4, 4, 4]]);
    assert!(prefaces[0].tokens_of(PromptPart::Frame) > 0);
}

#[test]
fn part_without_text_has_no_size() {
    let mut engine = logging(engine_with(&Settings {
        writer_notes: WriterNotes(String::new()),
        ..Settings::default()
    }));

    press_in(&mut engine, &FakeDesktop::default(), Key::Char('A'));

    let parts = take_prefaces(&mut engine)
        .iter()
        .flat_map(|preface| preface.sizes.iter().map(|&(part, _)| part))
        .collect::<Vec<_>>();
    assert_eq!(parts, [PromptPart::Frame]);
}

#[test]
fn session_gives_a_fact_only_for_a_new_preface() {
    let mut engine = logging(Engine::default());
    let desktop = FakeDesktop::default();
    read_screen(&mut engine, &desktop, "Dinner at 7?");
    press_in(&mut engine, &desktop, Key::Char('S'));
    press_in(&mut engine, &desktop, Key::Char('u'));
    read_screen(&mut engine, &desktop, "Dinner at 7?");

    assert_eq!(
        take_causes(&mut engine),
        [(1, PrefaceCause::SessionStart, PrefaceState::InUse)]
    );
}

#[test]
fn preface_names_the_read_of_its_screen_text_and_the_age_of_that_read() {
    let mut engine = logging(Engine::default());
    let id = read_screen(&mut engine, &FakeDesktop::default().at(NOW), "Dinner at 7?");

    press_in(
        &mut engine,
        &FakeDesktop::default().at(Timestamp(NOW.0 + 42)),
        Key::Char('S'),
    );

    let screens = take_prefaces(&mut engine)
        .into_iter()
        .map(|preface| (preface.screen_read, preface.screen_age))
        .collect::<Vec<_>>();
    assert_eq!(screens, [(Some(id), Some(Duration::from_secs(42)))]);
}

#[test]
fn preface_names_the_read_of_the_tree_when_the_ocr_after_it_gives_no_lines() {
    let mut engine = logging(Engine::default());
    let desktop = FakeDesktop::default();
    let tree_read = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("no session runs");
    let ocr = OcrRead {
        area: ReadArea::Window,
    };
    let ocr_read = engine
        .start_ocr_after(tree_read, Some(screen_with("Dinner at 7?")), ocr)
        .expect("the read of the tree is the newest read");
    answer(&mut engine, &desktop, ocr_read, None);

    press_in(&mut engine, &desktop, Key::Char('S'));

    let reads = take_prefaces(&mut engine)
        .into_iter()
        .map(|preface| preface.screen_read)
        .collect::<Vec<_>>();
    assert_eq!(reads, [Some(tree_read)]);
}

#[test]
fn preface_after_a_move_of_the_focus_names_no_read() {
    let mut engine = logging(Engine::default());
    let desktop = FakeDesktop::default().at(NOW);
    read_screen(&mut engine, &desktop, "Dinner at 7?");
    engine.forget_screen();

    press_in(&mut engine, &desktop, Key::Char('S'));

    let screens = take_prefaces(&mut engine)
        .into_iter()
        .map(|preface| (preface.screen_read, preface.screen_age))
        .collect::<Vec<_>>();
    assert_eq!(screens, [(None, None)]);
}

#[test]
fn screen_text_with_news_gives_a_preface_in_use() {
    let mut engine = logging(Engine::default());
    let desktop = FakeDesktop::default();
    press_in(&mut engine, &desktop, Key::Char('S'));
    engine.take_log_facts();

    read_screen(&mut engine, &desktop, "Dinner at 7?");

    assert_eq!(
        take_causes(&mut engine),
        [(2, PrefaceCause::ScreenText, PrefaceState::InUse)]
    );
}

#[test]
fn screen_text_with_few_new_words_gives_a_preface_that_waits_and_then_one_in_use() {
    let mut engine = logging(Engine::default());
    let desktop = FakeDesktop::default();
    read_screen(&mut engine, &desktop, "Dinner at 7?");
    press_in(&mut engine, &desktop, Key::Char('S'));
    engine.on_completion(completion(""));
    engine.take_log_facts();
    let id = engine
        .start_screen_read(WINDOW_TREE_READ)
        .expect("the session can read the screen");
    let mut screen = screen_with("Dinner at 7?");
    screen.lines.insert(
        0,
        ScreenLine {
            text: "Hi".to_owned(),
            confidence: Confidence::CERTAIN,
            frame: ScreenRect {
                left: 0,
                top: 60,
                right: 500,
                bottom: 80,
            },
        },
    );
    answer(&mut engine, &desktop, id, Some(screen));
    let waiting = take_causes(&mut engine);

    engine.take_waiting_preface(&desktop);

    assert_eq!(
        (waiting, take_causes(&mut engine)),
        (
            vec![(2, PrefaceCause::ScreenText, PrefaceState::WaitsForSettle)],
            vec![(3, PrefaceCause::WaitingPreface, PrefaceState::InUse)]
        )
    );
}

fn mail_history() -> Vec<HistoryEntry> {
    vec![
        on_day(
            mail_entry("The Bluefin launch moved to the second week of May."),
            TODAY - 3,
        ),
        on_day(
            mail_entry("Weekend trip to the lake with the kids, back on Sunday."),
            TODAY,
        ),
    ]
}

#[test]
fn preface_tells_how_the_engine_picked_each_earlier_text() {
    let settings = history_settings(HistoryAccess::On, vec![mail_history_app(HistoryScope::AllApps)]);
    let mut engine = logging(engine_with_history(&settings, mail_history()));
    let mut desktop = mail_field().at(NOW);
    desktop.surroundings.window_title = Some("Bluefin launch".to_owned());

    press_in(&mut engine, &desktop, Key::Char('S'));

    let examples = take_prefaces(&mut engine)
        .into_iter()
        .map(|preface| preface.examples)
        .collect::<Vec<_>>();
    assert_eq!(
        examples,
        [[
            ExampleFact {
                days_ago: Some(3),
                is_same_app: true,
                rule: ExampleRule::TopicInPlace,
                rank: 1,
            },
            ExampleFact {
                days_ago: Some(0),
                is_same_app: true,
                rule: ExampleRule::NewestInPlace,
                rank: 2,
            }
        ]]
    );
}

#[test]
fn new_pick_of_the_examples_gives_a_preface_with_its_cause() {
    let mut history = mail_history();
    history.extend((0..3).map(|index| {
        on_day(
            mail_entry(&format!("Note number {index} about the garden and its fence.")),
            TODAY - 1,
        )
    }));
    let settings = history_settings(HistoryAccess::On, vec![mail_history_app(HistoryScope::AllApps)]);
    let mut engine = logging(engine_with_history(&settings, history));
    let typed = "We must talk about the Bluefin launch before the end of May";
    let field = |text: &str| {
        FakeDesktop::with_field_text(text)
            .in_app("com.apple.mail")
            .at(NOW)
    };
    type_text_in(&mut engine, &field(""), typed);
    engine.take_log_facts();

    engine.pick_examples_again(&field(typed));

    assert_eq!(
        take_causes(&mut engine),
        [(2, PrefaceCause::ExampleStep, PrefaceState::InUse)]
    );
}

#[test]
fn outcome_of_a_suggestion_names_the_preface_of_its_request() {
    let mut engine = logging(Engine::default());
    let desktop = FakeDesktop::default();
    press_in(&mut engine, &desktop, Key::Char('S'));
    read_screen(&mut engine, &desktop, "Dinner at 7?");
    press_in(&mut engine, &desktop, Key::Char('e'));
    engine.on_completion(completion("x"));
    engine.on_completion(completion("e you"));
    press_in(&mut engine, &desktop, Key::Escape);

    let prefaces = engine
        .take_log_facts()
        .into_iter()
        .filter_map(|fact| match fact {
            LogFact::SuggestionOutcome(outcome) => Some(outcome.preface),
            LogFact::NewPreface(_) => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(prefaces, [Some(PrefaceNumber(2))]);
}

#[test]
fn engine_without_a_suggestion_log_gives_no_fact() {
    let mut engine = Engine::default();
    let desktop = FakeDesktop::default();
    press_in(&mut engine, &desktop, Key::Char('S'));
    engine.on_completion(completion("ee you"));
    press_in(&mut engine, &desktop, Key::Escape);

    assert_eq!(engine.take_log_facts(), []);
}
