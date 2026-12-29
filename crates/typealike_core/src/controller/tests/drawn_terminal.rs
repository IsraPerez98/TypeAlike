//! Tests of a terminal that an app draws in its window without a field: the mirror shows only
//! after a block of the size of a cell moved with the typed characters.

use super::harness::{Call, Harness, completed};
use crate::controller::{CaretLook, CaretRead, Delivery, FocusChange};
use crate::desktop::{
    Confidence, CursorLook, EnergySaver, Field, FieldText, FullScreenActivity, GameActivity, OcrAvailability,
    OcrRead, OcrStart, ReadArea, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenSource, ScreenText,
    Surroundings, Timestamp,
};
use crate::engine::{MirrorAnchor, MirrorAnchorKind};
use crate::inference::InferenceRequest;
use crate::key::Key;
use crate::log_facts::{LogFact, TerminalSearch, TerminalSearchEnd};
use crate::settings::{
    HistoryScope, PersonalizationSettings, ScreenTextAccess, ScreenTextSettings, Settings, SuggestionPlaces,
};
use crate::suggestion_log::SuggestionLog;
use crate::test_support::{history_app, suggestion_app};

const WINDOW: ScreenRect = rect(200, 80, 1224, 848);
const PANE: ScreenRect = rect(509, 601, 1219, 815);
/// An icon of the title bar, a little smaller than a cell of the terminal.
const ICON: ScreenRect = rect(1142, 94, 1148, 104);
/// A gap between two key names in a list of commands, a little larger than a cell.
const GAP: ScreenRect = rect(892, 128, 901, 143);
const APP: &str = "com.example.codepad";
/// The text of which the user types the start and the model completes the rest.
const SUGGESTED: &str = "Deploy the staging server after lunch";
const TERMINAL_LINE: &str = "The harbor report lists nineteen boats";

const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

/// The cursor after `chars` characters of the input line, in cells of 7 x 14 points.
const fn cursor_after(chars: i32) -> ScreenRect {
    let left = 802 + 7 * chars;
    rect(left, 791, left + 7, 805)
}

fn codepad() -> Surroundings {
    Surroundings {
        app_id: Some(APP.to_owned()),
        app_name: Some("Codepad".to_owned()),
        is_window_without_field: true,
        ..Surroundings::default()
    }
}

fn harness_with(settings: Settings) -> Harness {
    in_codepad(Harness::new(settings))
}

fn in_codepad(mut harness: Harness) -> Harness {
    harness.shell.surroundings = codepad();
    harness.shell.caret_look = CaretLook::Now(CaretRead::default());
    harness.shell.ocr = OcrAvailability::Ready;
    harness.shell.ocr_start = OcrStart::Immediate;
    harness.shell.now = Some(Timestamp(1_795_100_400));
    harness
}

fn harness() -> Harness {
    harness_with(Settings::default())
}

/// The reads of the screen that the controller asked for since the last call.
fn started_reads(harness: &mut Harness) -> Vec<(ScreenReadId, ScreenSource)> {
    harness
        .take_calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::ReadScreen(read, source) => Some((read, source)),
            _ => None,
        })
        .collect()
}

fn answer(harness: &mut Harness, read: ScreenReadId, text: Option<ScreenText>, blocks: &[ScreenRect]) {
    let cursor = Some(CursorLook {
        field: WINDOW,
        blocks: blocks.to_vec(),
    });
    answer_with(harness, read, text, cursor);
}

fn answer_with(
    harness: &mut Harness,
    read: ScreenReadId,
    text: Option<ScreenText>,
    cursor: Option<CursorLook>,
) {
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text,
            cursor,
        }),
        &mut harness.shell,
    );
}

/// Types `character`, and completes the typed text to [`SUGGESTED`] when the key asks for a
/// completion.
fn type_with_answer(harness: &mut Harness, character: char) {
    let requests = harness.requests().len();
    harness.press(Key::Char(character));
    let typed = harness.controller.app.text_before_caret();
    let rest = SUGGESTED.strip_prefix(typed).unwrap_or_default();
    if harness.requests().len() > requests {
        harness.answer(completed(rest));
    }
}

/// Types `character`, and answers the look that the key starts with `blocks`. Returns whether the
/// key started a look.
fn type_and_look(harness: &mut Harness, character: char, blocks: &[ScreenRect]) -> bool {
    type_with_answer(harness, character);
    let look = started_reads(harness)
        .into_iter()
        .find(|(_, source)| *source == ScreenSource::Cursor);
    if let Some((read, _)) = look {
        answer(harness, read, None, blocks);
    }
    look.is_some()
}

/// Types `character`, and answers the look that the key starts without pixels, as when the capture
/// of the window fails. Returns whether the key started a look.
fn type_and_look_without_pixels(harness: &mut Harness, character: char) -> bool {
    type_with_answer(harness, character);
    let look = started_reads(harness).first().copied();
    if let Some((read, _)) = look {
        answer_with(harness, read, None, None);
    }
    look.is_some()
}

/// The number of the requests that the keys of `text` make after `harness` typed the characters
/// before them, each key with a look that finds only [`ICON`].
fn requests_without_a_terminal(harness: &mut Harness, text: &str) -> usize {
    let requests_before = harness.requests().len();
    for character in text.chars() {
        type_and_look(harness, character, &[ICON]);
    }
    harness.requests().len() - requests_before
}

/// Types "De", with a cursor that moves with the second key.
fn prove_the_terminal(harness: &mut Harness) {
    type_and_look(harness, 'D', &[ICON, cursor_after(0)]);
    type_and_look(harness, 'e', &[ICON, cursor_after(1)]);
}

/// The anchor of the mirror of the suggestion after the caret settled.
fn settled_anchor(harness: &mut Harness) -> Option<MirrorAnchor> {
    harness.settle_caret();
    anchor(harness)
}

/// The anchor of the mirror of the ghost text that waits for its place or shows.
fn anchor(harness: &Harness) -> Option<MirrorAnchor> {
    let view = harness.shell.ghost_view.clone();
    view.expect("a ghost text").mirror_anchor
}

const fn at(cursor: ScreenRect) -> MirrorAnchor {
    MirrorAnchor {
        frame: cursor,
        kind: MirrorAnchorKind::Cursor,
    }
}

#[test]
fn ghost_shows_at_the_cursor_that_moved_with_the_typed_character() {
    let mut harness = harness();

    prove_the_terminal(&mut harness);

    assert_eq!(settled_anchor(&mut harness), Some(at(cursor_after(1))));
}

#[test]
fn ghost_that_waited_for_the_proof_shows_when_the_cursor_moves() {
    let mut harness = harness();
    type_and_look(&mut harness, 'D', &[ICON, cursor_after(0)]);
    type_with_answer(&mut harness, 'e');
    let (look, _) = started_reads(&mut harness)[0];
    let anchor_before_the_proof = settled_anchor(&mut harness);

    answer(&mut harness, look, None, &[ICON, cursor_after(1)]);

    let anchor = harness
        .shell
        .ghost_view
        .clone()
        .and_then(|view| view.mirror_anchor);
    assert_eq!(
        [anchor_before_the_proof, anchor],
        [None, Some(at(cursor_after(1)))]
    );
}

#[test]
fn blocks_that_do_not_move_with_the_typed_characters_give_no_place_for_a_ghost() {
    let looks: [[&[ScreenRect]; 3]; 6] = [
        [&[ICON], &[ICON], &[ICON]],
        [&[cursor_after(0)], &[cursor_after(0)], &[cursor_after(0)]],
        [&[ICON, GAP], &[ICON, GAP], &[ICON, GAP]],
        [&[ICON], &[ICON, GAP], &[ICON, GAP]],
        [&[cursor_after(9)], &[cursor_after(8)], &[cursor_after(7)]],
        [&[cursor_after(0)], &[cursor_after(9)], &[cursor_after(18)]],
    ];

    let anchors = looks.map(|looks| {
        let mut harness = harness();
        for (character, blocks) in "Dep".chars().zip(looks) {
            type_and_look(&mut harness, character, blocks);
        }
        settled_anchor(&mut harness)
    });

    assert_eq!(anchors, [None; 6]);
}

#[test]
fn look_that_misses_the_cursor_does_not_stop_the_proof() {
    let mut harness = harness();
    type_and_look(&mut harness, 'D', &[ICON, cursor_after(0)]);
    type_and_look(&mut harness, 'e', &[ICON]);

    type_and_look(&mut harness, 'p', &[ICON, cursor_after(2)]);

    assert_eq!(settled_anchor(&mut harness), Some(at(cursor_after(2))));
}

#[test]
fn look_that_finds_only_the_icon_keeps_the_proven_cursor() {
    let mut harness = harness();
    let (read, _) = text_read_after_the_proof(&mut harness);
    answer(&mut harness, read, Some(pane_text()), &[ICON, cursor_after(1)]);
    for character in "ploy the staging ser".chars() {
        type_with_answer(&mut harness, character);
    }
    settled_anchor(&mut harness);
    let (look, source) = started_reads(&mut harness)[0];

    answer(&mut harness, look, None, &[ICON]);

    let kept = MirrorAnchor {
        frame: cursor_after(1),
        kind: MirrorAnchorKind::Kept,
    };
    assert_eq!(
        (source, settled_anchor(&mut harness)),
        (ScreenSource::Cursor, Some(kept))
    );
}

#[test]
fn list_of_commands_over_a_proven_terminal_gets_no_ghost() {
    let mut harness = harness();
    prove_the_terminal(&mut harness);
    harness.press(Key::Other);

    type_and_look(&mut harness, 'D', &[ICON, GAP]);
    type_and_look(&mut harness, 'e', &[ICON, GAP]);

    assert_eq!(settled_anchor(&mut harness), None);
}

#[test]
fn text_of_a_closed_list_of_commands_does_not_go_into_the_terminal_text() {
    let mut harness = harness();
    type_and_look(&mut harness, 'D', &[ICON, GAP]);
    harness.press(Key::Escape);

    prove_the_terminal(&mut harness);

    assert_eq!(harness.controller.app.text_before_caret(), "De");
}

#[test]
fn session_in_a_window_without_a_terminal_gets_four_looks() {
    let mut harness = harness();
    let text = "abcdefghijklmnopqrstuvwxyz";

    let looks = text
        .chars()
        .enumerate()
        .filter_map(|(index, character)| type_and_look(&mut harness, character, &[ICON]).then_some(index + 1))
        .collect::<Vec<_>>();

    assert_eq!(looks, [1, 2, 3, 4]);
}

#[test]
fn window_without_a_terminal_gets_no_request_after_its_fourth_look() {
    let mut harness = harness();

    let requests = ["abc", "d", "efghij"].map(|text| requests_without_a_terminal(&mut harness, text));

    assert_eq!(requests, [3, 1, 0]);
}

#[test]
fn suggestion_log_masks_the_text_of_a_window_until_a_look_proves_a_terminal() {
    let mut harness = harness();
    prove_the_terminal(&mut harness);
    type_and_look(&mut harness, 'x', &[ICON, cursor_after(2)]);

    let masked = harness
        .requests()
        .iter()
        .filter_map(|request| match request {
            InferenceRequest::Complete { masked_chars, .. } => Some(masked_chars.0),
            _ => None,
        })
        .collect::<Vec<_>>();

    assert_eq!(masked, [1, 0]);
}

#[test]
fn next_session_in_a_window_without_a_terminal_gets_requests_again() {
    let mut harness = harness();
    requests_without_a_terminal(&mut harness, "abcdef");
    harness.press(Key::Other);

    let requests = requests_without_a_terminal(&mut harness, "ab");

    assert_eq!(requests, 2);
}

#[test]
fn looks_without_pixels_do_not_use_up_the_looks_for_the_proof() {
    let mut harness = harness();
    for character in "Dep".chars() {
        type_and_look_without_pixels(&mut harness, character);
    }

    type_and_look(&mut harness, 'l', &[ICON, cursor_after(3)]);
    type_and_look(&mut harness, 'o', &[ICON, cursor_after(4)]);

    assert_eq!(settled_anchor(&mut harness), Some(at(cursor_after(4))));
}

#[test]
fn window_that_never_gives_pixels_gets_four_looks() {
    let mut harness = harness();

    let looks = "abcdefgh"
        .chars()
        .map(|character| type_and_look_without_pixels(&mut harness, character))
        .collect::<Vec<_>>();

    assert_eq!(looks, [true, true, true, true, false, false, false, false]);
}

#[test]
fn window_gets_no_look_when_the_settings_or_the_platform_allow_none() {
    let mut without_screen_text = harness_with(Settings {
        screen_text: ScreenTextSettings {
            access: ScreenTextAccess::Denied,
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    });
    let mut without_suggestions = harness_with(Settings {
        suggestion_places: SuggestionPlaces {
            apps: vec![suggestion_app(APP, "Codepad", false)],
            ..SuggestionPlaces::default()
        },
        ..Settings::default()
    });
    let mut without_permission = harness();
    without_permission.shell.ocr = OcrAvailability::NotPermitted;

    let looks = [
        &mut without_screen_text,
        &mut without_suggestions,
        &mut without_permission,
    ]
    .map(|harness| type_and_look(harness, 'D', &[ICON, cursor_after(0)]));

    assert_eq!(looks, [false; 3]);
}

#[test]
fn window_gets_no_look_where_no_suggestion_shows() {
    let changes: [fn(&mut Harness); 6] = [
        |harness| harness.toggle_pause(),
        |harness| harness.change_energy_saver(EnergySaver::On),
        |harness| harness.change_game(GameActivity::InFront),
        |harness| harness.change_full_screen(FullScreenActivity::InFront),
        |harness| harness.shell.field = Field::Excluded,
        |harness| harness.shell.surroundings.is_search_field = true,
    ];

    let looks = changes.map(|change| {
        let mut harness = harness();
        change(&mut harness);
        type_and_look(&mut harness, 'D', &[ICON, cursor_after(0)])
    });

    assert_eq!(looks, [false; 6]);
}

#[test]
fn icon_of_a_window_without_a_field_is_not_the_cursor_in_a_terminal_field_of_the_app() {
    let mut harness = harness();
    type_and_look(&mut harness, 'D', &[ICON]);
    harness.shell.surroundings = Surroundings {
        has_unreadable_text: true,
        shows_text_only_on_screen: true,
        is_window_without_field: false,
        ..codepad()
    };
    harness.shell.caret_look = CaretLook::Now(CaretRead {
        field: Some(WINDOW),
        ..CaretRead::default()
    });
    harness.shell.focus_change = FocusChange::Changed;
    type_with_answer(&mut harness, 'D');
    let (read, _) = started_reads(&mut harness)[0];

    answer(&mut harness, read, None, &[ICON, cursor_after(0)]);

    let kind = settled_anchor(&mut harness).map(|anchor| anchor.kind);
    assert_eq!(kind, Some(MirrorAnchorKind::FieldBottom));
}

fn pane_text() -> ScreenText {
    let line = |text: &str, top: i32, right: i32| ScreenLine {
        text: text.to_owned(),
        frame: rect(529, top, right, top + 14),
        confidence: Confidence::CERTAIN,
    };
    ScreenText {
        lines: vec![line(TERMINAL_LINE, 763, 795), line("$ De", 791, 809)],
        caret: None,
        field: PANE,
    }
}

/// Proves the terminal, and returns the read of its text that the proof starts.
fn text_read_after_the_proof(harness: &mut Harness) -> (ScreenReadId, ScreenSource) {
    type_and_look(harness, 'D', &[ICON, cursor_after(0)]);
    harness.press(Key::Char('e'));
    let (look, _) = started_reads(harness)[0];
    answer(harness, look, None, &[ICON, cursor_after(1)]);
    started_reads(harness)[0]
}

fn last_prompt(harness: &Harness) -> String {
    match harness.last_request() {
        Some(InferenceRequest::Complete { prompt, .. }) => prompt.0,
        request => panic!("the key asks for a completion: {request:?}"),
    }
}

#[test]
fn proof_reads_the_text_of_the_pane_around_the_cursor() {
    let mut harness = harness();

    let (_, source) = text_read_after_the_proof(&mut harness);

    assert_eq!(
        source,
        ScreenSource::Ocr(OcrRead {
            area: ReadArea::PaneAround(cursor_after(1)),
        })
    );
}

#[test]
fn prompt_of_a_drawn_terminal_holds_the_text_of_its_pane() {
    let mut harness = harness();
    let (read, _) = text_read_after_the_proof(&mut harness);

    answer(&mut harness, read, Some(pane_text()), &[ICON, cursor_after(1)]);

    let prompt = last_prompt(&harness);
    assert!(prompt.contains(TERMINAL_LINE), "{prompt}");
}

#[test]
fn text_of_a_pane_whose_session_ended_goes_to_no_prompt() {
    let mut harness = harness();
    let (read, _) = text_read_after_the_proof(&mut harness);
    harness.press(Key::Enter);

    answer(&mut harness, read, Some(pane_text()), &[ICON, cursor_after(1)]);
    harness.press(Key::Char('g'));

    let prompt = last_prompt(&harness);
    assert!(!prompt.contains(TERMINAL_LINE), "{prompt}");
}

/// Moves the focus of `harness` to another app, where the user wrote about the topic of
/// [`TERMINAL_LINE`], settles the input there, and
/// answers the reads of its screen. Returns whether the controller then reads the window of the app
/// before.
fn move_to_another_app(harness: &mut Harness) -> bool {
    harness.shell.surroundings = Surroundings {
        app_id: Some("com.example.letters".to_owned()),
        app_name: Some("Letters".to_owned()),
        field_text: Some(FieldText {
            before_caret: "Our harbor ".to_owned(),
            ..FieldText::default()
        }),
        ..Surroundings::default()
    };
    move_focus(harness);
    let mut calls = harness.take_calls();
    while let Some(read) = calls.iter().find_map(|call| match call {
        Call::ReadScreen(read, _) => Some(*read),
        _ => None,
    }) {
        harness.controller.on_delivery(
            Delivery::Screen(ScreenRead {
                id: read,
                text: Some(ScreenText::default()),
                cursor: None,
            }),
            &mut harness.shell,
        );
        calls = harness.take_calls();
    }
    calls.iter().any(|call| matches!(call, Call::ReadAppWindow(..)))
}

/// Settles the input after another window got the focus.
fn move_focus(harness: &mut Harness) {
    harness.shell.focus_change = FocusChange::Changed;
    harness.settle_input();
    harness.shell.focus_change = FocusChange::Unchanged;
}

/// Whether the first key in another app reads the window of the drawn terminal, and whether its
/// prompt holds the text of that terminal.
fn text_for_another_app(harness: &mut Harness) -> (bool, bool) {
    harness.take_calls();
    let reads_the_window = move_to_another_app(harness);
    harness.press(Key::Char('H'));
    (reads_the_window, last_prompt(harness).contains(TERMINAL_LINE))
}

#[test]
fn drawn_terminal_gives_its_text_only_while_its_app_shares_its_earlier_writing_with_all_apps() {
    let scopes = [HistoryScope::Off, HistoryScope::ThisApp, HistoryScope::AllApps];

    let texts = scopes.map(|scope| {
        let mut harness = harness_with(Settings {
            personalization: PersonalizationSettings {
                apps: vec![history_app(APP, "Codepad", scope)],
                ..PersonalizationSettings::default()
            },
            ..Settings::default()
        });
        let (read, _) = text_read_after_the_proof(&mut harness);
        answer(&mut harness, read, Some(pane_text()), &[ICON, cursor_after(1)]);
        harness.settle_input();
        text_for_another_app(&mut harness)
    });

    assert_eq!(texts, [(false, false), (false, false), (false, true)]);
}

#[test]
fn window_without_a_field_that_showed_no_terminal_is_read_in_another_app() {
    let mut harness = harness();
    move_focus(&mut harness);

    let (reads_the_window, _) = text_for_another_app(&mut harness);

    assert!(reads_the_window);
}

#[test]
fn text_field_that_shows_after_the_proof_takes_the_session() {
    let mut harness = harness();
    prove_the_terminal(&mut harness);
    harness.shell.surroundings = Surroundings {
        field_text: Some(FieldText {
            before_caret: "Dear Owen, De".to_owned(),
            after_caret: String::new(),
        }),
        is_window_without_field: false,
        ..codepad()
    };

    harness.settle_input();

    assert_eq!(harness.controller.app.text_before_caret(), "Dear Owen, De");
}

#[test]
fn text_of_a_drawn_terminal_stays_out_of_the_earlier_writing() {
    let mut harness = harness();
    prove_the_terminal(&mut harness);
    harness.type_text("ploy the boats of the harbor report");
    harness.shell.focus_change = FocusChange::Changed;

    harness.settle_input();

    assert_eq!(harness.controller.kept_items().history_entries, 0);
}

/// Answers the newest look with `blocks`, and leaves the calls that the shell got as they are.
fn answer_newest_look(harness: &mut Harness, blocks: &[ScreenRect]) {
    let look = harness.shell.calls.iter().rev().find_map(|call| match call {
        Call::ReadScreen(read, ScreenSource::Cursor) => Some(*read),
        _ => None,
    });
    answer(harness, look.expect("a look at the cursor"), None, blocks);
}

/// A run in Codepad with a suggestion log.
fn logging_harness() -> Harness {
    in_codepad(Harness::with_suggestion_log(
        Settings::default(),
        SuggestionLog::On,
    ))
}

fn terminal_searches(harness: &Harness) -> Vec<TerminalSearch> {
    harness
        .shell
        .log_facts
        .iter()
        .filter_map(|(fact, _)| match fact {
            LogFact::TerminalSearch(search) => Some(*search),
            _ => None,
        })
        .collect()
}

#[test]
fn suggestion_log_tells_the_looks_before_the_proof_once_for_each_session() {
    let mut harness = logging_harness();

    type_and_look(&mut harness, 'D', &[ICON, cursor_after(0)]);
    type_and_look(&mut harness, 'e', &[ICON]);
    type_and_look(&mut harness, 'p', &[ICON, cursor_after(2)]);
    type_and_look(&mut harness, 'l', &[ICON, cursor_after(3)]);
    harness.press(Key::Other);

    assert_eq!(
        terminal_searches(&harness),
        [TerminalSearch {
            end: TerminalSearchEnd::Proven,
            looks: 3,
            typed_chars: 3,
        }]
    );
}

#[test]
fn suggestion_log_tells_that_a_session_ended_its_search_without_a_proof() {
    let searches = ["De", "Deploy"].map(|typed| {
        let mut harness = logging_harness();
        for character in typed.chars() {
            type_and_look(&mut harness, character, &[ICON]);
        }
        let searches_before_the_end = terminal_searches(&harness);
        harness.press(Key::Other);
        (searches_before_the_end, terminal_searches(&harness))
    });

    let ended = |end, looks, typed_chars| TerminalSearch {
        end,
        looks,
        typed_chars,
    };
    assert_eq!(
        searches,
        [
            (vec![], vec![ended(TerminalSearchEnd::SessionEnded, 2, 2)]),
            (vec![], vec![ended(TerminalSearchEnd::LooksUsedUp, 4, 6)]),
        ]
    );
}

#[test]
fn click_and_change_of_the_settings_end_a_search_and_a_field_without_suggestions_has_none() {
    let ends: [fn(&mut Harness); 3] = [
        |harness| {
            type_and_look(harness, 'D', &[ICON]);
            harness.controller.on_context_lost(&mut harness.shell);
        },
        |harness| {
            type_and_look(harness, 'D', &[ICON]);
            harness.toggle_pause();
            harness.settle_input();
        },
        |harness| {
            harness.shell.surroundings.is_search_field = true;
            type_and_look(harness, 'D', &[ICON]);
            harness.controller.on_context_lost(&mut harness.shell);
        },
    ];

    let counts = ends.map(|end| {
        let mut harness = logging_harness();
        end(&mut harness);
        terminal_searches(&harness).len()
    });

    assert_eq!(counts, [1, 1, 0]);
}

#[test]
fn suggestion_log_changes_no_call_in_a_window_without_a_field() {
    let [mut logging, mut silent] = [logging_harness(), harness()].map(|mut harness| {
        for chars in 0..2 {
            harness.press(Key::Char('D'));
            answer_newest_look(&mut harness, &[ICON, cursor_after(chars)]);
        }
        harness.press(Key::Enter);
        harness.press(Key::Char('D'));
        answer_newest_look(&mut harness, &[ICON]);
        harness.press(Key::Other);
        harness
    });

    assert_eq!(
        (logging.requests(), logging.take_calls()),
        (silent.requests(), silent.take_calls())
    );
    assert_eq!(
        (terminal_searches(&logging).len(), silent.shell.log_facts.len()),
        (2, 0)
    );
}
