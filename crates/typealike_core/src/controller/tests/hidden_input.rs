//! Tests of a terminal that does not show the typed characters, as at the prompt for a password:
//! nothing of them goes to the model, to the earlier writing or to the suggestion log.

use super::harness::{Call, Harness, completed};
use crate::controller::{CaretLook, CaretRead, Delivery};
use crate::desktop::{
    Confidence, CursorLook, OcrAvailability, ScreenLine, ScreenRead, ScreenReadId, ScreenRect, ScreenSource,
    ScreenText, Surroundings, Timestamp,
};
use crate::inference::{InferenceError, InferenceEvent, InferenceRequest};
use crate::key::Key;
use crate::settings::{HistoryScope, KeptTexts, PersonalizationSettings, Settings};
use crate::suggestion_log::{LoggedText, SuggestionLog};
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

/// A made-up secret whose characters are in no other text of the tests.
const SIGNS: &str = "ʘɮʢʞ ʬɧ";

/// The right edge of `text` in the terminal.
fn right_of(text: &str) -> i32 {
    LINE_LEFT + CELL * i32::try_from(text.chars().count()).expect("a short line")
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
    /// As [`Echo::Hidden`], but the cursor blinked off at the captures of the first characters, this
    /// number.
    HiddenBehindBlink(usize),
    /// As [`Echo::Hidden`], but the cursor blinked off at the captures after the first character, up
    /// to this character.
    HiddenAndBlinksOffUntil(usize),
    /// The first characters, this number, show only after the next one.
    LateBy(usize),
    /// Each typed character shows, and the cursor is a bar, which no look finds.
    ShownWithBar,
    /// No typed character shows, and the cursor is a bar.
    HiddenWithBar,
}

impl Echo {
    fn shown_chars(self, typed: usize) -> usize {
        match self {
            Self::Hidden
            | Self::HiddenBehindBlink(_)
            | Self::HiddenAndBlinksOffUntil(_)
            | Self::HiddenWithBar => 0,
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

    /// Shows the new input line `line`, on which no character is typed yet.
    fn show_line(&mut self, line: &'static str, echo: Echo) {
        self.settle();
        self.line = line;
        self.echo = echo;
        self.typed.clear();
    }

    /// Types `text`, with the Backspace key for each `\u{8}`. The terminal answers each look and each
    /// read of the screen before the next key, and the model answers each request.
    fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            let requests_before = self.harness.requests().len();
            if character == '\u{8}' {
                self.harness.press(Key::Backspace);
                self.typed.pop();
            } else {
                self.harness.press(Key::Char(character));
                self.typed.push(character);
            }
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

    fn look(&self) -> CursorLook {
        let right = right_of(&self.line_text());
        CursorLook {
            field: WINDOW,
            blocks: match self.echo {
                Echo::ShownWithBar | Echo::HiddenWithBar => Vec::new(),
                Echo::HiddenBehindBlink(chars) if self.typed.chars().count() <= chars => Vec::new(),
                Echo::HiddenAndBlinksOffUntil(chars) if (2..=chars).contains(&self.typed.chars().count()) => {
                    Vec::new()
                }
                _ => vec![rect(right, 800, right + CELL, 818)],
            },
        }
    }

    fn screen(&self) -> ScreenText {
        let line = |text: &str, top: i32| ScreenLine {
            text: text.to_owned(),
            confidence: Confidence::CERTAIN,
            frame: rect(LINE_LEFT, top, right_of(text), top + 18),
        };
        ScreenText {
            lines: vec![
                line("The harbor report lists nineteen boats", 760),
                line(self.line_text().trim_end(), 800),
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

/// The texts that the suggestion log can get of `terminal`: the prompts of its requests, the ends of
/// its suggestions, its facts and the text of its Tabs.
fn logged_texts(terminal: &mut Terminal) -> Vec<String> {
    let prompts = logged_prompts(terminal);
    let calls = terminal.harness.take_calls();
    let ends = calls.iter().filter_map(|call| match call {
        Call::NoGhost(_, ended_by) => Some(format!("{ended_by:?}")),
        _ => None,
    });
    let shell = &terminal.harness.shell;
    let facts = shell.log_facts.iter().map(|fact| format!("{fact:?}"));
    let tabs = shell.logged_tabs.iter().map(|(_, text)| text.clone());
    prompts.into_iter().chain(ends).chain(facts).chain(tabs).collect()
}

/// The text of the field in each prompt of `terminal`, as the suggestion log holds it.
fn logged_prompts(terminal: &Terminal) -> Vec<String> {
    terminal
        .harness
        .requests()
        .iter()
        .filter_map(|request| match request {
            InferenceRequest::Complete {
                prompt, masked_chars, ..
            } => Some(masked_chars.mask_end_of(&prompt.0)),
            _ => None,
        })
        .map(|prompt| prompt.lines().last().unwrap_or_default().to_owned())
        .collect()
}

/// The number of `texts` that hold a character of [`SIGNS`].
fn texts_with_a_sign(texts: &[String]) -> usize {
    let is_sign = |character: char| !character.is_whitespace() && SIGNS.contains(character);
    texts.iter().filter(|text| text.contains(is_sign)).count()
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
fn terminal_with_a_bar_cursor_gets_the_same_requests_and_ten_looks_for_a_block_that_blinked_off() {
    let terminal = typed_in(COMMAND_LINE, Echo::ShownWithBar, COMMAND);

    let looks = (1..=10).chain([30]).collect::<Vec<_>>();
    assert_eq!(
        (terminal.requests, terminal.captures),
        (requests_of_the_command(), looks)
    );
}

#[test]
fn hidden_prompt_whose_cursor_blinked_off_gets_no_request_after_two_looks_that_find_it() {
    let mut terminal = typed_in(COMMAND_LINE, Echo::HiddenBehindBlink(6), SECRET);

    let texts = kept_texts(&mut terminal);
    assert_eq!(
        (terminal.requests, terminal.harness.shell.ghost_view, texts),
        (vec![1, 1, 2, 3, 4, 5, 6, 8, 9], None, Vec::<String>::new())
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
fn hidden_prompt_whose_found_cursor_blinks_off_gets_no_request_after_the_cursor_shows_again() {
    let terminal = typed_in(COMMAND_LINE, Echo::HiddenAndBlinksOffUntil(9), SECRET);

    assert_eq!(
        (terminal.requests, terminal.harness.shell.ghost_view),
        (vec![1, 1, 2, 3, 4, 5, 6, 8, 9, 10], None)
    );
}

#[test]
fn deleted_characters_hide_no_text_that_shows_and_show_no_text_that_is_hidden() {
    let text = "map\u{8}\u{8}ple\u{8}\u{8}\u{8}aple";

    let [shown, with_bar, hidden] = [Echo::Shown, Echo::ShownWithBar, Echo::Hidden]
        .map(|echo| typed_in(COMMAND_LINE, echo, text).requests);

    assert_eq!((shown, hidden), (with_bar, vec![1, 1, 2, 3]));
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

#[test]
fn suggestion_log_gets_no_character_of_a_hidden_prompt_from_its_first_key() {
    let prompts = [
        (COMMAND_LINE, Echo::Hidden),
        (PASSWORD_LINE, Echo::Hidden),
        (COMMAND_LINE, Echo::HiddenBehindBlink(3)),
        (COMMAND_LINE, Echo::HiddenWithBar),
        (PASSWORD_LINE, Echo::HiddenWithBar),
    ];

    let logged = prompts.map(|(line, echo)| {
        let mut terminal = typed_in(line, echo, SIGNS);
        terminal.harness.press(Key::Tab);
        terminal.harness.press(Key::Enter);
        terminal.settle();
        texts_with_a_sign(&logged_texts(&mut terminal))
    });

    assert_eq!(logged, [0; 5]);
}

#[test]
fn suggestion_log_masks_the_prompts_until_a_look_proves_that_the_characters_show() {
    let shown =
        [Echo::Shown, Echo::LateBy(4)].map(|echo| logged_prompts(&typed_in(COMMAND_LINE, echo, "maples")));

    let proven_by_the_second_look = ["•", "•", "••", "•••", "mapl", "maple", "maples"];
    let proven_after_the_hidden_state = ["•", "•", "••", "•••", "maple", "maples"];
    assert_eq!(
        shown,
        [
            proven_by_the_second_look.to_vec(),
            proven_after_the_hidden_state.to_vec()
        ]
    );
}

#[test]
fn suggestion_log_masks_all_prompts_when_no_look_finds_a_cursor() {
    let terminal = typed_in(COMMAND_LINE, Echo::ShownWithBar, "map");

    assert_eq!(logged_prompts(&terminal), ["•", "•", "••", "•••"]);
}

#[test]
fn ghost_text_and_its_tab_are_masked_in_the_suggestion_log_until_the_proof() {
    let logged = ["m", "maple"].map(|text| {
        let mut terminal = typed_in(COMMAND_LINE, Echo::Shown, text);
        let view = terminal.harness.shell.ghost_view.clone();
        terminal.harness.press(Key::Tab);
        (
            view.map(|view| view.logged_text),
            terminal.harness.shell.logged_tabs.clone(),
        )
    });

    assert_eq!(
        logged,
        [
            (Some(LoggedText::Masked), vec![(0, "••••".to_owned())]),
            (Some(LoggedText::Plain), vec![(0, " Yes".to_owned())]),
        ]
    );
}

#[test]
fn hidden_prompt_after_a_command_gets_no_proof_from_the_line_of_the_command() {
    let mut terminal = typed_in(COMMAND_LINE, Echo::Shown, "maple harbor");
    terminal.harness.press(Key::Enter);
    let requests_of_the_command = terminal.harness.requests().len();
    terminal.show_line(PASSWORD_LINE, Echo::Hidden);

    terminal.type_text(SIGNS);

    let requests = terminal.harness.requests().len() - requests_of_the_command;
    let texts = kept_texts(&mut terminal);
    let logged = logged_texts(&mut terminal);
    assert_eq!(
        (requests, texts, texts_with_a_sign(&logged)),
        (1, vec!["maple harbor".to_owned()], 0)
    );
}
