//! Tests of a terminal that does not show the typed characters, as at the prompt for a password:
//! nothing of them goes to the model, to the earlier writing or to the suggestion log.

use super::harness::{Call, Harness, completed};
use crate::controller::{CaretLook, CaretRead, Delivery};
use crate::desktop::{
    Confidence, CursorLook, OcrAvailability, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenSource,
    ScreenText, Surroundings, Timestamp,
};
use crate::inference::{InferenceError, InferenceEvent};
use crate::key::Key;
use crate::settings::{HistoryScope, KeptTexts, PersonalizationSettings, Settings};
use crate::suggestion_log::SuggestionLog;
use crate::test_support::history_app;

const APP: &str = "com.example.shellbox";
const WINDOW: ScreenRect = rect(0, 30, 1500, 900);
/// The width of a cell of the terminal.
const CELL: i32 = 9;
const LINE_LEFT: i32 = 20;
const PASSWORD_LINE: &str = "Password for harbor:";
const COMMAND_LINE: &str = "$";
/// A made-up secret of several words, which the earlier writing would keep as a normal text.
const SECRET: &str = "quokka lantern 47";
const COMMAND: &str = "git status in the harbor folder";

const fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

/// How the terminal shows its cursor and the typed characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Echo {
    /// Each typed character shows, and the block cursor moves with it.
    Shown,
    /// As [`Echo::Shown`], but each capture is before the key that starts it shows.
    ShownAfterCapture,
    /// The block cursor stays in place.
    Hidden,
    /// The first characters, this number, show only after the next one.
    LateBy(usize),
    /// Each typed character shows, and the cursor is a bar, which no look finds.
    ShownWithBar,
}

impl Echo {
    fn shown_chars(self, typed: usize) -> usize {
        match self {
            Self::Hidden => 0,
            Self::LateBy(late) if typed <= late => 0,
            Self::ShownAfterCapture => typed.saturating_sub(1),
            Self::Shown | Self::ShownWithBar | Self::LateBy(_) => typed,
        }
    }
}

/// A terminal with the input line `line`, and how it shows the typed characters.
struct Terminal {
    harness: Harness,
    line: &'static str,
    echo: Echo,
    typed: String,
    /// The number of the typed character at each look or read of the pixels.
    captures: Vec<usize>,
    /// The number of the typed character at each request.
    requests: Vec<usize>,
    answered_requests: usize,
}

impl Terminal {
    fn new(line: &'static str, echo: Echo) -> Self {
        let settings = Settings {
            personalization: PersonalizationSettings {
                apps: vec![history_app(APP, "Shellbox", HistoryScope::AllApps)],
                kept_texts: KeptTexts::All,
                ..PersonalizationSettings::default()
            },
            ..Settings::default()
        };
        let mut harness = Harness::with_suggestion_log(settings, SuggestionLog::On);
        harness.shell.surroundings = Surroundings {
            app_id: Some(APP.to_owned()),
            app_name: Some("Shellbox".to_owned()),
            has_unreadable_text: true,
            shows_text_only_on_screen: true,
            ..Surroundings::default()
        };
        harness.shell.caret_look = CaretLook::Now(CaretRead {
            field: Some(WINDOW),
            ..CaretRead::default()
        });
        harness.shell.ocr = OcrAvailability::Ready;
        harness.shell.now = Some(Timestamp(1_795_100_400));
        Self {
            harness,
            line,
            echo,
            typed: String::new(),
            captures: Vec::new(),
            requests: Vec::new(),
            answered_requests: 0,
        }
    }

    /// Types `text`. The terminal answers each look and each read of the screen before the next
    /// key, and the model answers each request.
    fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            let requests_before = self.harness.requests().len();
            self.harness.press(Key::Char(character));
            self.typed.push(character);
            self.settle();
            let requests = self.harness.requests().len() - requests_before;
            let key = self.typed.chars().count();
            self.requests.extend(std::iter::repeat_n(key, requests));
        }
    }

    /// Answers the reads and the requests until none waits. The model answers an older request as
    /// superseded.
    fn settle(&mut self) {
        loop {
            let reads = self.started_reads();
            for (read, source) in &reads {
                self.captures.push(self.typed.chars().count());
                self.answer_read(*read, *source);
            }
            let requests = self.harness.requests().len();
            let is_new = requests > self.answered_requests;
            if is_new {
                for _ in self.answered_requests + 1..requests {
                    self.harness
                        .answer(InferenceEvent::Completed(Err(InferenceError::Superseded)));
                }
                self.answered_requests = requests;
                self.harness.answer(completed(" Yes"));
                self.harness.settle_caret();
            }
            if reads.is_empty() && !is_new {
                return;
            }
        }
    }

    fn started_reads(&mut self) -> Vec<(ScreenReadId, ScreenSource)> {
        self.harness
            .take_calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::ReadScreen(read, source) => Some((read, source)),
                _ => None,
            })
            .collect()
    }

    fn answer_read(&mut self, read: ScreenReadId, source: ScreenSource) {
        let look = self.look();
        let text = (source != ScreenSource::Cursor).then(|| self.screen());
        if text.is_some() {
            let look = look.clone();
            self.harness
                .controller
                .on_delivery(Delivery::CursorLook { read, look }, &mut self.harness.shell);
        }
        self.harness.controller.on_delivery(
            Delivery::Screen(ScreenRead {
                id: read,
                text,
                cursor: Some(look),
            }),
            &mut self.harness.shell,
        );
    }

    /// The typed characters that the terminal shows.
    fn shown(&self) -> String {
        let typed = self.typed.chars().count();
        self.typed.chars().take(self.echo.shown_chars(typed)).collect()
    }

    fn line_text(&self) -> String {
        format!("{} {}", self.line, self.shown())
    }

    fn line_right(&self) -> i32 {
        let chars = i32::try_from(self.line_text().chars().count()).expect("a short line");
        LINE_LEFT + CELL * chars
    }

    fn look(&self) -> CursorLook {
        let right = self.line_right();
        CursorLook {
            field: WINDOW,
            blocks: match self.echo {
                Echo::ShownWithBar => Vec::new(),
                _ => vec![rect(right, 800, right + CELL, 818)],
            },
        }
    }

    fn screen(&self) -> ScreenText {
        let line = |text: &str, top: i32, right: i32| ScreenLine {
            text: text.to_owned(),
            confidence: Confidence::CERTAIN,
            frame: rect(LINE_LEFT, top, right, top + 18),
        };
        let input_line = self.line_text();
        ScreenText {
            lines: vec![
                line("The harbor report lists nineteen boats", 760, 400),
                line(input_line.trim_end(), 800, self.line_right() - CELL),
            ],
            caret: None,
            field: WINDOW,
        }
    }
}

/// Types `text` in a terminal with the input line `line` that shows the typed characters as `echo`
/// tells.
fn typed_in(line: &'static str, echo: Echo, text: &str) -> Terminal {
    let mut terminal = Terminal::new(line, echo);
    terminal.type_text(text);
    terminal
}

/// The keys of [`COMMAND`] that make a request, and the request for the text of the read at the
/// first key. A typed space takes the space of the shown suggestion, so it makes no request.
fn requests_of_the_command() -> Vec<usize> {
    let keys = COMMAND
        .chars()
        .zip(1..)
        .filter(|(character, _)| *character != ' ')
        .map(|(_, key)| key);
    [1].into_iter().chain(keys).collect()
}

/// The texts of the earlier writing after the terminal session ends with Enter.
fn kept_texts(terminal: &mut Terminal) -> Vec<String> {
    terminal.harness.press(Key::Enter);
    terminal.harness.settle_input();
    terminal
        .harness
        .history_saves()
        .pop()
        .unwrap_or_default()
        .into_iter()
        .map(|entry| entry.text)
        .collect()
}

#[test]
fn terminal_that_shows_the_typed_characters_gets_the_same_requests_and_one_more_look() {
    let terminals = [Echo::Shown, Echo::ShownAfterCapture].map(|echo| typed_in(COMMAND_LINE, echo, COMMAND));

    let expected = (requests_of_the_command(), vec![1, 3, 23]);
    assert_eq!(
        terminals.map(|terminal| (terminal.requests, terminal.captures)),
        [expected.clone(), expected]
    );
}

#[test]
fn terminal_with_a_bar_cursor_gets_the_same_requests_and_looks() {
    let terminal = typed_in(COMMAND_LINE, Echo::ShownWithBar, COMMAND);

    assert_eq!(
        (terminal.requests, terminal.captures),
        (requests_of_the_command(), vec![1, 2, 22])
    );
}

#[test]
fn hidden_prompt_gets_no_request_and_no_ghost_after_its_second_look() {
    let terminal = typed_in(COMMAND_LINE, Echo::Hidden, SECRET);

    assert_eq!(
        (terminal.requests, terminal.harness.shell.ghost_view),
        (vec![1, 1, 2, 3], None)
    );
}

#[test]
fn hidden_prompt_gets_four_looks_and_then_one_after_twenty_characters() {
    let terminal = typed_in(COMMAND_LINE, Echo::Hidden, "abcdefghijklmnopqrstuvwxyz0123456789");

    assert_eq!(terminal.captures, [1, 3, 5, 7, 9, 29]);
}

#[test]
fn line_that_asks_for_an_input_gets_no_request_after_its_read_until_a_look_proves_the_echo() {
    let lines = [
        PASSWORD_LINE,
        "Mot de passe :",
        "密码：",
        "Password for harbor: 🔑",
    ];

    let requests = lines.map(|line| {
        [Echo::Hidden, Echo::ShownAfterCapture, Echo::LateBy(2)]
            .map(|echo| typed_in(line, echo, "maple").requests)
    });

    let expected = [vec![1], vec![1, 2, 3, 4, 5], vec![1, 3, 4, 5]];
    assert_eq!(requests, [(); 4].map(|()| expected.clone()));
}

#[test]
fn terminal_that_shows_the_first_characters_late_gets_ghosts_again() {
    let terminal = typed_in(COMMAND_LINE, Echo::LateBy(4), "maples");

    assert_eq!(
        (terminal.requests, terminal.harness.shell.ghost_view.is_some()),
        (vec![1, 1, 2, 3, 5, 6], true)
    );
}

#[test]
fn earlier_writing_keeps_no_text_of_a_hidden_prompt() {
    let kept = [
        (COMMAND_LINE, Echo::Hidden),
        (PASSWORD_LINE, Echo::Hidden),
        (COMMAND_LINE, Echo::Shown),
        (COMMAND_LINE, Echo::ShownWithBar),
    ]
    .map(|(line, echo)| kept_texts(&mut typed_in(line, echo, SECRET)));

    assert_eq!(
        kept,
        [vec![], vec![], vec![SECRET.to_owned()], vec![SECRET.to_owned()]]
    );
}

#[test]
fn settle_at_a_hidden_prompt_asks_for_nothing() {
    let mut terminal = typed_in(COMMAND_LINE, Echo::Hidden, SECRET);
    let requests = terminal.harness.requests().len();

    terminal.harness.settle_input();

    assert_eq!(terminal.harness.requests().len(), requests);
}
