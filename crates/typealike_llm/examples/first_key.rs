//! Measures the first completion after each load of a GGUF model, with and without the warm-up of
//! the load.
//!
//! ```text
//! cargo run --release -p typealike_llm --example first_key -- \
//!     MODEL.gguf [--backend cpu|vulkan|cuda|metal] [--cpu-cores PERFORMANCE,EFFICIENCY] \
//!     [--loads N] [--first queued|after-load|prepared] [--drafter on|off]
//! ```
//!
//! The loads send their first request in three ways, in turns:
//!
//! - `queued`: with the load request. The request waits while the model loads, so the load does no
//!   warm-up, and the first completion makes the context and runs the first decodes.
//! - `after-load`: after the answer of the load, so that the load warms up the backend first.
//! - `prepared`: a preparation of the first prompt (0 tokens) goes with the load request, as the
//!   app sends it. The preparation waits while the model loads, so the load does no warm-up. The
//!   first completion goes 0.5 s after the answer of the preparation, as the first key of a person.
//!
//! `--first` gives the way of the first load (default: `queued`). The first load of a process
//! also starts the backend, for example the shaders of Vulkan, as at the start of the app. Run the
//! example several times with each `--first` to measure that start. The later loads (default: 7
//! loads in all) are as a resume after a pause or a change of the model.
//!
//! Each load times four completions of 10 tokens, from the start of the completion in the runner:
//! the first prompt (`first`), the first prompt with more words (`next`), another prompt that does
//! not start as the first one (`other`), and that prompt with more words (`other next`). Each
//! prompt has about 200 tokens, as most prompts of the app. `other` decodes a whole prompt after
//! the first completion, so `first` less `other` is the cost of the first completion after a load.
//! The report gives each load and the texts of its completions, then the median of the loads after
//! the first one for each way. The `load` time goes from the load request to the answer of the
//! load, so with `after-load` it also holds the warm-up.
//!
//! `TYPEALIKE_LOG` sets the levels of the log on stderr, as in the app, for example `info`.
//!
//! As in the folder of the models of the app, the folder of `MODEL.gguf` and its parent folder
//! name the repository of the model, and the folder holds the drafter of the model, which loads
//! with the model. `--drafter off` loads the model without it (default: on, as in the app).

use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::bail;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;
use typealike_core::MaskedChars;
use typealike_core::hub::ModelFile;
use typealike_core::inference::{
    Backend, Completion, CpuCores, DictionaryGuesses, InferenceEvent, InferenceEventSink, InferenceRequest,
    ModelRunner, NextWordBias, Prompt, SentenceEnd, TokenCount, TypoCheck,
};
use typealike_llm::{BUILT_IN_BACKEND, LlamaCpp};

const USAGE: &str = "usage: first_key MODEL.gguf [--backend cpu|vulkan|cuda|metal] \
     [--cpu-cores PERFORMANCE,EFFICIENCY] [--loads N] [--first queued|after-load|prepared] \
     [--drafter on|off]";
/// The loads in all: the first load, and two later loads for each way.
const DEFAULT_LOADS: usize = 7;
/// The environment variable with the levels of the log, as in the app.
const LEVELS_VARIABLE: &str = "TYPEALIKE_LOG";
/// The token limit of the medium suggestion length.
const MAX_TOKENS: TokenCount = TokenCount(10);
/// The token limit of a preparation, which only decodes the prompt.
const PREPARATION_TOKENS: TokenCount = TokenCount(0);
/// The time from the answer of a preparation to the first key, as a person who starts to type
/// after the focus.
const FIRST_KEY_PAUSE: Duration = Duration::from_millis(500);
const FIRST_PROMPT: &str = "Hi Maria,\n\nThank you for the notes from the planning meeting last \
    week. I read them on the train this morning, and I agree with most of the points. The new \
    schedule for the release looks fine to me, but I think we need two more days for the tests on \
    the older laptops. Last time we found three problems there only after the release, and the \
    support team had a hard week. I also talked with Daniel about the budget for the next \
    quarter. He thinks that we can keep the same team if we move the training to the spring. That \
    sounds good to me, but I want to hear what you think first. The customers in the north region \
    also asked again about the offline mode. I told them that we cannot promise a date yet, but \
    that it is on our list. Could we meet on";
const OTHER_PROMPT: &str = "Packing list for the trip to the coast\n\nThe weather report says \
    rain on the first two days and sun after that, so I want to take the light jacket and the old \
    boots. The cabin has a small kitchen, but the shop in the village closes early, so we must buy \
    most of the food in town before we drive out. Anna wants to take the bikes, which means that \
    we need the rack and the spare tube. Last year the road to the lighthouse was closed after the \
    storm, and we lost a whole afternoon. This time I will call the visitor center before we go. \
    The ferry to the island leaves at nine and at two, and the tickets are cheaper online. We \
    should also book the boat tour for the second weekend, because it fills up fast in the \
    summer. I think we could leave on";
/// The words that the writer types after a prompt, for the completion of a later key.
const MORE_WORDS: &str = " Thursday a";

/// When a load sends its first request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FirstRequest {
    /// With the load request, so that the load does no warm-up.
    Queued,
    /// After the answer of the load.
    AfterLoad,
    /// After the answer of a preparation that goes with the load request.
    Prepared,
}

impl FirstRequest {
    fn named(name: &str) -> Option<Self> {
        match name {
            "queued" => Some(Self::Queued),
            "after-load" => Some(Self::AfterLoad),
            "prepared" => Some(Self::Prepared),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::AfterLoad => "after-load",
            Self::Prepared => "prepared",
        }
    }

    /// Returns the way of the load after a load of this way.
    fn next(self) -> Self {
        match self {
            Self::Queued => Self::AfterLoad,
            Self::AfterLoad => Self::Prepared,
            Self::Prepared => Self::Queued,
        }
    }
}

/// Whether the model loads with its drafter, when the folder of the model holds the drafter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DrafterUse {
    On,
    Off,
}

#[derive(Debug)]
struct Arguments {
    model: PathBuf,
    backend: Backend,
    cpu_cores: Option<CpuCores>,
    loads: usize,
    first: FirstRequest,
    drafter: DrafterUse,
}

impl Arguments {
    fn parse(arguments: &[String]) -> Option<Self> {
        let [model, options @ ..] = arguments else {
            return None;
        };
        let mut parsed = Self {
            model: PathBuf::from(model),
            backend: BUILT_IN_BACKEND,
            cpu_cores: None,
            loads: DEFAULT_LOADS,
            first: FirstRequest::Queued,
            drafter: DrafterUse::On,
        };
        for option in options.chunks(2) {
            match option {
                [name, backend] if name == "--backend" => parsed.backend = backend_named(backend)?,
                [name, cores] if name == "--cpu-cores" => parsed.cpu_cores = Some(cpu_cores_of(cores)?),
                [name, loads] if name == "--loads" => parsed.loads = loads.parse().ok()?,
                [name, first] if name == "--first" => parsed.first = FirstRequest::named(first)?,
                [name, drafter] if name == "--drafter" => parsed.drafter = drafter_named(drafter)?,
                _ => return None,
            }
        }
        Some(parsed)
    }
}

fn drafter_named(name: &str) -> Option<DrafterUse> {
    match name {
        "on" => Some(DrafterUse::On),
        "off" => Some(DrafterUse::Off),
        _ => None,
    }
}

fn backend_named(name: &str) -> Option<Backend> {
    match name {
        "cpu" => Some(Backend::Cpu),
        "vulkan" => Some(Backend::Vulkan),
        "cuda" => Some(Backend::Cuda),
        "metal" => Some(Backend::Metal),
        _ => None,
    }
}

fn cpu_cores_of(text: &str) -> Option<CpuCores> {
    let (performance, efficiency) = text.split_once(',')?;
    Some(CpuCores {
        performance: performance.parse::<NonZeroUsize>().ok()?,
        efficiency: efficiency.parse().ok()?,
    })
}

/// The times of one load: the load itself and its four completions.
#[derive(Debug, Clone, Copy)]
struct LoadTimes {
    /// From the load request to the answer of the load.
    load: Duration,
    first: Duration,
    next: Duration,
    other: Duration,
    other_next: Duration,
}

/// The times of one load and the texts of its four completions.
#[derive(Debug)]
struct LoadRun {
    times: LoadTimes,
    texts: [String; 4],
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

/// The runner, the model file that it loads, and the events of its requests.
struct Session {
    runner: LlamaCpp,
    file: ModelFile,
    sink: InferenceEventSink,
    events: mpsc::Receiver<InferenceEvent>,
}

impl Session {
    fn new(arguments: &Arguments) -> Self {
        let file = model_file_at(&arguments.model);
        let model_path = arguments.model.clone();
        let model_name = file.name.clone();
        let drafter = arguments.drafter;
        let locate_model = move |located: &ModelFile| {
            let is_model = located.name == model_name;
            (is_model || drafter == DrafterUse::On).then(|| model_path.with_file_name(&located.name))
        };
        let runner = LlamaCpp::new(locate_model, arguments.cpu_cores);
        let (sender, events) = mpsc::channel();
        let sink: InferenceEventSink = Arc::new(move |event| {
            sender.send(event).ok();
        });
        Self {
            runner,
            file,
            sink,
            events,
        }
    }

    fn submit(&mut self, request: InferenceRequest) {
        self.runner.submit(request, &self.sink);
    }

    fn submit_completion(&mut self, prompt: &str) {
        self.submit_completion_of(prompt, MAX_TOKENS);
    }

    fn submit_completion_of(&mut self, prompt: &str, max_tokens: TokenCount) {
        self.submit(InferenceRequest::Complete {
            prompt: Prompt(prompt.to_owned()),
            max_tokens,
            word_bias: None,
            next_word_bias: NextWordBias::default(),
            min_log_probability: None,
            typo_check: TypoCheck::Off,
            finished_word_fix: None,
            sentence_end: SentenceEnd::Stop,
            line_after: String::new(),
            dictionary_guesses: DictionaryGuesses::default(),
            masked_chars: MaskedChars::default(),
        });
    }

    fn wait_for_load(&self) -> anyhow::Result<()> {
        match self.events.recv()? {
            InferenceEvent::Loaded { result: Ok(()), .. } => Ok(()),
            event => bail!("the model did not load: {event:?}"),
        }
    }

    /// Waits for the next completion, and returns it with its time in the runner.
    fn wait_for_completion(&self) -> anyhow::Result<Completion> {
        loop {
            match self.events.recv()? {
                InferenceEvent::Partial(_) => {}
                InferenceEvent::Completed(Ok(completion)) => return Ok(completion),
                event => bail!("expected a completion, got {event:?}"),
            }
        }
    }

    fn complete(&mut self, prompt: &str) -> anyhow::Result<Completion> {
        self.submit_completion(prompt);
        self.wait_for_completion()
    }

    /// Loads the model, times the completions, and unloads the model.
    fn time_load(&mut self, backend: Backend, first: FirstRequest) -> anyhow::Result<LoadRun> {
        let file = self.file.clone();
        let started = Instant::now();
        self.submit(InferenceRequest::Load { file, backend });
        match first {
            FirstRequest::Queued => self.submit_completion(FIRST_PROMPT),
            FirstRequest::Prepared => self.submit_completion_of(FIRST_PROMPT, PREPARATION_TOKENS),
            FirstRequest::AfterLoad => {}
        }
        self.wait_for_load()?;
        let load = started.elapsed();
        match first {
            FirstRequest::AfterLoad => self.submit_completion(FIRST_PROMPT),
            FirstRequest::Prepared => {
                self.wait_for_completion()?;
                thread::sleep(FIRST_KEY_PAUSE);
                self.submit_completion(FIRST_PROMPT);
            }
            FirstRequest::Queued => {}
        }
        let first = self.wait_for_completion()?;
        let next = self.complete(&format!("{FIRST_PROMPT}{MORE_WORDS}"))?;
        let other = self.complete(OTHER_PROMPT)?;
        let other_next = self.complete(&format!("{OTHER_PROMPT}{MORE_WORDS}"))?;
        self.submit(InferenceRequest::Unload);
        Ok(LoadRun {
            times: LoadTimes {
                load,
                first: first.duration,
                next: next.duration,
                other: other.duration,
                other_next: other_next.duration,
            },
            texts: [first.text, next.text, other.text, other_next.text],
        })
    }
}

fn median(mut times: Vec<Duration>) -> Option<Duration> {
    times.sort_unstable();
    times.get(times.len() / 2).copied()
}

fn write_times(output: &mut impl Write, label: &str, times: &LoadTimes) -> io::Result<()> {
    writeln!(
        output,
        "{label}: load {} ms, first {} ms, next {} ms, other {} ms, other next {} ms, first less other {} ms",
        times.load.as_millis(),
        times.first.as_millis(),
        times.next.as_millis(),
        times.other.as_millis(),
        times.other_next.as_millis(),
        times.first.saturating_sub(times.other).as_millis(),
    )
}

fn write_texts(output: &mut impl Write, label: &str, texts: &[String; 4]) -> io::Result<()> {
    let [first, next, other, other_next] = texts;
    writeln!(
        output,
        "{label} texts: first {first:?}, next {next:?}, other {other:?}, other next {other_next:?}"
    )
}

fn write_medians(
    output: &mut impl Write,
    way: FirstRequest,
    loads: &[(FirstRequest, LoadTimes)],
) -> io::Result<()> {
    let later = loads
        .iter()
        .skip(1)
        .filter(|(each_way, _)| *each_way == way)
        .map(|(_, times)| *times)
        .collect::<Vec<_>>();
    let of = |time: fn(&LoadTimes) -> Duration| median(later.iter().map(time).collect());
    let (Some(load), Some(first), Some(next), Some(other), Some(other_next)) = (
        of(|times| times.load),
        of(|times| times.first),
        of(|times| times.next),
        of(|times| times.other),
        of(|times| times.other_next),
    ) else {
        return Ok(());
    };
    let medians = LoadTimes {
        load,
        first,
        next,
        other,
        other_next,
    };
    write_times(
        output,
        &format!("median of {} later {} loads", later.len(), way.name()),
        &medians,
    )
}

fn main() -> anyhow::Result<()> {
    // SAFETY: no other thread runs yet.
    unsafe { typealike_llm::disable_metal_residency_sets() };
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let Some(arguments) = Arguments::parse(&arguments) else {
        bail!("{USAGE}");
    };
    if let Some(levels) = std::env::var(LEVELS_VARIABLE)
        .ok()
        .and_then(|levels| levels.parse::<Targets>().ok())
    {
        tracing_subscriber::registry()
            .with(levels)
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(io::stderr),
            )
            .init();
    }
    let mut session = Session::new(&arguments);
    let mut output = io::stdout().lock();
    let mut loads = Vec::new();
    let mut way = arguments.first;
    for index in 1..=arguments.loads {
        let run = session.time_load(arguments.backend, way)?;
        let label = format!("load {index} {}", way.name());
        write_times(&mut output, &label, &run.times)?;
        write_texts(&mut output, &label, &run.texts)?;
        loads.push((way, run.times));
        way = way.next();
    }
    write_medians(&mut output, FirstRequest::Queued, &loads)?;
    write_medians(&mut output, FirstRequest::AfterLoad, &loads)?;
    write_medians(&mut output, FirstRequest::Prepared, &loads)?;
    Ok(())
}
