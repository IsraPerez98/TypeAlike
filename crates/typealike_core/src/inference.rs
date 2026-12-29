//! The seam to the service that runs a language model on this computer.

use std::fmt;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::time::Duration;

use crate::hub::{ByteSize, ModelFile};
use crate::suggestion_log::MaskedChars;

/// A number of model tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TokenCount(pub u32);

/// The GPU memory that a model must leave free, as llama.cpp leaves by default, so that the
/// desktop and other apps keep working.
pub const GPU_MEMORY_MARGIN: ByteSize = ByteSize(1024 * 1024 * 1024);

/// The GPU memory that the drafter of a model takes with its context, besides the memory of the
/// model: 61 MiB for the drafter of Gemma 4 E4B on Metal.
pub const DRAFTER_MEMORY: ByteSize = ByteSize(64 * 1024 * 1024);

/// The text the model continues: what it knows about the writing, then the text before the caret.
/// `Debug` shows only its length, so logs never hold what the user wrote.
///
/// ```
/// use typealike_core::inference::Prompt;
///
/// assert_eq!(format!("{:?}", Prompt("Dear Sir".to_owned())), "Prompt(8 chars)");
/// ```
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Prompt(pub String);

impl fmt::Debug for Prompt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Prompt({} chars)", self.0.chars().count())
    }
}

/// The hardware that runs a model, and the interface that drives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Backend {
    /// The CPU of this computer.
    #[default]
    Cpu,
    /// A GPU through Vulkan: NVIDIA, AMD or Intel.
    Vulkan,
    /// An NVIDIA GPU through CUDA.
    Cuda,
    /// The GPU of a Mac through Metal.
    Metal,
}

impl Backend {
    /// The tokens of one prompt and its completion that the model runner keeps on this backend.
    /// Core keeps each prompt in this room with the longest completion. A GPU keeps more, so that
    /// its longer text before the caret fits after the longest preface.
    ///
    /// ```
    /// use typealike_core::inference::{Backend, TokenCount};
    ///
    /// assert_eq!(Backend::Cpu.context_tokens(), TokenCount(4096));
    /// ```
    #[must_use]
    pub fn context_tokens(self) -> TokenCount {
        match self {
            Self::Cpu => TokenCount(4096),
            Self::Vulkan | Self::Cuda | Self::Metal => TokenCount(8192),
        }
    }

    /// Whether the backend runs models in the memory of a graphics card, which other apps such as
    /// games also use: Vulkan and CUDA. The CPU uses the memory of the computer, and Metal shares
    /// it with the CPU.
    ///
    /// ```
    /// use typealike_core::inference::Backend;
    ///
    /// assert!(Backend::Cuda.uses_graphics_card_memory());
    /// assert!(!Backend::Metal.uses_graphics_card_memory());
    /// ```
    #[must_use]
    pub fn uses_graphics_card_memory(self) -> bool {
        match self {
            Self::Vulkan | Self::Cuda => true,
            Self::Cpu | Self::Metal => false,
        }
    }
}

/// The physical cores of the CPU of this computer. A core with two threads counts one time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuCores {
    /// The cores of the fastest kind. On a CPU with one kind of core, every core.
    pub performance: NonZeroUsize,
    /// The cores of slower kinds, such as the efficiency cores of a hybrid CPU.
    pub efficiency: usize,
}

/// Work for the model runner. Each request answers with the [`InferenceEvent`] named in its
/// variant, or with no event when it names none.
#[derive(Debug, Clone, PartialEq)]
pub enum InferenceRequest {
    /// Loads the downloaded `file` in place of the loaded model: [`InferenceEvent::Loaded`].
    Load {
        /// The model file to load.
        file: ModelFile,
        /// The backend that runs the model.
        backend: Backend,
    },
    /// Continues `prompt` with the loaded model: [`InferenceEvent::Completed`], after zero or more
    /// [`InferenceEvent::Partial`]. The added text can also finish the last word of `prompt`. The
    /// runner stops at the first line break that it adds. With a `max_tokens` of zero, the runner
    /// only decodes `prompt`, so that a later prompt that starts with it completes sooner.
    Complete {
        /// The text to continue.
        prompt: Prompt,
        /// The most tokens to add. At this limit, the runner leaves out the last word, which the
        /// limit can cut, unless it ends a sentence or it is the only word.
        max_tokens: TokenCount,
        /// The preference for the words that the writer often writes, if any.
        word_bias: Option<WordBias>,
        /// The preference for the words that the writer wrote after the last words of `prompt`.
        next_word_bias: NextWordBias,
        /// The least likely that the added text can get after its first word, if any. The runner
        /// stops before a token that makes the text less likely, and leaves out the word of that
        /// token.
        min_log_probability: Option<LogProbability>,
        /// What the runner does when the typed letters of the last word of `prompt` look like a
        /// typo.
        typo_check: TypoCheck,
        /// The minimum for the finished word before the last typed space of `prompt`, when the
        /// runner checks that word for a typo and fixes it, as [`TypoCheck::Fix`] does for the last
        /// word. Only that space, or that space and the typed start of the next word, follow it.
        /// `None` when the runner does not check that word.
        finished_word_fix: Option<LogProbability>,
        /// Whether the runner stops at the end of a sentence that it adds.
        sentence_end: SentenceEnd,
        /// The text after the caret on its line, or empty when the caret is at the end of its
        /// line. The added text fills the gap before it: the runner stops when the model starts to
        /// write this text, and ends the added text where the model finds this text most likely
        /// after it.
        line_after: String,
        /// The words of the dictionary that can fix a typo in the typed letters of the last word
        /// of `prompt`.
        dictionary_guesses: DictionaryGuesses,
        /// The end of `prompt` that no record of the suggestion log can hold.
        masked_chars: MaskedChars,
    },
    /// Unloads the loaded model to free its memory.
    Unload,
    /// Reads the free memory of the GPU that runs `backend`: [`InferenceEvent::GpuMemory`].
    ReadGpuMemory {
        /// The backend of the GPU.
        backend: Backend,
    },
}

/// The fewest typed characters of the last word, without the whitespace before them, that the
/// runner fixes for a typo. A shorter word has many other words one edit away.
pub const MIN_FIXED_CHARACTERS: usize = 3;

/// What the runner does with the typed letters of the last word of a prompt. When the model finds
/// them less likely than a minimum, they often hold a typo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TypoCheck {
    /// The runner does not check the typed letters.
    Off,
    /// The runner adds no text when the typed letters are less likely than this minimum.
    Hide(LogProbability),
    /// As [`TypoCheck::Hide`], but the runner fixes the typo when the model expects a word one edit
    /// away. The completion then continues the fixed letters.
    Fix(LogProbability),
    /// As [`TypoCheck::Fix`] when the runner finds a fix, else as [`TypoCheck::Off`]: typed letters
    /// below the minimum without a fix still get text. For letters that start a known word.
    FixOnly(LogProbability),
}

impl TypoCheck {
    /// The check for typed letters that start a known word: a stop without a fix would only ask
    /// again without the rule, so the check keeps only the fix.
    ///
    /// ```
    /// use typealike_core::inference::{LogProbability, TypoCheck};
    ///
    /// let cut = LogProbability(-11.0);
    ///
    /// assert_eq!(TypoCheck::Fix(cut).without_stop(), TypoCheck::FixOnly(cut));
    /// assert_eq!(TypoCheck::Hide(cut).without_stop(), TypoCheck::Off);
    /// ```
    #[must_use]
    pub fn without_stop(self) -> Self {
        match self {
            Self::Off | Self::Hide(_) => Self::Off,
            Self::Fix(min) | Self::FixOnly(min) => Self::FixOnly(min),
        }
    }

    /// The least likely that the typed letters can be, or `None` when the runner does not check
    /// them.
    ///
    /// ```
    /// use typealike_core::inference::{LogProbability, TypoCheck};
    ///
    /// let cut = LogProbability(-11.0);
    ///
    /// assert_eq!(TypoCheck::Fix(cut).min_log_probability(), Some(cut));
    /// assert_eq!(TypoCheck::Off.min_log_probability(), None);
    /// ```
    #[must_use]
    pub fn min_log_probability(self) -> Option<LogProbability> {
        match self {
            Self::Off => None,
            Self::Hide(min) | Self::Fix(min) | Self::FixOnly(min) => Some(min),
        }
    }
}

/// The words that the dictionary offers in place of the typed letters of the last word of a
/// prompt, each one edit away from them. With [`TypoCheck::Fix`], when no token that the model
/// expects fixes the letters, the runner takes the guess that the model finds most likely as the
/// fix, with the same minimum and gap as the fix of a token. `Debug` shows only the number of
/// words, so logs never hold what the user wrote.
///
/// ```
/// use typealike_core::inference::DictionaryGuesses;
///
/// let guesses = DictionaryGuesses(vec!["address".to_owned()]);
///
/// assert_eq!(format!("{guesses:?}"), "DictionaryGuesses(1 words)");
/// ```
#[derive(Clone, PartialEq, Eq, Default)]
pub struct DictionaryGuesses(pub Vec<String>);

impl fmt::Debug for DictionaryGuesses {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "DictionaryGuesses({} words)", self.0.len())
    }
}

/// What the runner does at the end of a sentence that it adds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SentenceEnd {
    /// The runner can add the next sentence on the same line. The least likely that the added
    /// text can get applies to all the added text. Without text after the caret on its line,
    /// the runner also keeps the added text on its line until it adds a word.
    Continue,
    /// The runner stops before a new word after the end of a sentence. A period after a digit, an
    /// initial or an abbreviation such as "Dr." or "e.g." does not end a sentence.
    #[default]
    Stop,
}

/// A preference of the model for the words that the writer often writes: the logits to add to the
/// first token of each word, after a space. The runner prepares each `version` one time, so two
/// biases with the same version hold the same words. `Debug` shows only the version and the
/// number of words, so logs never hold what the user wrote.
#[derive(Clone)]
pub struct WordBias {
    /// Names the words. A new table of words gets a new version.
    pub version: u64,
    /// Each word in the spelling that the writer uses most, with the logits to add to its first
    /// token.
    pub words: Arc<[(String, f32)]>,
}

impl PartialEq for WordBias {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version
    }
}

impl Eq for WordBias {}

impl fmt::Debug for WordBias {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("WordBias")
            .field("version", &self.version)
            .field("words", &self.words.len())
            .finish()
    }
}

/// A preference of the model for the words that the writer wrote after the last words before the
/// caret: the logits to add to the first token of each word, after a space, at the first token
/// that the runner adds. Empty when the writer has no such words. `Debug` shows only the number
/// of words, so logs never hold what the user wrote.
#[derive(Clone, PartialEq, Default)]
pub struct NextWordBias(pub Vec<(String, f32)>);

impl fmt::Debug for NextWordBias {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "NextWordBias({} words)", self.0.len())
    }
}

/// The outcome of an [`InferenceRequest`].
#[derive(Debug, Clone, PartialEq)]
pub enum InferenceEvent {
    /// A model finished loading.
    Loaded {
        /// The file of the request.
        file: ModelFile,
        /// Nothing, or why the model did not load.
        result: Result<(), InferenceError>,
    },
    /// A completion that still runs: the text that it added so far. Each part continues the text
    /// of the part before it.
    Partial(String),
    /// A completion finished: the added text, or why there is none.
    Completed(Result<Completion, InferenceError>),
    /// The free memory of the GPU that runs a backend.
    GpuMemory {
        /// The backend of the request.
        backend: Backend,
        /// The free memory, or why the runner cannot read it: [`InferenceError::BackendUnavailable`]
        /// when no GPU runs the backend.
        result: Result<ByteSize, InferenceError>,
    },
}

/// Text a model added after a prompt.
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    /// The added text, which can be empty.
    pub text: String,
    /// How many tokens the model added.
    pub tokens: TokenCount,
    /// The time from the request to the last token.
    pub duration: Duration,
    /// How likely the model found each word of the added text, in order. A word starts at each
    /// whitespace character after a character that is not whitespace. When the text finishes the
    /// last word of the prompt, the first word also holds how likely the model found the end of
    /// that word, among the texts that agree with the letters that the prompt has of it.
    pub word_log_probabilities: Vec<LogProbability>,
    /// How likely the model found the typed letters of the last word of the prompt, which the
    /// runner writes again before the added text. Zero when the prompt ends without such letters.
    /// When the runner stops for a typo, it holds how likely the letters were up to that point.
    pub typed_log_probability: LogProbability,
    /// The fix of a typo in the typed letters of the last word of the prompt, if any. The added
    /// text then continues the fixed letters, not the prompt.
    pub correction: Option<Correction>,
}

impl Completion {
    /// Whether the completion gives text that a ghost text can show: added text or a fix.
    #[must_use]
    pub fn gives_text(&self) -> bool {
        !self.text.is_empty() || self.correction.is_some()
    }
}

/// A fix of the typed letters at the end of a prompt. `Debug` shows only the lengths, so logs
/// never hold what the user wrote.
///
/// ```
/// use typealike_core::inference::Correction;
///
/// let correction = Correction { typed: " dlei".to_owned(), fixed: " deli".to_owned() };
///
/// assert_eq!(format!("{correction:?}"), "Correction(5 chars → 5 chars)");
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct Correction {
    /// The end of the prompt with the typo: the letters of the last word, with the whitespace
    /// before them.
    pub typed: String,
    /// The text that replaces `typed`.
    pub fixed: String,
}

impl fmt::Debug for Correction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "Correction({} chars → {} chars)",
            self.typed.chars().count(),
            self.fixed.chars().count()
        )
    }
}

/// The natural log of a probability: zero for a certain event, and lower for a less likely one.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct LogProbability(pub f32);

/// Why an inference request failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InferenceError {
    /// The model file is not on disk.
    ModelMissing,
    /// The file is not a model the runner can load.
    ModelInvalid,
    /// The model does not fit in the free memory of the GPU that the backend uses.
    ModelTooLarge,
    /// The backend cannot run here: this build does not include it, or no GPU supports it.
    BackendUnavailable,
    /// No model is loaded.
    NoModel,
    /// The prompt does not fit in the model's context with room for the completion.
    PromptTooLong,
    /// The runner failed while it computed the completion.
    Failed,
    /// A newer completion request for the same sink replaced the request before it finished.
    Superseded,
}

/// Receives inference events. The runner may call it from any thread.
pub type InferenceEventSink = Arc<dyn Fn(InferenceEvent) + Send + Sync>;

/// Loads a language model and completes text with it, without blocking the caller.
pub trait ModelRunner {
    /// Starts `request` and returns at once. Events reach `sink` in the order of the requests.
    /// An [`InferenceRequest::Complete`] can stop the completion that runs for the same `sink`
    /// (the same [`Arc`]), which then answers with [`InferenceError::Superseded`].
    fn submit(&mut self, request: InferenceRequest, sink: &InferenceEventSink);
}
