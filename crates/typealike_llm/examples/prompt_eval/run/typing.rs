//! Types the whole text of a case at the pace of a writer, while the model answers in its real
//! time. A key replaces a request that still runs, so the run shows how many keys get a ghost text
//! in time.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Serialize;
use typealike_core::app::{App, BROWSING_SETTLE_DELAY, INPUT_SETTLE_DELAY, SettledWork};
use typealike_core::desktop::{ScreenRead, ScreenReadId};
use typealike_core::engine::Reaction;
use typealike_core::inference::{InferenceEvent, InferenceRequest, ModelRunner as _};
use typealike_core::key::Key;

use crate::case::{CaseField, CaseScreen};
use crate::score::is_next_word;

use super::{ModelSession, Preparation, Typing, press};

/// The time from a key inside a word to the next key.
const LETTER_GAP: Duration = Duration::from_millis(150);
/// The time from the space after a word to the next key.
const WORD_GAP: Duration = Duration::from_millis(250);
/// The time from the space after the last of [`WORDS_BEFORE_PAUSE`] words to the next key.
const PAUSE: Duration = Duration::from_millis(700);
const WORDS_BEFORE_PAUSE: usize = 3;
/// The time from the start of a read of the screen to its answer.
const SCREEN_READ_TIME: Duration = Duration::from_millis(200);

/// What the keys of one case showed. The last key does not count, because no key comes after it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TypedKeys {
    pub id: String,
    pub keys: usize,
    /// The keys whose ghost text showed before the next key.
    pub shown: usize,
    /// The shown keys whose ghost text starts with the rest of the word that the writer typed, or
    /// with the next word.
    pub right: usize,
}

/// The time of a run, which goes on at once to the next event while the model does nothing.
struct Clock {
    started: Instant,
    skipped: Duration,
}

impl Clock {
    fn start() -> Self {
        Self {
            started: Instant::now(),
            skipped: Duration::ZERO,
        }
    }

    fn now(&self) -> Duration {
        self.started.elapsed() + self.skipped
    }

    fn skip_to(&mut self, time: Duration) {
        self.skipped += time.saturating_sub(self.now());
    }
}

/// An event of the desktop that a run waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Due {
    Key,
    Settle,
    ScreenRead(ScreenReadId),
}

/// The app of a case while the writer types, with the ghost text and what the run waits for.
struct TimedRun<'run> {
    typing: &'run Typing<'run>,
    model: &'run mut ModelSession,
    app: App,
    clock: Clock,
    ghost: Option<String>,
    running_requests: usize,
    settle_at: Option<Duration>,
    read_at: Option<(Duration, ScreenReadId)>,
    typed: String,
}

impl TimedRun<'_> {
    fn field(&self) -> CaseField {
        self.typing.case.field(self.typed.clone())
    }

    /// Returns the next event and its time, when the next key comes at `key_at`.
    fn next_due(&self, key_at: Duration) -> (Duration, Due) {
        let settle = self.settle_at.map(|at| (at, Due::Settle));
        let read = self.read_at.map(|(at, read)| (at, Due::ScreenRead(read)));
        [settle, read]
            .into_iter()
            .flatten()
            .chain([(key_at, Due::Key)])
            .min_by_key(|&(at, _)| at)
            .unwrap_or((key_at, Due::Key))
    }

    /// Handles the events until the next key at `key_at`.
    fn wait_for_key(&mut self, key_at: Duration) -> anyhow::Result<()> {
        loop {
            let (at, due) = self.next_due(key_at);
            if self.follow_model_until(at)? {
                continue;
            }
            self.clock.skip_to(at);
            match due {
                Due::Key => return Ok(()),
                Due::Settle => {
                    self.settle_at = None;
                    let work = self.app.on_input_settled(&self.field());
                    self.start(work);
                }
                Due::ScreenRead(read) => {
                    self.read_at = None;
                    let screen = self.typing.case.screen.as_ref();
                    let answer = ScreenRead {
                        id: read,
                        text: screen.map(CaseScreen::to_screen_text),
                        cursor: screen.and_then(CaseScreen::to_cursor_look),
                    };
                    self.app.on_cursor_look(&answer);
                    let work = self.app.on_screen_read(answer, &self.field());
                    self.start(work);
                }
            }
        }
    }

    /// Handles one event of the model that comes before `time`, and returns whether one came. While
    /// no request runs, it does not wait.
    fn follow_model_until(&mut self, time: Duration) -> anyhow::Result<bool> {
        if self.running_requests == 0 {
            return Ok(false);
        }
        let left = time.saturating_sub(self.clock.now());
        let reaction = match self.model.events.recv_timeout(left) {
            Ok(InferenceEvent::Partial(text)) => self.app.on_partial_completion(&text),
            Ok(InferenceEvent::Completed(result)) => {
                self.running_requests -= 1;
                Some(self.app.on_completion(result))
            }
            Ok(InferenceEvent::Loaded { .. } | InferenceEvent::GpuMemory { .. }) => None,
            Err(mpsc::RecvTimeoutError::Timeout) => return Ok(false),
            Err(error) => return Err(error.into()),
        };
        if let Some(reaction) = reaction {
            self.apply(reaction);
        }
        Ok(true)
    }

    /// Presses `key` in the field.
    fn press(&mut self, key: Key, character: char) {
        let field = self.field();
        let reaction = press(&mut self.app, key, &field);
        self.typed.push(character);
        self.apply(reaction);
        let work = self.app.start_session_screen_read(&self.field());
        self.start(work);
        self.settle_at = Some(self.clock.now() + INPUT_SETTLE_DELAY);
    }

    fn apply(&mut self, reaction: Reaction) {
        self.ghost = match reaction {
            Reaction::Show(text) => Some(text),
            Reaction::Request(request) => {
                self.submit(request);
                None
            }
            _ => None,
        };
    }

    fn submit(&mut self, request: InferenceRequest) {
        self.running_requests += 1;
        let request = self.typing.with_tail_cut(self.typing.with_case_bias(request));
        self.model.runner.submit(request, &self.model.sink);
    }

    fn start(&mut self, work: Option<SettledWork>) {
        match work {
            Some(SettledWork::Wait) => self.settle_at = Some(self.clock.now() + BROWSING_SETTLE_DELAY),
            Some(SettledWork::ReadScreen { read, .. }) => {
                self.read_at = Some((self.clock.now() + SCREEN_READ_TIME, read));
            }
            Some(SettledWork::Prepare(request)) => self.submit(request),
            Some(SettledWork::Suggest(reaction)) => self.apply(reaction),
            Some(SettledWork::ReadAppWindow { read, .. }) => {
                let answer = ScreenRead {
                    id: read,
                    text: None,
                    cursor: None,
                };
                let next = self.app.on_app_window_read(answer, &self.field());
                self.start(next);
            }
            None => {}
        }
    }
}

impl Typing<'_> {
    /// Opens the field without the text of the case, with the screen of the focus, and lets the
    /// model decode the prompt. Then it types `before` and `next` at the pace of a writer. The read
    /// of the screen after the first key gives the screen of the case.
    pub(super) fn type_in_time(&self, model: &mut ModelSession) -> anyhow::Result<TypedKeys> {
        let mut app = self.open_app(model)?;
        let held = self.case.typed_before_session();
        let opened = self.case.field(held.to_owned());
        self.settle(
            model,
            &mut app,
            &opened,
            self.case.screen_at_focus(),
            Preparation::Decode,
        )?;
        let text = format!("{}{}", self.case.before, self.case.next);
        let to_type = text.strip_prefix(held).unwrap_or(&text);
        let mut counts = TypedKeys {
            id: self.case.id.clone(),
            ..TypedKeys::default()
        };
        let mut run = TimedRun {
            typing: self,
            model,
            app,
            clock: Clock::start(),
            ghost: None,
            running_requests: 0,
            settle_at: None,
            read_at: None,
            typed: held.to_owned(),
        };
        let mut key_at = Duration::ZERO;
        for (index, (character, gap)) in to_type.chars().zip(gaps_after(to_type)).enumerate() {
            run.wait_for_key(key_at)?;
            if index > 0 {
                counts.keys += 1;
                if let Some(ghost) = &run.ghost {
                    counts.shown += 1;
                    counts.right += usize::from(is_next_word(ghost, &text[run.typed.len()..]));
                }
            }
            run.press(Key::Char(character), character);
            key_at += gap;
        }
        while run.running_requests > 0 {
            run.follow_model_until(run.clock.now() + PAUSE)?;
        }
        Ok(counts)
    }
}

/// Returns the time from each character of `text` to the next key.
fn gaps_after(text: &str) -> impl Iterator<Item = Duration> + '_ {
    text.chars().scan(0, |words, character| {
        if !character.is_whitespace() {
            return Some(LETTER_GAP);
        }
        *words += 1;
        Some(if *words % WORDS_BEFORE_PAUSE == 0 {
            PAUSE
        } else {
            WORD_GAP
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_pauses_after_each_third_word() {
        let gaps = gaps_after("a b c d").collect::<Vec<_>>();

        assert_eq!(
            gaps,
            [
                LETTER_GAP, WORD_GAP, LETTER_GAP, WORD_GAP, LETTER_GAP, PAUSE, LETTER_GAP
            ]
        );
    }

    #[test]
    fn clock_goes_on_at_once_to_a_later_time_and_never_back() {
        let mut clock = Clock::start();

        clock.skip_to(Duration::from_secs(60));
        clock.skip_to(Duration::from_secs(1));

        let now = clock.now();
        assert!(
            now >= Duration::from_secs(60) && now < Duration::from_secs(120),
            "{now:?}"
        );
    }
}
