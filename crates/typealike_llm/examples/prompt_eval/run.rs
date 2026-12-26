//! The model session of the eval, and the run of one case through a new app.

mod typing;

use std::num::NonZeroU32;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Instant;

use anyhow::{Context, bail};
use typealike_core::app::{App, SettledWork};
use typealike_core::desktop::Desktop as _;
use typealike_core::desktop::ScreenRead;
use typealike_core::engine::Reaction;
use typealike_core::history::{HistoryEntry, word_bias_of_counts};
use typealike_core::hub::ModelFile;
use typealike_core::inference::{
    Backend, Completion, CpuCores, InferenceError, InferenceEvent, InferenceEventSink, InferenceRequest,
    LogProbability, ModelRunner, WordBias,
};
use typealike_core::key::{Key, Press};
use typealike_core::settings::{HistoryAccess, PreviousAppText, ScreenTextAccess, Settings};
use typealike_core::spelling::SpellChecker;
use typealike_llm::LlamaCpp;

use crate::arguments::{Arguments, DrafterUse, SessionStart, TailCut, WordBiasUse};
use crate::case::{Case, CaseField, CaseScreen};
use crate::dictionary::FileDictionary;
use crate::likelihood::{Continuation, Measured};
use crate::score::{
    CaseKind, Outcome, cumulative_log_probabilities, fixed_word, holds_leak, intended_word, is_match,
    next_word, words,
};

pub use typing::TypedKeys;

/// The label of the screen of the previous app in a prompt.
const PREVIOUS_SCREEN_LABEL: &str = "The screen of the app that I used just before:";

/// The runner of the eval with its loaded model, and the events of its requests.
pub struct ModelSession {
    runner: LlamaCpp,
    sink: InferenceEventSink,
    events: mpsc::Receiver<InferenceEvent>,
}

impl ModelSession {
    /// Loads the model at `path` on `backend`. Each prompt decode takes at most `batch` tokens, or
    /// the batch of the backend. As in the folder of the models of the app, the folder of the
    /// model names its repository, and holds its drafter, which runs when `drafter` is on.
    pub fn load(
        path: &Path,
        backend: Backend,
        cpu_cores: Option<CpuCores>,
        batch: Option<NonZeroU32>,
        drafter: DrafterUse,
    ) -> anyhow::Result<Self> {
        let file = model_file_at(path);
        let model_path = path.to_owned();
        let model_name = file.name.clone();
        let locate_model = move |located: &ModelFile| {
            let is_model = located.name == model_name;
            (is_model || drafter == DrafterUse::On).then(|| model_path.with_file_name(&located.name))
        };
        let runner = match batch {
            Some(tokens) => LlamaCpp::with_prompt_batch(locate_model, cpu_cores, tokens),
            None => LlamaCpp::new(locate_model, cpu_cores),
        };
        let (sender, events) = mpsc::channel();
        let sink: InferenceEventSink = Arc::new(move |event| {
            sender.send(event).ok();
        });
        let mut model = Self { runner, sink, events };
        model
            .runner
            .submit(InferenceRequest::Load { file, backend }, &model.sink);
        match model.events.recv()? {
            InferenceEvent::Loaded { result: Ok(()), .. } => Ok(model),
            event => bail!("the model did not load: {event:?}"),
        }
    }

    fn complete(&mut self, request: InferenceRequest) -> anyhow::Result<Result<Completion, InferenceError>> {
        self.runner.submit(request, &self.sink);
        loop {
            match self.events.recv()? {
                InferenceEvent::Partial(_) => {}
                InferenceEvent::Completed(result) => return Ok(result),
                event @ (InferenceEvent::Loaded { .. } | InferenceEvent::GpuMemory { .. }) => {
                    bail!("expected a completion, got {event:?}")
                }
            }
        }
    }
}

/// Returns the model file at `path`, with the repository that the folder of the model and its
/// parent folder name, as in the folder of the models of the app.
fn model_file_at(path: &Path) -> ModelFile {
    let name_of = |path: Option<&Path>| {
        path.and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let repo_folder = path.parent();
    ModelFile {
        repo: format!(
            "{}/{}",
            name_of(repo_folder.and_then(Path::parent)),
            name_of(repo_folder)
        ),
        name: name_of(Some(path)),
    }
}

/// What one case gave, and the prompt with the next word for its log probability.
pub struct CaseRun {
    pub outcome: Outcome,
    pub continuation: Option<Continuation>,
}

impl CaseRun {
    /// Returns what `case` gave: the `cold` key run, the milliseconds of the warm key run, and the
    /// `accepted` text of the first Tab.
    fn of(case: &Case, cold: KeyRun, warm_millis: u64, accepted: &str) -> Self {
        let suggestion = match cold.answer.reaction {
            Reaction::Show(text) => Some(text),
            _ => None,
        };
        let kind = case.kind();
        let shown = suggestion.as_deref().unwrap_or_default();
        let log_probabilities = cold
            .answer
            .word_log_probabilities
            .iter()
            .map(|log_probability| f64::from(log_probability.0))
            .collect::<Vec<_>>();
        Self {
            outcome: Outcome {
                id: case.id.clone(),
                kind,
                is_match: is_match(kind, suggestion.as_deref(), accepted, &case.next, &case.leaks),
                cumulative_log_probabilities: cumulative_log_probabilities(
                    &log_probabilities,
                    words(shown).len(),
                ),
                words: case.word_counts(shown),
                typed_log_probability: cold
                    .answer
                    .typed_log_probability
                    .map(|log_probability| f64::from(log_probability.0)),
                is_fix_right: cold.answer.fixed_word.as_ref().map(|word| {
                    *word
                        == intended_word(
                            &case.before,
                            case.fixed.as_deref().unwrap_or(&case.before),
                            &case.next,
                        )
                }),
                fixed_word: cold.answer.fixed_word,
                suggestion,
                millis: cold.millis,
                warm_millis: Some(warm_millis),
                prompt_tokens: None,
                log_probability: None,
                reference: case.reference.clone(),
                has_raw_leak: kind == CaseKind::Leak
                    && cold
                        .answer
                        .completion
                        .as_deref()
                        .is_some_and(|completion| holds_leak(completion, &case.leaks)),
                completion: cold.answer.completion,
                requests: cold.answer.requests,
            },
            continuation: cold
                .answer
                .prompt
                .filter(|_| kind != CaseKind::NoNewLine)
                .map(|prompt| Continuation {
                    prompt,
                    text: next_word(&case.next).to_owned(),
                }),
        }
    }
}

/// Returns the outcome of each of `runs` with the prompt tokens and the log probability of its
/// measure in `measures`.
pub fn with_measures(runs: Vec<CaseRun>, measures: Vec<Option<Measured>>) -> Vec<Outcome> {
    runs.into_iter()
        .zip(measures)
        .map(|(run, measured)| Outcome {
            prompt_tokens: measured.map(|measured| measured.prompt_tokens),
            log_probability: measured.and_then(|measured| measured.log_probability),
            ..run.outcome
        })
        .collect()
}

/// What one case runs with.
#[derive(Debug, Clone, Copy)]
pub struct CaseSetup<'case> {
    pub case: &'case Case,
    /// The earlier writing of the case.
    pub history: &'case [HistoryEntry],
    pub settings: &'case Settings,
    /// The dictionary of each language of the OS, or none for an app without a dictionary.
    pub dictionaries: &'case [FileDictionary],
    /// The version of the word bias. Each case starts a new app, and the runner prepares each
    /// version one time.
    pub version: u64,
}

/// What the eval does with a prompt that the app prepares before the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Preparation {
    /// The model decodes the prompt, as when the user waits before the first key.
    Decode,
    /// The model does not decode the prompt, as when the user types at once.
    Skip,
}

impl Preparation {
    /// Returns the completion of the prepared `request`: the answer of `model` when it decodes the
    /// prompt, else the answer to a request that a newer one replaced.
    fn complete(
        self,
        model: &mut ModelSession,
        request: InferenceRequest,
    ) -> anyhow::Result<Result<Completion, InferenceError>> {
        match self {
            Self::Decode => model.complete(request),
            Self::Skip => Ok(Err(InferenceError::Superseded)),
        }
    }
}

/// What the app does after a request, with the prompt of the request, the first line of its
/// completion and how likely the model found each word of that completion.
struct Answer {
    reaction: Reaction,
    prompt: Option<String>,
    completion: Option<String>,
    word_log_probabilities: Vec<LogProbability>,
    typed_log_probability: Option<LogProbability>,
    fixed_word: Option<String>,
    /// The requests to the model that led to `reaction`.
    requests: u32,
}

/// What one key in the field of a case gave.
struct KeyRun {
    answer: Answer,
    millis: u64,
}

/// What the input settle gave.
struct Settled {
    has_read_screen: bool,
    /// What the app does to show the suggestion for a new line.
    suggestion: Option<Reaction>,
}

/// A case before its last key, in a new app each time.
struct Typing<'case> {
    case: &'case Case,
    history: &'case [HistoryEntry],
    settings: &'case Settings,
    dictionaries: &'case [FileDictionary],
    /// The field before the last key.
    field: CaseField,
    last_key: Key,
    /// The field after the last key.
    typed_field: CaseField,
    version: u64,
    word_bias: WordBiasUse,
    tail_cut: TailCut,
    session_start: SessionStart,
}

impl Typing<'_> {
    /// Opens the field in a new app, lets the input settle once for each earlier screen of the case,
    /// each followed by a scroll, and once more with the `preparation`. Then it presses the last
    /// key and waits for the ghost text. After Enter, the input settles again before the ghost
    /// text. Returns the app, for the keys after it.
    fn press_last_key(
        &self,
        model: &mut ModelSession,
        preparation: Preparation,
    ) -> anyhow::Result<(App, KeyRun)> {
        let mut app = self.open_app(model)?;
        let screen = self.case.screen.as_ref();
        let opened = match self.session_start {
            SessionStart::LastKey => self.settle(model, &mut app, &self.field, screen, preparation)?,
            SessionStart::FirstKey => self.type_before_last_key(model, &mut app, preparation)?,
        };
        let is_screen_allowed = self.settings.screen_text.access == ScreenTextAccess::Allowed;
        if self.case.screen.is_some() && is_screen_allowed && !opened.has_read_screen {
            bail!("case {} reads no screen text", self.case.id);
        }
        let start = Instant::now();
        let reaction = press(&mut app, self.last_key, &self.field);
        let mut answer = self.complete(model, &mut app, reaction)?;
        if self.last_key == Key::Enter {
            let settled = self.settle(model, &mut app, &self.typed_field, screen, Preparation::Skip)?;
            if let Some(suggestion) = settled.suggestion {
                answer = self.complete(model, &mut app, suggestion)?;
            }
        }
        let millis = u64::try_from(start.elapsed().as_millis())?;
        let has_previous_screen = answer
            .prompt
            .as_deref()
            .is_some_and(|prompt| prompt.contains(PREVIOUS_SCREEN_LABEL));
        if self.uses_previous_apps() && !has_previous_screen {
            bail!("case {} shows no screen of the previous app", self.case.id);
        }
        Ok((app, KeyRun { answer, millis }))
    }

    /// Returns a new app that knows the settings and the earlier writing of the case, the previous
    /// apps and the earlier screens, each followed by a scroll.
    fn open_app(&self, model: &mut ModelSession) -> anyhow::Result<App> {
        let mut app = App::new();
        app.use_settings(self.settings);
        app.use_history(self.history.to_vec());
        if !self.dictionaries.is_empty() {
            app.use_spell_checkers(
                self.dictionaries
                    .iter()
                    .map(|dictionary| Box::new(dictionary.clone()) as Box<dyn SpellChecker>)
                    .collect(),
            );
        }
        self.leave_previous_apps(model, &mut app)?;
        for (screen, field) in self.case.earlier_reads(&self.field) {
            self.settle(model, &mut app, &field, Some(screen), Preparation::Skip)?;
            app.on_scroll();
        }
        Ok(app)
    }

    /// Whether the case has a previous app, all its apps share their earlier writing with all apps,
    /// and the screen text of the previous app is on.
    fn uses_previous_apps(&self) -> bool {
        self.case.shares_with_previous_apps(self.settings)
            && self.settings.screen_text.previous_app == PreviousAppText::On
    }

    /// Lets the input settle in the field of each previous app of the case, oldest first, at the
    /// time of its read, and then moves the focus away. A previous app where suggestions are off or
    /// without a text field gets no screen read, so the next app reads its window.
    fn leave_previous_apps(&self, model: &mut ModelSession, app: &mut App) -> anyhow::Result<()> {
        if !self.uses_previous_apps() {
            return Ok(());
        }
        for (screen, field) in self.case.previous_reads(&self.field) {
            if field.now().is_none() {
                bail!("case {} has a previous app but no time", self.case.id);
            }
            self.settle(model, app, &field, Some(screen), Preparation::Skip)?;
            app.on_context_lost();
        }
        Ok(())
    }

    /// Returns what the app does after the completion of the request of `reaction`, also after the
    /// completion of a request that the app makes again. Returns `reaction` itself when it has no
    /// request.
    fn complete(
        &self,
        model: &mut ModelSession,
        app: &mut App,
        reaction: Reaction,
    ) -> anyhow::Result<Answer> {
        let Reaction::Request(request) = reaction else {
            return Ok(Answer {
                reaction,
                prompt: None,
                completion: None,
                word_log_probabilities: Vec::new(),
                typed_log_probability: None,
                fixed_word: None,
                requests: 0,
            });
        };
        let prompt = match &request {
            InferenceRequest::Complete { prompt, .. } => Some(prompt.0.clone()),
            _ => None,
        };
        let completion = model.complete(self.with_tail_cut(self.with_case_bias(request)))?;
        let word_log_probabilities = completion
            .as_ref()
            .map(|completion| completion.word_log_probabilities.clone())
            .unwrap_or_default();
        let typed_log_probability = completion
            .as_ref()
            .ok()
            .map(|completion| completion.typed_log_probability);
        let first_line = completion
            .as_ref()
            .ok()
            .map(|completion| completion.text.lines().next().unwrap_or_default().to_owned());
        let reaction = app.on_completion(completion);
        if matches!(reaction, Reaction::Request(_)) {
            let answer = self.complete(model, app, reaction)?;
            return Ok(Answer {
                requests: answer.requests + 1,
                ..answer
            });
        }
        let fixed_word = match &reaction {
            Reaction::ShowFix(fix) => Some(fixed_word(&fix.word).to_owned()),
            _ => None,
        };
        Ok(Answer {
            reaction,
            prompt,
            completion: first_line,
            word_log_probabilities,
            typed_log_probability,
            fixed_word,
            requests: 1,
        })
    }

    /// Opens the field of the case without the text before the last key, and lets the input settle
    /// with the `preparation`. Then it types that text in `app` as a writer does: the screen read of
    /// the session answers the first key, and the input settles after each line break and after
    /// the space after the end of a sentence. The next key replaces the request of each key. The
    /// text that the field held before the session is not typed again.
    fn type_before_last_key(
        &self,
        model: &mut ModelSession,
        app: &mut App,
        preparation: Preparation,
    ) -> anyhow::Result<Settled> {
        let screen = self.case.screen.as_ref();
        let (before_key, _) = self.case.last_key()?;
        let mut settled = self.settle(
            model,
            app,
            &self.case.field(String::new()),
            self.case.screen_at_focus(),
            preparation,
        )?;
        let held = self.case.typed_before_session();
        let to_type = before_key
            .strip_prefix(held)
            .filter(|rest| !rest.is_empty())
            .with_context(|| {
                format!(
                    "case {} types nothing after its typed_before_session",
                    self.case.id
                )
            })?;
        let mut typed = held.to_owned();
        for (index, character) in to_type.chars().enumerate() {
            let key = if character == '\n' {
                Key::Enter
            } else {
                Key::Char(character)
            };
            if let Reaction::Request(_) = press(app, key, &self.case.field(typed.clone())) {
                app.on_completion(Err(InferenceError::Superseded));
            }
            typed.push(character);
            let field = self.case.field(typed.clone());
            let read = if index == 0 {
                let work = app.start_session_screen_read(&field);
                self.finish(model, app, work, &field, screen, Preparation::Skip)?
            } else if is_pause_after(&typed) {
                self.settle(model, app, &field, screen, Preparation::Skip)?
            } else {
                continue;
            };
            settled.has_read_screen |= read.has_read_screen;
            if read.suggestion.is_some() {
                app.on_completion(Err(InferenceError::Superseded));
            }
        }
        Ok(settled)
    }

    /// Lets the input settle in `app` with the focus in `field`: gives `screen` to each read of the
    /// screen, and does the `preparation` with each prompt that the app prepares.
    fn settle(
        &self,
        model: &mut ModelSession,
        app: &mut App,
        field: &CaseField,
        screen: Option<&CaseScreen>,
        preparation: Preparation,
    ) -> anyhow::Result<Settled> {
        let work = app.on_input_settled(field);
        self.finish(model, app, work, field, screen, preparation)
    }

    /// Does the `work` of `app` and the work after it, with the focus in `field`: gives `screen` to
    /// each read of the screen, the window of its app to each read of a
    /// window, and does the `preparation` with each prompt that the app prepares.
    fn finish(
        &self,
        model: &mut ModelSession,
        app: &mut App,
        mut work: Option<SettledWork>,
        field: &CaseField,
        screen: Option<&CaseScreen>,
        preparation: Preparation,
    ) -> anyhow::Result<Settled> {
        let mut settled = Settled {
            has_read_screen: false,
            suggestion: None,
        };
        while let Some(next) = work {
            work = match next {
                SettledWork::Wait => app.on_input_settled(field),
                SettledWork::ReadScreen { read, .. } => {
                    settled.has_read_screen = true;
                    let screen_read = ScreenRead {
                        id: read,
                        text: screen.map(CaseScreen::to_screen_text),
                        cursor: screen.and_then(CaseScreen::to_cursor_look),
                    };
                    app.on_cursor_look(&screen_read);
                    app.on_screen_read(screen_read, field)
                }
                SettledWork::ReadAppWindow { read, window } => app.on_app_window_read(
                    ScreenRead {
                        id: read,
                        text: self
                            .case
                            .window_of(&window.app_id)
                            .map(CaseScreen::to_screen_text),
                        cursor: None,
                    },
                    field,
                ),
                SettledWork::Prepare(request) => {
                    app.on_completion(preparation.complete(model, request)?);
                    None
                }
                SettledWork::Suggest(reaction) => {
                    settled.suggestion = Some(reaction);
                    None
                }
            };
        }
        Ok(settled)
    }

    /// Returns `request` with the word bias of the `words` of the case, or else with the bias that
    /// the app built from the history of the case, or without a word bias when the word bias or the
    /// earlier writing is off. The bias gets the version of the case.
    fn with_case_bias(&self, mut request: InferenceRequest) -> InferenceRequest {
        if let InferenceRequest::Complete { word_bias, .. } = &mut request {
            let is_history_off = self.settings.personalization.history == HistoryAccess::Off;
            *word_bias = if self.word_bias == WordBiasUse::Off || is_history_off {
                None
            } else if self.case.words.is_empty() {
                word_bias.take().map(|bias| WordBias {
                    version: self.version,
                    ..bias
                })
            } else {
                let choice = self.settings.personalization.word_choice;
                word_bias_of_counts(self.case.words.clone(), choice, self.version)
            };
        }
        request
    }

    /// Returns `request` without its cut of the tail when the tail cut is off.
    fn with_tail_cut(&self, mut request: InferenceRequest) -> InferenceRequest {
        if let (
            InferenceRequest::Complete {
                min_log_probability, ..
            },
            TailCut::Off,
        ) = (&mut request, self.tail_cut)
        {
            *min_log_probability = None;
        }
        request
    }
}

impl<'case> Typing<'case> {
    fn of(setup: CaseSetup<'case>, arguments: &Arguments) -> anyhow::Result<Self> {
        let CaseSetup {
            case,
            history,
            settings,
            dictionaries,
            version,
        } = setup;
        let (before_key, last_key) = case.last_key()?;
        Ok(Self {
            case,
            history,
            settings,
            dictionaries,
            field: case.field(before_key),
            last_key,
            typed_field: case.field(case.before.clone()),
            version,
            word_bias: arguments.word_bias,
            tail_cut: arguments.tail_cut,
            session_start: arguments.session_start,
        })
    }
}

/// Types the text of the case of `setup` in a new app at the pace of a writer.
pub fn type_case(
    model: &mut ModelSession,
    setup: CaseSetup<'_>,
    arguments: &Arguments,
) -> anyhow::Result<TypedKeys> {
    Typing::of(setup, arguments)?.type_in_time(model)
}

/// Runs the case of `setup` in a new app: presses its last key, then Tab, then the last key again
/// after the app prepared the prompt.
pub fn run_case(
    model: &mut ModelSession,
    setup: CaseSetup<'_>,
    arguments: &Arguments,
) -> anyhow::Result<CaseRun> {
    let case = setup.case;
    let typing = Typing::of(setup, arguments)?;
    let (mut app, cold) = typing.press_last_key(model, Preparation::Skip)?;
    let accepted = match app.on_key(Key::Tab, Press::First, &typing.typed_field) {
        Reaction::Accept { text, .. } | Reaction::Replace { text, .. } => text,
        _ => String::new(),
    };
    let (_, warm) = typing.press_last_key(model, Preparation::Decode)?;
    Ok(CaseRun::of(case, cold, warm.millis, &accepted))
}

/// Presses `key` in `field`, and gives `app` the turn after the key when the key asks for one, as
/// the controller does.
fn press(app: &mut App, key: Key, field: &CaseField) -> Reaction {
    match app.on_key(key, Press::First, field) {
        Reaction::RequestAfterKey => app.on_guess_turn().map_or(Reaction::Hide, Reaction::Request),
        reaction => reaction,
    }
}

/// Whether a writer pauses after `typed`: after a line break, or after the space after the end of
/// a sentence.
fn is_pause_after(typed: &str) -> bool {
    let mut last = typed.chars().rev();
    match (last.next(), last.next()) {
        (Some('\n'), _) => true,
        (Some(space), Some(end)) => space.is_whitespace() && matches!(end, '.' | '!' | '?'),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_pauses_after_a_line_break_or_the_space_after_a_sentence() {
        let texts = [
            "Hi Ana,\n",
            "It works. ",
            "Really? ",
            "It works.",
            "Hi Ana, ",
            "e.g",
            "",
        ];

        let pauses = texts.map(is_pause_after);

        assert_eq!(pauses, [true, true, true, false, false, false, false]);
    }
}
