//! Tests that the facts for the suggestion log change nothing that TypeAlike does.

use super::harness::{Call, Harness, completed, fixed};
use crate::controller::Delivery;
use crate::desktop::{Confidence, ScreenLine, ScreenRead, ScreenRect, ScreenText};
use crate::inference::{InferenceError, InferenceEvent};
use crate::key::Key;
use crate::log_facts::LogFact;
use crate::settings::{Settings, WriterName, WriterNotes};
use crate::suggestion_log::SuggestionLog;

/// A run of TypeAlike with a user who writes an email.
struct Script {
    harness: Harness,
    answered_requests: usize,
}

impl Script {
    fn new(suggestion_log: SuggestionLog) -> Self {
        let settings = Settings {
            writer_name: WriterName("Sara Novak".to_owned()),
            writer_notes: WriterNotes("I run a small book shop.".to_owned()),
            ..Settings::default()
        };
        let mut harness = Harness::with_suggestion_log(settings, suggestion_log);
        harness.focus_text_field_of("com.apple.mail", "Mail");
        Self {
            harness,
            answered_requests: 0,
        }
    }

    /// Ends each older request without a text, and gives `event` as the answer to the newest one.
    fn answer(&mut self, event: InferenceEvent) {
        let requests = self.harness.requests().len();
        for _ in self.answered_requests + 1..requests {
            self.harness
                .answer(InferenceEvent::Completed(Err(InferenceError::Superseded)));
        }
        self.harness.answer(event);
        self.harness.settle_caret();
        self.answered_requests = requests;
    }

    /// Gives the answer to the newest read of the screen, with `texts` above the field.
    fn answer_screen_read(&mut self, texts: &[&str]) {
        let id = self
            .harness
            .shell
            .calls
            .iter()
            .rev()
            .find_map(|call| match call {
                Call::ReadScreen(id, _) => Some(id.to_owned()),
                _ => None,
            })
            .expect("the controller read the screen");
        let lines = texts
            .iter()
            .zip(0..)
            .map(|(text, row)| ScreenLine {
                text: (*text).to_owned(),
                confidence: Confidence::CERTAIN,
                frame: ScreenRect {
                    left: 0,
                    top: row * 20,
                    right: 500,
                    bottom: row * 20 + 18,
                },
            })
            .collect();
        let text = ScreenText {
            lines,
            caret: None,
            field: ScreenRect {
                left: 0,
                top: 200,
                right: 500,
                bottom: 240,
            },
        };
        let read = ScreenRead {
            id,
            text: Some(text),
            cursor: None,
        };
        self.harness
            .controller
            .on_delivery(Delivery::Screen(read), &mut self.harness.shell);
    }

    /// Clicks in the field three times, so that the read of the last click waits, and then types.
    fn click_around(&mut self) {
        for _ in 0..3 {
            self.harness.controller.on_input(&mut self.harness.shell);
            self.harness.controller.on_context_lost(&mut self.harness.shell);
            self.harness.settle_input();
        }
        self.harness.press(Key::Char('A'));
    }

    fn write_an_email(&mut self) {
        self.harness.settle_input();
        self.answer_screen_read(&["Dinner at 7?"]);
        self.harness.press(Key::Char('B'));
        self.answer_screen_read(&["Dinner at 7?", "Bring the cake, please."]);
        self.answer(completed("est regards"));
        self.harness.type_text("es");
        self.harness.press(Key::Tab);
        self.harness.press(Key::Backspace);
        self.harness.type_text("x and");
        self.answer(fixed("and", "end", " of it"));
        self.harness.press(Key::Tab);
        self.harness.settle_input();
        self.harness.press(Key::Enter);
        self.harness.type_text("My name is");
        self.harness.settle_input();
        self.answer_screen_read(&["Bring the cake, please.", "ok"]);
        self.answer(completed(" Sara Novak. Bring the cake, please."));
        self.harness.type_text(" Sam");
        self.answer(completed("uel"));
        self.harness.run_out_idle_timeout();
    }
}

/// The number of the facts of the prefaces, of the copies, of the waits and of the outcomes that the
/// shell of `harness` got.
fn fact_counts(harness: &Harness) -> [usize; 4] {
    let is_counted: [fn(&LogFact) -> bool; 4] = [
        |fact| matches!(fact, LogFact::NewPreface(_)),
        |fact| matches!(fact, LogFact::SuggestionCopy(_)),
        |fact| matches!(fact, LogFact::ScreenWait(_)),
        |fact| matches!(fact, LogFact::SuggestionOutcome(_)),
    ];
    is_counted.map(|is_counted| {
        harness
            .shell
            .log_facts
            .iter()
            .filter(|(fact, _)| is_counted(fact))
            .count()
    })
}

#[test]
fn suggestion_log_changes_no_request_and_no_call() {
    let [mut logging, mut silent] = [SuggestionLog::On, SuggestionLog::Off].map(|suggestion_log| {
        let mut script = Script::new(suggestion_log);
        script.write_an_email();
        script.click_around();
        script.harness
    });

    assert_eq!(
        (logging.requests(), logging.take_calls()),
        (silent.requests(), silent.take_calls())
    );
    assert_eq!(
        (fact_counts(&logging), silent.shell.log_facts.len()),
        ([5, 1, 2, 3], 0)
    );
}
