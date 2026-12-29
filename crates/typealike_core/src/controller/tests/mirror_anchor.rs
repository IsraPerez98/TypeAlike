//! Tests of the anchor of the mirror in a field that gives no caret, which the mirror shows below,
//! else above: the block cursor that a look at the pixels of a terminal finds, else the bottom
//! edge of the terminal.

use super::harness::{Call, Harness, completed};
use crate::controller::{CaretLook, CaretRead, Delivery, FocusChange};
use crate::desktop::{
    Confidence, CursorLook, OcrAvailability, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenSource,
    ScreenText, Surroundings, Timestamp,
};
use crate::engine::{InputLineOutcome, MirrorAnchor, MirrorAnchorKind, NoInputLineText};
use crate::inference::InferenceRequest;
use crate::key::Key;
use crate::settings::Settings;

const WINDOW: ScreenRect = ScreenRect {
    left: 0,
    top: 33,
    right: 1512,
    bottom: 908,
};
const CURSOR: ScreenRect = cell(276, 713);
const CURSOR_ON_THE_NEXT_ROW: ScreenRect = cell(256, 733);
const BOTTOM_EDGE: MirrorAnchor = MirrorAnchor {
    frame: ScreenRect { top: 908, ..WINDOW },
    kind: MirrorAnchorKind::FieldBottom,
};

/// Small marks that the window draws beside the cursor, smaller than a cell.
const MARKS: [ScreenRect; 4] = [mark(20, 600), mark(28, 600), mark(40, 600), mark(48, 600)];

const fn mark(left: i32, top: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right: left + 4,
        bottom: top + 10,
    }
}

/// The blocks of a look that found `cursor` and the [`MARKS`].
fn with_marks(cursor: ScreenRect) -> Vec<ScreenRect> {
    [MARKS.as_slice(), &[cursor]].concat()
}

/// A cell of a terminal font of 9 x 20 points with its top left corner at `left`, `top`.
const fn cell(left: i32, top: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right: left + 9,
        bottom: top + 20,
    }
}

fn terminal() -> Surroundings {
    Surroundings {
        app_id: Some("dev.herdr.app".to_owned()),
        app_name: Some("Herdr".to_owned()),
        has_unreadable_text: true,
        shows_text_only_on_screen: true,
        ..Surroundings::default()
    }
}

/// A harness in a field of `surroundings` whose frame is [`WINDOW`] and which gives no caret, on
/// a platform that can capture the screen.
fn harness_in(surroundings: Surroundings) -> Harness {
    let mut harness = Harness::new(Settings::default());
    harness.shell.surroundings = surroundings;
    harness.shell.caret_look = CaretLook::Now(CaretRead {
        field: Some(WINDOW),
        ..CaretRead::default()
    });
    harness.shell.ocr = OcrAvailability::Ready;
    harness
}

/// The reads of the screen that the controller asked for since the last call.
fn screen_reads(harness: &mut Harness) -> Vec<(ScreenReadId, ScreenSource)> {
    harness
        .take_calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::ReadScreen(read, source) => Some((read, source)),
            _ => None,
        })
        .collect()
}

/// The looks at the cursor that the controller asked for since the last call.
fn cursor_looks(harness: &mut Harness) -> Vec<ScreenReadId> {
    screen_reads(harness)
        .into_iter()
        .filter(|(_, source)| *source == ScreenSource::Cursor)
        .map(|(read, _)| read)
        .collect()
}

fn answer_read(
    harness: &mut Harness,
    read: ScreenReadId,
    text: Option<ScreenText>,
    blocks: Option<Vec<ScreenRect>>,
) {
    let cursor = blocks.map(|blocks| CursorLook {
        field: WINDOW,
        blocks,
    });
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text,
            cursor,
        }),
        &mut harness.shell,
    );
}

/// Gives `harness` the look of `read` that found `blocks`, before the text of `read`.
fn answer_cursor_before_text(harness: &mut Harness, read: ScreenReadId, blocks: Vec<ScreenRect>) {
    harness.controller.on_delivery(
        Delivery::CursorLook {
            read,
            look: CursorLook {
                field: WINDOW,
                blocks,
            },
        },
        &mut harness.shell,
    );
}

/// Types "D" in `harness`, and returns the read of the key, an OCR of the field.
fn press_first_key(harness: &mut Harness) -> ScreenReadId {
    harness.press(Key::Char('D'));
    screen_reads(harness)
        .into_iter()
        .find(|(_, source)| matches!(source, ScreenSource::Ocr(_)))
        .expect("the first key reads the field with the OCR")
        .0
}

/// Types "D" in `harness`, and answers the read of the key, an OCR of the field, with `text` and a
/// look that found `blocks`.
fn answer_session_read(harness: &mut Harness, text: ScreenText, blocks: Option<Vec<ScreenRect>>) {
    let ocr_read = press_first_key(harness);
    answer_read(harness, ocr_read, Some(text), blocks);
}

/// Types "D" in `harness`, answers the OCR read of the key with a look that found `blocks`, shows
/// the suggestion, and returns the anchor of the mirror of the shown view.
fn anchor_after_a_session_read(
    harness: &mut Harness,
    blocks: Option<Vec<ScreenRect>>,
) -> Option<MirrorAnchor> {
    answer_session_read(harness, ScreenText::default(), blocks);
    shown_anchor(harness)
}

const SIDEBAR_LINE: &str = "Garden planner";
const PANE_LINE: &str = "Water the herbs before nine";
const PANEL_LINE: &str = "Compost bins are full";

/// The lines of a window with a sidebar, a terminal pane with [`CURSOR`] and a panel at the right.
fn window_with_panes() -> ScreenText {
    let line = |text: &str, left: i32, right: i32| ScreenLine {
        text: text.to_owned(),
        frame: ScreenRect {
            left,
            top: 300,
            right,
            bottom: 315,
        },
        confidence: Confidence::CERTAIN,
    };
    ScreenText {
        lines: vec![
            line(SIDEBAR_LINE, 18, 200),
            line(PANE_LINE, 260, 1157),
            line(PANEL_LINE, 1212, 1400),
        ],
        caret: None,
        field: WINDOW,
    }
}

const INPUT_MARK: &str = "❯";
const STATUS_LINE: &str = "main • 2 agents running";

/// The lines of a terminal pane with an answer, the input line of [`CURSOR`] and a status line
/// below that row, all in the field of the read.
fn pane_with_a_status_line() -> ScreenText {
    let line = |text: &str, top: i32, right: i32| ScreenLine {
        text: text.to_owned(),
        frame: ScreenRect {
            left: 260,
            top,
            right,
            bottom: top + 15,
        },
        confidence: Confidence::CERTAIN,
    };
    ScreenText {
        lines: vec![
            line(PANE_LINE, 300, 1157),
            line(INPUT_MARK, 715, 270),
            line(STATUS_LINE, 860, 600),
        ],
        caret: None,
        field: WINDOW,
    }
}

/// Types "D" in `harness`, answers the OCR read of the key with `text` and a look that found
/// `blocks`, and returns the prompt of the newest request.
fn prompt_after_a_session_read(
    harness: &mut Harness,
    text: ScreenText,
    blocks: Option<Vec<ScreenRect>>,
) -> String {
    answer_session_read(harness, text, blocks);
    match harness.last_request() {
        Some(InferenceRequest::Complete { prompt, .. }) => prompt.0,
        request => panic!("the read asks for a completion again: {request:?}"),
    }
}

/// Shows a suggestion after the typed text, and returns the anchor of the mirror of the view.
fn shown_anchor(harness: &mut Harness) -> Option<MirrorAnchor> {
    harness.answer(completed("eploy the staging server"));
    harness.settle_caret();
    harness
        .shell
        .ghost_view
        .clone()
        .expect("a shown ghost text")
        .mirror_anchor
}

/// Types "ep" after a session read that found [`CURSOR`], proves with a look that the cursor moved
/// with the typed characters, then types `text`. Returns the looks at the cursor that the shown
/// suggestions after `text` asked for.
fn looks_after_the_proof(text: &str) -> Vec<ScreenReadId> {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    let cursor_after_two_characters = cell(CURSOR.left + 18, CURSOR.top);
    answer_look_after_typing(&mut harness, "ep", vec![cursor_after_two_characters]);
    harness.type_text(text);
    shown_anchor(&mut harness);
    cursor_looks(&mut harness)
}

#[test]
fn shell_notes_what_the_session_read_took_from_the_input_line() {
    let mut harness = harness_in(terminal());

    answer_session_read(&mut harness, pane_with_a_status_line(), Some(vec![CURSOR]));

    let outcomes = harness
        .take_calls()
        .into_iter()
        .filter(|call| matches!(call, Call::InputLine(_)))
        .collect::<Vec<_>>();
    assert_eq!(
        outcomes,
        [Call::InputLine(InputLineOutcome::NotTaken(
            NoInputLineText::OnlyPromptMark
        ))]
    );
}

#[test]
fn mirror_of_a_terminal_without_a_found_cursor_anchors_at_its_bottom_edge() {
    let mut harness = harness_in(terminal());

    let anchor = anchor_after_a_session_read(&mut harness, None);

    assert_eq!(anchor, Some(BOTTOM_EDGE));
}

#[test]
fn mirror_of_an_editor_that_gives_no_caret_stays_next_to_the_field() {
    let editor = Surroundings {
        has_unreadable_text: true,
        ..Surroundings::default()
    };
    let mut harness = harness_in(editor);
    harness.press(Key::Char('D'));

    let anchor = shown_anchor(&mut harness);

    assert_eq!(anchor, None);
}

#[test]
fn mirror_shows_below_the_cursor_that_the_session_read_finds() {
    let mut harness = harness_in(terminal());

    let anchor = anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));

    assert_eq!(
        anchor,
        Some(MirrorAnchor {
            frame: CURSOR,
            kind: MirrorAnchorKind::Cursor,
        })
    );
}

const AT_THE_CURSOR: MirrorAnchor = MirrorAnchor {
    frame: CURSOR,
    kind: MirrorAnchorKind::Cursor,
};

#[test]
fn ghost_at_the_bottom_edge_moves_to_the_cursor_that_the_session_read_finds_before_its_text() {
    let mut harness = harness_in(terminal());
    let read = press_first_key(&mut harness);
    let anchor_before_the_look = shown_anchor(&mut harness);

    answer_cursor_before_text(&mut harness, read, vec![CURSOR]);

    assert_eq!(
        [anchor_before_the_look, shown_mirror_anchor(&harness)],
        [Some(BOTTOM_EDGE), Some(AT_THE_CURSOR)]
    );
}

#[test]
fn first_ghost_after_the_cursor_of_the_session_read_shows_at_the_cursor() {
    let mut harness = harness_in(terminal());
    let read = press_first_key(&mut harness);

    answer_cursor_before_text(&mut harness, read, vec![CURSOR]);

    assert_eq!(shown_anchor(&mut harness), Some(AT_THE_CURSOR));
}

#[test]
fn cursor_before_the_text_asks_for_no_prompt() {
    let mut harness = harness_in(terminal());
    let read = press_first_key(&mut harness);
    shown_anchor(&mut harness);
    let requests_before_the_look = harness.requests();

    answer_cursor_before_text(&mut harness, read, vec![CURSOR]);

    assert_eq!(harness.requests(), requests_before_the_look);
}

#[test]
fn cursor_before_the_text_keeps_the_cursor_of_the_session_read() {
    let mut harness = harness_in(terminal());
    let read = press_first_key(&mut harness);
    answer_cursor_before_text(&mut harness, read, vec![CURSOR]);

    answer_read(
        &mut harness,
        read,
        Some(ScreenText::default()),
        Some(vec![CURSOR]),
    );

    assert_eq!(shown_anchor(&mut harness), Some(AT_THE_CURSOR));
}

#[test]
fn cursor_before_the_text_without_a_block_still_looks_again_at_the_next_key() {
    let mut harness = harness_in(terminal());
    let read = press_first_key(&mut harness);
    answer_cursor_before_text(&mut harness, read, vec![]);
    answer_read(&mut harness, read, Some(ScreenText::default()), Some(vec![]));
    shown_anchor(&mut harness);

    let looks = answer_look_after_typing(&mut harness, "e", vec![]);

    assert_eq!(looks, 1);
}

#[test]
fn cursor_before_the_text_of_an_ended_read_leaves_the_mirror_at_the_bottom_edge() {
    let mut harness = harness_in(terminal());
    let read = press_first_key(&mut harness);
    harness.run_out_screen_read_deadline();

    answer_cursor_before_text(&mut harness, read, vec![CURSOR]);

    assert_eq!(shown_anchor(&mut harness), Some(BOTTOM_EDGE));
}

/// Types "D" in `harness`, gives it the look of the OCR read of the key that found [`CURSOR`]
/// before the text of the read when `is_cursor_first`, then answers that read with `text` and the
/// same look. Returns the prompt of the newest request.
fn prompt_after_a_read_with_the_cursor_first(
    harness: &mut Harness,
    text: ScreenText,
    is_cursor_first: bool,
) -> String {
    let read = press_first_key(harness);
    if is_cursor_first {
        answer_cursor_before_text(harness, read, vec![CURSOR]);
    }
    answer_read(harness, read, Some(text), Some(vec![CURSOR]));
    match harness.last_request() {
        Some(InferenceRequest::Complete { prompt, .. }) => prompt.0,
        request => panic!("the read asks for a completion again: {request:?}"),
    }
}

#[test]
fn cursor_before_the_text_gives_the_same_prompt_as_the_cursor_with_the_text() {
    let screens = [
        window_with_panes(),
        pane_with_a_status_line(),
        screen_with_an_input_line(),
    ];

    let is_same_prompt = screens.map(|screen| {
        let [with_the_text, before_the_text] = [false, true].map(|is_cursor_first| {
            let mut harness = harness_in(terminal());
            prompt_after_a_read_with_the_cursor_first(&mut harness, screen.clone(), is_cursor_first)
        });
        with_the_text == before_the_text
    });

    assert_eq!(is_same_prompt, [true, true, true]);
}

#[test]
fn look_with_two_blocks_leaves_the_mirror_at_the_bottom_edge() {
    let mut harness = harness_in(terminal());

    let anchor = anchor_after_a_session_read(&mut harness, Some(vec![CURSOR, CURSOR_ON_THE_NEXT_ROW]));

    assert_eq!(anchor, Some(BOTTOM_EDGE));
}

#[test]
fn moved_field_drops_the_cursor_of_an_earlier_frame() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    let moved = ScreenRect {
        left: 100,
        right: 1100,
        ..WINDOW
    };
    harness.shell.caret_look = CaretLook::Now(CaretRead {
        field: Some(moved),
        ..CaretRead::default()
    });

    let anchor = shown_anchor(&mut harness);

    assert_eq!(
        anchor,
        Some(MirrorAnchor {
            frame: ScreenRect { top: 908, ..moved },
            kind: MirrorAnchorKind::FieldBottom,
        })
    );
}

#[test]
fn look_after_the_proof_starts_after_twenty_typed_characters() {
    let looks = [
        looks_after_the_proof("loy the staging ser"),
        looks_after_the_proof("loy the staging serv"),
    ];

    assert_eq!(looks.map(|looks| looks.len()), [0, 1]);
}

/// Types `text`, shows a suggestion, and answers the look at the cursor that the shown suggestion
/// asked for, if any, with `blocks`. Returns the number of looks that it asked for.
fn answer_look_after_typing(harness: &mut Harness, text: &str, blocks: Vec<ScreenRect>) -> usize {
    harness.type_text(text);
    shown_anchor(harness);
    let looks = cursor_looks(harness);
    if let Some(&look) = looks.first() {
        answer_read(harness, look, None, Some(blocks));
    }
    looks.len()
}

fn shown_mirror_anchor(harness: &Harness) -> Option<MirrorAnchor> {
    harness
        .shell
        .ghost_view
        .clone()
        .expect("a shown ghost text")
        .mirror_anchor
}

#[test]
fn ghost_of_the_next_key_moves_from_the_bottom_edge_to_the_cursor_that_blinked_off() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![]));
    harness.type_text("e");
    let anchor_before_the_look = shown_anchor(&mut harness);
    let look = cursor_looks(&mut harness)[0];

    answer_read(&mut harness, look, None, Some(vec![CURSOR]));

    assert_eq!(
        [anchor_before_the_look, shown_mirror_anchor(&harness)],
        [
            Some(BOTTOM_EDGE),
            Some(MirrorAnchor {
                frame: CURSOR,
                kind: MirrorAnchorKind::Cursor,
            })
        ]
    );
}

#[test]
fn look_at_the_next_key_asks_for_no_other_prompt() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![]));
    harness.type_text("e");
    shown_anchor(&mut harness);
    let requests_before_the_look = harness.requests();
    let look = cursor_looks(&mut harness)[0];

    answer_read(&mut harness, look, None, Some(vec![CURSOR]));

    assert_eq!(harness.requests(), requests_before_the_look);
}

#[test]
fn look_at_the_next_key_finds_the_cursor_that_moved_among_marks_of_the_cell_size() {
    let mut harness = harness_in(terminal());
    let marks = [cell(20, 100), cell(20, 140), cell(20, 180)];
    let cursor_after_the_key = cell(CURSOR.left + 9, CURSOR.top);
    let blocks_after_the_key = [marks.as_slice(), &[cursor_after_the_key]].concat();
    anchor_after_a_session_read(&mut harness, Some([marks.as_slice(), &[CURSOR]].concat()));

    answer_look_after_typing(&mut harness, "e", blocks_after_the_key);

    assert_eq!(
        shown_mirror_anchor(&harness),
        Some(MirrorAnchor {
            frame: cursor_after_the_key,
            kind: MirrorAnchorKind::Cursor,
        })
    );
}

#[test]
fn looks_at_the_next_key_stop_after_ten_looks_without_a_cursor() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![]));

    let looks = ["e", "ploy the", "s", "e", "r", "v", "e", "r", "s", "n"]
        .map(|keys| answer_look_after_typing(&mut harness, keys, vec![]));

    assert_eq!(looks, [1, 1, 1, 1, 1, 1, 1, 1, 1, 0]);
}

#[test]
fn look_of_the_next_prompt_after_enter_moves_the_mirror() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.press(Key::Enter);
    harness.take_calls();

    let anchor = anchor_after_a_session_read(&mut harness, Some(vec![CURSOR_ON_THE_NEXT_ROW]));

    assert_eq!(
        anchor,
        Some(MirrorAnchor {
            frame: CURSOR_ON_THE_NEXT_ROW,
            kind: MirrorAnchorKind::Cursor,
        })
    );
}

#[test]
fn look_that_finds_no_block_keeps_the_cursor_of_the_session() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.type_text("eploy the staging server");
    shown_anchor(&mut harness);
    let look = cursor_looks(&mut harness)[0];

    answer_read(&mut harness, look, None, Some(vec![]));

    assert_eq!(
        shown_anchor(&mut harness),
        Some(MirrorAnchor {
            frame: CURSOR,
            kind: MirrorAnchorKind::Kept,
        })
    );
}

#[test]
fn look_without_an_answer_ends_at_the_deadline_so_that_the_next_look_starts() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.type_text("eploy the staging server");
    shown_anchor(&mut harness);
    harness.take_calls();
    shown_anchor(&mut harness);
    let looks_while_waiting = cursor_looks(&mut harness).len();
    harness.run_out_screen_read_deadline();

    shown_anchor(&mut harness);

    assert_eq!([looks_while_waiting, cursor_looks(&mut harness).len()], [0, 1]);
}

#[test]
fn look_moves_the_mirror_below_the_new_row_of_the_cursor() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.type_text("eploy the staging server");
    shown_anchor(&mut harness);
    let look = cursor_looks(&mut harness)[0];

    answer_read(&mut harness, look, None, Some(vec![CURSOR_ON_THE_NEXT_ROW]));

    assert_eq!(
        harness
            .shell
            .ghost_view
            .clone()
            .expect("a shown ghost text")
            .mirror_anchor,
        Some(MirrorAnchor {
            frame: CURSOR_ON_THE_NEXT_ROW,
            kind: MirrorAnchorKind::Cursor,
        })
    );
}

#[test]
fn look_on_the_same_row_keeps_the_mirror_in_place() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.type_text("eploy the staging server");
    shown_anchor(&mut harness);
    let look = cursor_looks(&mut harness)[0];
    let further_on_the_row = ScreenRect {
        left: CURSOR.left + 216,
        right: CURSOR.right + 216,
        ..CURSOR
    };

    answer_read(&mut harness, look, None, Some(vec![further_on_the_row]));

    assert_eq!(
        shown_anchor(&mut harness),
        Some(MirrorAnchor {
            frame: CURSOR,
            kind: MirrorAnchorKind::Cursor,
        })
    );
}

#[test]
fn new_session_drops_the_cursor_of_the_session_before() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.shell.focus_change = FocusChange::Changed;

    let anchor = anchor_after_a_session_read(&mut harness, None);

    assert_eq!(anchor, Some(BOTTOM_EDGE));
}

#[test]
fn found_cursor_keeps_only_the_screen_lines_of_its_pane() {
    let prompts = [None, Some(vec![CURSOR])].map(|blocks| {
        let mut harness = harness_in(terminal());
        prompt_after_a_session_read(&mut harness, window_with_panes(), blocks)
    });

    let shown = prompts.map(|prompt| [SIDEBAR_LINE, PANE_LINE, PANEL_LINE].map(|line| prompt.contains(line)));

    assert_eq!(shown, [[true, true, true], [false, true, false]]);
}

#[test]
fn found_cursor_puts_the_lines_under_its_row_below_the_field() {
    let prompts = [None, Some(vec![CURSOR])].map(|blocks| {
        let mut harness = harness_in(terminal());
        prompt_after_a_session_read(&mut harness, pane_with_a_status_line(), blocks)
    });

    let below =
        prompts.map(|prompt| prompt.contains(&format!("Below the field on my screen:\n{STATUS_LINE}")));

    assert_eq!(below, [false, true]);
}

/// The lines of [`pane_with_a_status_line`] with the words "ask Owen to" on the input line before
/// [`CURSOR`].
fn screen_with_an_input_line() -> ScreenText {
    let input_line = ScreenLine {
        text: "❯ ask Owen to".to_owned(),
        frame: ScreenRect {
            left: 150,
            top: 715,
            right: CURSOR.left - 9,
            bottom: 730,
        },
        confidence: Confidence::CERTAIN,
    };
    let mut screen = pane_with_a_status_line();
    screen.lines.retain(|line| line.text != INPUT_MARK);
    screen.lines.push(input_line);
    screen
}

#[test]
fn session_read_starts_the_typed_text_with_the_text_before_the_cursor() {
    let mut harness = harness_in(terminal());

    let prompt = prompt_after_a_session_read(&mut harness, screen_with_an_input_line(), Some(vec![CURSOR]));

    assert!(prompt.ends_with("ask Owen to D"), "{prompt}");
}

#[test]
fn later_look_without_a_caret_shows_the_mirror_at_the_bottom_edge() {
    let mut harness = harness_in(terminal());
    harness.shell.caret_look = CaretLook::Later;
    harness.press(Key::Char('D'));
    harness.answer(completed("eploy the staging server"));
    harness.settle_caret();

    harness.answer_caret(&CaretRead {
        field: Some(WINDOW),
        ..CaretRead::default()
    });

    let anchor = harness
        .shell
        .ghost_view
        .clone()
        .expect("a shown ghost text")
        .mirror_anchor;
    assert_eq!(anchor, Some(BOTTOM_EDGE));
}

/// Answers the read of the screen at the settle of the input, before a session, with `text` and a
/// look that found `blocks`. Then it answers the preparation of the prompt that the read starts.
fn answer_read_at_the_focus(harness: &mut Harness, text: ScreenText, blocks: Vec<ScreenRect>) {
    harness.settle_input();
    let (read, _) = screen_reads(harness)
        .pop()
        .expect("the settle of the input reads the field");
    answer_read(harness, read, Some(text), Some(blocks));
    harness.answer(completed(""));
}

/// A harness in a terminal whose desktop has a clock, so that the app notes the focused app.
fn harness_with_a_clock() -> Harness {
    let mut harness = harness_in(terminal());
    harness.shell.now = Some(Timestamp(1_795_100_400));
    harness
}

#[test]
fn cell_of_an_earlier_session_finds_the_cursor_among_marks() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.press(Key::Enter);
    harness.take_calls();

    let anchor = anchor_after_a_session_read(&mut harness, Some(with_marks(CURSOR_ON_THE_NEXT_ROW)));

    assert_eq!(
        anchor,
        Some(MirrorAnchor {
            frame: CURSOR_ON_THE_NEXT_ROW,
            kind: MirrorAnchorKind::Cursor,
        })
    );
}

#[test]
fn cell_of_another_app_leaves_the_mirror_at_the_bottom_edge() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.shell.surroundings.app_id = Some("com.mitchellh.ghostty".to_owned());
    harness.shell.focus_change = FocusChange::Changed;
    harness.take_calls();

    let anchor = anchor_after_a_session_read(&mut harness, Some(with_marks(CURSOR)));

    assert_eq!(anchor, Some(BOTTOM_EDGE));
}

#[test]
fn look_at_the_focus_gives_the_cell_to_the_first_look_of_the_session() {
    let mut harness = harness_with_a_clock();
    answer_read_at_the_focus(&mut harness, ScreenText::default(), vec![CURSOR]);

    let anchor = anchor_after_a_session_read(&mut harness, Some(with_marks(CURSOR)));

    assert_eq!(
        anchor,
        Some(MirrorAnchor {
            frame: CURSOR,
            kind: MirrorAnchorKind::Cursor,
        })
    );
}

#[test]
fn cursor_among_marks_keeps_only_the_screen_lines_of_its_pane() {
    let mut harness = harness_in(terminal());
    anchor_after_a_session_read(&mut harness, Some(vec![CURSOR]));
    harness.press(Key::Enter);
    harness.take_calls();

    let prompt = prompt_after_a_session_read(&mut harness, window_with_panes(), Some(with_marks(CURSOR)));

    let shown = [SIDEBAR_LINE, PANE_LINE, PANEL_LINE].map(|line| prompt.contains(line));
    assert_eq!(shown, [false, true, false]);
}

#[test]
fn look_at_the_focus_with_marks_keeps_only_the_screen_lines_of_the_pane() {
    let mut harness = harness_with_a_clock();
    answer_read_at_the_focus(&mut harness, ScreenText::default(), vec![CURSOR]);
    answer_read_at_the_focus(&mut harness, window_with_panes(), with_marks(CURSOR));

    harness.press(Key::Char('D'));

    let prompt = match harness.last_request() {
        Some(InferenceRequest::Complete { prompt, .. }) => prompt.0,
        request => panic!("the key asks for a completion: {request:?}"),
    };
    let shown = [SIDEBAR_LINE, PANE_LINE, PANEL_LINE].map(|line| prompt.contains(line));
    assert_eq!(shown, [false, true, false]);
}
