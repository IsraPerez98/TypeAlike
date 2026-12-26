//! Tests of the wait before the reads of a user who clicks around without a key. The settle timers
//! run out on a clock that the test moves.

use std::time::Duration;

use super::harness::{Call, Harness, completed};
use crate::app::{BROWSING_SETTLE_DELAY, INPUT_SETTLE_DELAY};
use crate::controller::{Delivery, FocusChange, Ghost, SCROLL_SETTLE_DELAY, Timer};
use crate::desktop::{Confidence, FieldText, ScreenLine, ScreenRead, ScreenRect, ScreenText, Timestamp};
use crate::inference::{InferenceRequest, TokenCount};
use crate::key::Key;
use crate::log_facts::{LogFact, ScreenWait, ScreenWaitEnd};
use crate::settings::Settings;
use crate::suggestion_log::SuggestionLog;

const MAIL_APP: &str = "com.apple.mail";
const NOTES_APP: &str = "com.apple.Notes";
const SECOND: Duration = Duration::from_secs(1);
const START: Timestamp = Timestamp(1_793_890_800);

/// The timers that a desk runs on its clock.
const SETTLE_TIMERS: [Timer; 2] = [Timer::InputSettle, Timer::ScrollSettle];

/// A harness with a clock, whose shell answers each read of the screen at once.
struct Desk {
    harness: Harness,
    now: Duration,
    due: Vec<(Duration, Timer)>,
    /// The time of each read of the screen.
    reads: Vec<Duration>,
    /// The apps whose window a session in another app read.
    window_reads: Vec<String>,
}

impl Desk {
    /// A desk with the focus in an empty text field of Mail.
    fn in_mail() -> Self {
        Self::in_mail_with(SuggestionLog::Off)
    }

    /// A desk with the focus in an empty text field of Mail, in a run with `suggestion_log`.
    fn in_mail_with(suggestion_log: SuggestionLog) -> Self {
        let mut harness = Harness::with_suggestion_log(Settings::default(), suggestion_log);
        harness.focus_text_field_of(MAIL_APP, "Mail");
        harness.shell.now = Some(START);
        Self {
            harness,
            now: Duration::ZERO,
            due: Vec::new(),
            reads: Vec::new(),
            window_reads: Vec::new(),
        }
    }

    /// A desk in Mail after `count` clicks one second apart, `rest` after the last one.
    fn after_clicks(count: usize, rest: Duration) -> Self {
        let mut desk = Self::in_mail();
        desk.click_apart(count, rest);
        desk
    }

    fn click_apart(&mut self, count: usize, rest: Duration) {
        for _ in 1..count {
            self.click();
            self.pass(SECOND);
        }
        self.click();
        self.pass(rest);
    }

    fn click(&mut self) {
        self.harness.controller.on_input(&mut self.harness.shell);
        self.harness.controller.on_context_lost(&mut self.harness.shell);
        self.follow_calls();
    }

    fn press(&mut self, key: Key) {
        self.harness.controller.on_input(&mut self.harness.shell);
        self.harness.press(key);
        self.follow_calls();
    }

    /// Repeats `key`, as the OS does while the user holds it.
    fn repeat(&mut self, key: Key) {
        self.harness.controller.on_input(&mut self.harness.shell);
        self.harness.repeat(key);
        self.follow_calls();
    }

    fn scroll(&mut self) {
        self.harness.scroll();
        self.follow_calls();
    }

    /// Moves to an empty text field of another app, as the app switcher does.
    fn move_to(&mut self, app_id: &str, app_name: &str) {
        self.harness.focus_text_field_of(app_id, app_name);
        self.harness.shell.focus_change = FocusChange::Changed;
        self.harness.controller.on_input(&mut self.harness.shell);
        self.follow_calls();
    }

    /// Moves the clock by `time`, and runs out each settle timer that ends in it.
    fn pass(&mut self, time: Duration) {
        let end = self.now + time;
        while let Some(index) = self.next_due(end) {
            let (at, timer) = self.due.remove(index);
            self.now = at;
            self.harness.controller.on_timer(timer, &mut self.harness.shell);
            self.follow_calls();
        }
        self.now = end;
    }

    fn next_due(&self, end: Duration) -> Option<usize> {
        self.due
            .iter()
            .enumerate()
            .filter(|(_, (at, _))| *at <= end)
            .min_by_key(|(_, (at, _))| *at)
            .map(|(index, _)| index)
    }

    /// Keeps the settle timers of the calls of the controller, and answers its reads of the screen.
    fn follow_calls(&mut self) {
        let mut calls = self.harness.take_calls();
        while !calls.is_empty() {
            for call in calls {
                match call {
                    Call::StartTimer(timer, delay) if SETTLE_TIMERS.contains(&timer) => {
                        self.due.retain(|(_, running)| *running != timer);
                        self.due.push((self.now + delay, timer));
                    }
                    Call::ReadScreen(read, _) => {
                        self.reads.push(self.now);
                        let answer = Delivery::Screen(ScreenRead {
                            id: read,
                            text: Some(screen()),
                            cursor: None,
                        });
                        self.harness
                            .controller
                            .on_delivery(answer, &mut self.harness.shell);
                    }
                    Call::StopTimer(timer) => self.due.retain(|(_, running)| *running != timer),
                    Call::ReadAppWindow(_, window) => self.window_reads.push(window.app_id),
                    _ => {}
                }
            }
            calls = self.harness.take_calls();
        }
    }

    fn preparations(&self) -> usize {
        self.harness
            .requests()
            .iter()
            .filter(|request| {
                matches!(
                    request,
                    InferenceRequest::Complete {
                        max_tokens: TokenCount(0),
                        ..
                    }
                )
            })
            .count()
    }

    /// Answers each request in its order: the newest with `text`, and the older ones without text.
    fn answer_requests(&mut self, text: &str) {
        for _ in 1..self.harness.requests().len() {
            self.harness.answer(completed(""));
        }
        self.harness.answer(completed(text));
    }

    fn last_prompt(&self) -> String {
        match self.harness.last_request() {
            Some(InferenceRequest::Complete { prompt, .. }) => prompt.0,
            other => panic!("the controller asked for no prompt: {other:?}"),
        }
    }
}

const MESSAGE: &str = "Can you bring the two banners to Harbor Hall on Friday?";

fn screen() -> ScreenText {
    ScreenText {
        lines: vec![ScreenLine {
            text: MESSAGE.to_owned(),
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

#[test]
fn first_two_clicks_read_the_screen_and_prepare_when_the_input_settles() {
    let desk = Desk::after_clicks(2, SECOND);

    assert_eq!(
        (desk.reads.clone(), desk.preparations()),
        (vec![INPUT_SETTLE_DELAY, SECOND + INPUT_SETTLE_DELAY], 2)
    );
}

#[test]
fn third_click_without_a_key_waits_longer_before_the_read_and_the_preparation() {
    let settled = INPUT_SETTLE_DELAY + BROWSING_SETTLE_DELAY;
    let mut desk = Desk::after_clicks(3, SECOND);
    let before = (desk.reads.len(), desk.preparations());

    desk.pass(SECOND);

    assert_eq!(
        (before, (desk.reads.len(), desk.preparations()), desk.reads.last()),
        ((2, 2), (3, 3), Some(&(SECOND * 2 + settled)))
    );
}

#[test]
fn clicks_one_second_apart_read_the_screen_only_after_the_last_one() {
    let desk = Desk::after_clicks(8, SECOND * 5);

    assert_eq!(
        (desk.reads.clone(), desk.preparations()),
        (
            vec![
                INPUT_SETTLE_DELAY,
                SECOND + INPUT_SETTLE_DELAY,
                SECOND * 7 + INPUT_SETTLE_DELAY + BROWSING_SETTLE_DELAY
            ],
            3
        )
    );
}

#[test]
fn read_after_the_wait_does_not_end_the_wait_of_the_next_click() {
    let mut desk = Desk::after_clicks(3, SECOND * 3);
    desk.click();

    desk.pass(SECOND);

    assert_eq!(desk.reads.len(), 3);
}

#[test]
fn first_key_during_the_wait_reads_the_screen_at_once() {
    let mut desk = Desk::after_clicks(3, SECOND);

    desk.press(Key::Char('H'));

    assert_eq!(desk.reads.last(), Some(&(SECOND * 3)));
}

#[test]
fn first_key_during_the_wait_asks_for_a_suggestion_with_the_new_screen_text() {
    let mut desk = Desk::after_clicks(3, SECOND);
    desk.press(Key::Char('H'));

    desk.harness.give_turns_after_key();

    let prompt = desk.last_prompt();
    assert!(prompt.contains(MESSAGE), "{prompt}");
}

#[test]
fn first_key_during_the_wait_continues_the_last_prepared_prompt_up_to_its_screen_text() {
    let mut desk = Desk::after_clicks(3, SECOND);
    let prepared = desk.last_prompt();

    desk.harness.press(Key::Char('H'));
    desk.harness.give_turns_after_key();

    let at_key = desk.last_prompt();
    let screen_part = prepared.find("Above the field on my screen:");
    let shared = prepared
        .bytes()
        .zip(at_key.bytes())
        .take_while(|(left, right)| left == right)
        .count();
    assert_eq!(Some(shared), screen_part, "{prepared}\n---\n{at_key}");
}

#[test]
fn key_ends_the_wait_of_the_next_clicks() {
    let mut desk = Desk::after_clicks(3, SECOND);
    desk.press(Key::Char('H'));
    desk.pass(SECOND);
    let reads = desk.reads.len();

    desk.click();
    desk.pass(INPUT_SETTLE_DELAY);

    assert_eq!(desk.reads.len(), reads + 1);
}

#[test]
fn each_kind_of_key_ends_the_wait_of_the_next_click() {
    let reads_after_a_click = [Key::Enter, Key::Backspace, Key::Other].map(|key| {
        let mut desk = Desk::after_clicks(3, SECOND);
        desk.press(key);
        desk.pass(INPUT_SETTLE_DELAY);
        let reads = desk.reads.len();
        desk.click();
        desk.pass(INPUT_SETTLE_DELAY);
        desk.reads.len() - reads
    });

    assert_eq!(reads_after_a_click, [1; 3]);
}

#[test]
fn held_key_during_the_wait_reads_the_screen_once() {
    let mut desk = Desk::after_clicks(3, SECOND);
    let reads = desk.reads.len();
    desk.press(Key::Backspace);
    desk.repeat(Key::Backspace);
    desk.repeat(Key::Backspace);

    desk.pass(SECOND * 3);

    assert_eq!(desk.reads.len(), reads + 1);
}

#[test]
fn field_without_a_wait_in_another_app_reads_when_the_input_settles() {
    let mut desk = Desk::after_clicks(3, SECOND);

    desk.move_to(NOTES_APP, "Notes");
    desk.pass(INPUT_SETTLE_DELAY);

    assert_eq!(desk.reads.last(), Some(&(SECOND * 3 + INPUT_SETTLE_DELAY)));
}

#[test]
fn app_between_two_clicks_ends_the_wait_also_without_a_text_field() {
    let mut desk = Desk::after_clicks(2, SECOND);
    desk.move_to(NOTES_APP, "Notes");
    desk.harness.shell.surroundings.field_text = None;
    desk.pass(SECOND);
    desk.move_to(MAIL_APP, "Mail");
    let reads = desk.reads.len();

    desk.pass(INPUT_SETTLE_DELAY);

    assert_eq!(desk.reads.len(), reads + 1);
}

#[test]
fn app_that_the_user_leaves_during_the_wait_gets_a_read_of_its_window() {
    let leave_after = |rest| {
        let mut desk = Desk::after_clicks(3, rest);
        desk.move_to(NOTES_APP, "Notes");
        desk.pass(INPUT_SETTLE_DELAY);
        desk.window_reads
    };

    let window_reads = [SECOND, SECOND * 2].map(leave_after);

    assert_eq!(window_reads, [vec![MAIL_APP.to_owned()], vec![]]);
}

#[test]
fn app_that_the_user_leaves_after_a_key_during_the_wait_gets_no_read_of_its_window() {
    let mut desk = Desk::after_clicks(3, SECOND);
    desk.press(Key::Char('H'));

    desk.move_to(NOTES_APP, "Notes");
    desk.pass(INPUT_SETTLE_DELAY);

    assert_eq!(desk.window_reads, Vec::<String>::new());
}

#[test]
fn scroll_during_the_wait_starts_the_wait_again() {
    let mut desk = Desk::in_mail();
    desk.harness.focus_text_field_of(NOTES_APP, "Notes");
    desk.click_apart(3, SECOND);
    let reads = desk.reads.len();
    desk.scroll();
    desk.pass(SECOND);
    let reads_before = desk.reads.len();

    desk.pass(SECOND);

    assert_eq!([reads_before, desk.reads.len()], [reads, reads + 1]);
}

#[test]
fn stop_of_a_scroll_in_an_email_app_during_the_wait_does_the_read_that_waits() {
    let mut desk = Desk::after_clicks(3, SECOND);
    let (reads, preparations) = (desk.reads.len(), desk.preparations());
    desk.scroll();
    desk.pass(SCROLL_SETTLE_DELAY);
    let at_stop = (desk.reads.len(), desk.preparations());

    desk.pass(SECOND * 3);

    assert_eq!(
        [at_stop, (desk.reads.len(), desk.preparations())],
        [(reads + 1, preparations + 1); 2]
    );
}

#[test]
fn settled_input_with_a_shown_suggestion_keeps_the_suggestion_and_starts_no_wait() {
    let mut desk = Desk::after_clicks(3, SECOND);
    desk.press(Key::Char('H'));
    desk.harness.give_turns_after_key();
    desk.answer_requests("ello Ana");
    desk.harness.settle_caret();
    desk.harness.shell.surroundings.field_text = Some(FieldText {
        before_caret: "H".to_owned(),
        after_caret: String::new(),
    });
    desk.follow_calls();

    desk.pass(INPUT_SETTLE_DELAY);

    let ghost = desk
        .harness
        .shell
        .ghost_view
        .as_ref()
        .map(|view| view.ghost.clone());
    assert_eq!(
        (ghost, desk.due),
        (Some(Ghost::Text("ello Ana".to_owned())), Vec::new())
    );
}

#[test]
fn click_outside_each_text_field_starts_no_wait() {
    let mut desk = Desk::after_clicks(3, SECOND);
    desk.harness.shell.surroundings.field_text = None;
    desk.click();

    desk.pass(INPUT_SETTLE_DELAY);

    assert_eq!((desk.reads.len(), desk.due), (2, Vec::new()));
}

#[test]
fn input_that_moves_no_caret_during_the_wait_starts_the_wait_again() {
    let mut desk = Desk::after_clicks(3, SECOND);
    let reads = desk.reads.len();
    desk.harness.controller.on_input(&mut desk.harness.shell);
    desk.follow_calls();
    desk.pass(BROWSING_SETTLE_DELAY);
    let reads_before = desk.reads.len();

    desk.pass(INPUT_SETTLE_DELAY);

    assert_eq!([reads_before, desk.reads.len()], [reads, reads + 1]);
}

#[test]
fn settles_during_a_session_read_the_screen_without_a_wait() {
    let mut desk = Desk::in_mail();
    desk.harness.focus_text_field_of(NOTES_APP, "Notes");
    desk.press(Key::Char('H'));
    for _ in 0..4 {
        desk.harness.scroll();
        desk.harness.controller.on_input(&mut desk.harness.shell);
        desk.follow_calls();
        desk.pass(INPUT_SETTLE_DELAY);
    }

    let settles = [1, 2, 3, 4].map(|count| INPUT_SETTLE_DELAY * count);
    assert_eq!(desk.reads[1..], settles);
}

/// A desk in Mail with a suggestion log, where the read of the third click waits.
fn waiting_desk() -> Desk {
    let mut desk = Desk::in_mail_with(SuggestionLog::On);
    desk.click_apart(3, INPUT_SETTLE_DELAY);
    desk
}

/// The starts and the ends of the waits of the reads that the shell got.
fn waits_of(desk: &Desk) -> Vec<ScreenWait> {
    desk.harness
        .shell
        .log_facts
        .iter()
        .filter_map(|(fact, _)| match fact {
            LogFact::ScreenWait(wait) => Some(*wait),
            _ => None,
        })
        .collect()
}

/// What the user does during the wait, and the end of the wait that it gives.
type WaitCase = (fn(&mut Desk), ScreenWaitEnd);

#[test]
fn suggestion_log_tells_what_ended_the_wait_of_a_read() {
    let actions: [WaitCase; 8] = [
        (|desk| desk.pass(BROWSING_SETTLE_DELAY), ScreenWaitEnd::Read),
        (|desk| desk.press(Key::Char('S')), ScreenWaitEnd::Key),
        (|desk| desk.press(Key::Backspace), ScreenWaitEnd::Key),
        (
            |desk| {
                desk.press(Key::Other);
                desk.move_to(NOTES_APP, "Notes");
                desk.pass(INPUT_SETTLE_DELAY);
            },
            ScreenWaitEnd::FocusChange,
        ),
        (Desk::click, ScreenWaitEnd::ContextLost),
        (
            |desk| {
                desk.scroll();
                desk.pass(SCROLL_SETTLE_DELAY);
            },
            ScreenWaitEnd::Scroll,
        ),
        (
            |desk| {
                desk.move_to(NOTES_APP, "Notes");
                desk.pass(INPUT_SETTLE_DELAY);
            },
            ScreenWaitEnd::FocusChange,
        ),
        (
            |desk| {
                desk.harness.shell.surroundings.field_text = None;
                desk.pass(BROWSING_SETTLE_DELAY);
            },
            ScreenWaitEnd::NoRead,
        ),
    ];

    let waits = actions.map(|(act, _)| {
        let mut desk = waiting_desk();
        act(&mut desk);
        waits_of(&desk)
    });

    assert_eq!(
        waits,
        actions.map(|(_, end)| vec![ScreenWait::Started, ScreenWait::Ended(end)])
    );
}

#[test]
fn release_of_a_key_ends_the_wait_and_the_next_settle_starts_a_new_one() {
    let mut desk = waiting_desk();

    desk.harness.controller.on_input(&mut desk.harness.shell);
    desk.follow_calls();
    desk.pass(INPUT_SETTLE_DELAY);

    assert_eq!(
        waits_of(&desk),
        [
            ScreenWait::Started,
            ScreenWait::Ended(ScreenWaitEnd::OtherInput),
            ScreenWait::Started
        ]
    );
}

#[test]
fn key_that_types_no_text_is_another_input_at_the_end_of_a_wait() {
    let keys = [Key::Other, Key::Enter, Key::Escape, Key::Tab, Key::Char('\u{1}')];

    let ends = keys.map(|key| {
        let mut desk = waiting_desk();
        desk.press(key);
        desk.pass(INPUT_SETTLE_DELAY);
        waits_of(&desk).get(1).copied()
    });

    assert_eq!(ends, [Some(ScreenWait::Ended(ScreenWaitEnd::OtherInput)); 5]);
}

#[test]
fn run_without_a_suggestion_log_gives_no_fact_of_a_wait() {
    let mut desk = Desk::after_clicks(3, INPUT_SETTLE_DELAY);

    desk.press(Key::Char('S'));

    assert_eq!(waits_of(&desk), []);
}
