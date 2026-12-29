//! The records of the suggestion log that the worker writes for each completion. They hold the
//! prompt and the text of the model, so only a build with the `suggestion-log` feature has them.

use std::time::Duration;

use tracing::span::EnteredSpan;
use typealike_core::hub::ModelFile;
use typealike_core::inference::{Backend, Completion, InferenceError, InferenceRequest};
use typealike_core::{SUGGESTION_LOG_TARGET, SuggestionLog};

use super::generation::Stop;

/// The prompt tokens of a completion, the tokens that came from the cache, and the time that the
/// decode of the other tokens took.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Prefill {
    /// The tokens of the last prompt.
    prompt_tokens: usize,
    /// The tokens that the cache kept from an earlier completion when the first prompt decode of
    /// this completion started, or `None` before that decode.
    cached_tokens: Option<usize>,
    duration: Duration,
}

impl Prefill {
    /// Starts the decodes of a prompt of `prompt_tokens`, whose first `cached_tokens` are in the
    /// cache. Only the first prompt of a completion gives the tokens that came from the cache,
    /// because a later prompt of the same completion starts with the tokens that it decoded.
    pub(super) fn start_prompt(&mut self, prompt_tokens: usize, cached_tokens: usize) {
        self.prompt_tokens = prompt_tokens;
        self.cached_tokens.get_or_insert(cached_tokens);
    }

    /// Adds the decode of a batch of the prompt. Its `duration` must end after a read of the
    /// logits: a GPU backend decodes after the decode call returns, and the read waits for it.
    pub(super) fn add_batch(&mut self, duration: Duration) {
        self.duration += duration;
    }

    /// The tokens of the prompt that came from the cache.
    fn cached_tokens(self) -> usize {
        self.cached_tokens.unwrap_or_default()
    }
}

/// How long a completion waited in the queue and took, and its prompt decodes.
#[derive(Debug, Clone, Copy)]
pub(super) struct Timing {
    pub(super) queue_wait: Duration,
    /// The time from the start of the completion to its answer, also for a completion that a
    /// newer request replaced.
    pub(super) duration: Duration,
    pub(super) prefill: Prefill,
}

impl Timing {
    /// The time of the completion after its prompt decodes.
    fn decode(self) -> Duration {
        self.duration.saturating_sub(self.prefill.duration)
    }

    /// The tokens that the completion added in each second after its prompt decodes, or `None`
    /// without that time.
    fn tokens_per_second(self, tokens: u32) -> Option<f64> {
        let seconds = self.decode().as_secs_f64();
        (seconds > 0.0).then(|| f64::from(tokens) / seconds)
    }
}

/// Writes the load of the model of `file` on `backend`, which took `duration`, and its `error`.
pub(super) fn loaded(file: &ModelFile, backend: Backend, duration: Duration, error: Option<&InferenceError>) {
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        repo = %file.repo,
        name = %file.name,
        ?backend,
        duration_ms = milliseconds(duration),
        error = error.map(tracing::field::debug),
        "loaded a model"
    );
}

/// Writes that the worker dropped the model and its context, so that the memory of the next
/// `resource usage` record of the platform is without them.
pub(super) fn unloaded() {
    tracing::info!(target: SUGGESTION_LOG_TARGET, "unloaded the model");
}

/// Writes that the worker freed the context of the model after a time without a request.
pub(super) fn freed_context() {
    tracing::info!(target: SUGGESTION_LOG_TARGET, "freed the context");
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// What the records of the completions keep from one completion to the next.
#[derive(Debug, Default)]
pub(super) struct CompletionLog {
    /// The number of the last completion.
    completions: u64,
    /// The prompt of the last `completed` record, as the record holds it.
    prompt: String,
}

impl CompletionLog {
    /// Starts the span of the next completion, with its number. Each record that the completion
    /// writes while the span is entered names that number, and so do the events of the completion
    /// that the platform gets while the span is entered.
    pub(super) fn start_completion(&mut self) -> EnteredSpan {
        self.completions += 1;
        tracing::info_span!(target: SUGGESTION_LOG_TARGET, "completion", completion = self.completions)
            .entered()
    }

    /// Writes the completion `request` and its `result`, when the log is on. The prompt of each
    /// record is the start of the prompt of the `completed` record before, up to
    /// `prompt_shared_chars` characters, and then `prompt_tail`. A request with a `max_tokens` of
    /// zero only prepares a prompt. When the request has `masked_chars`, the record holds a mask in
    /// place of these characters at the end of the prompt, and of each text of the request and of
    /// the answer, which can repeat them. The next record shares the masked prompt.
    pub(super) fn completed(
        &mut self,
        request: &InferenceRequest,
        result: Result<&(Completion, Stop), &InferenceError>,
        timing: Timing,
    ) {
        if SuggestionLog::of_run().is_on() {
            self.write_completed(request, result, timing);
        }
    }

    fn write_completed(
        &mut self,
        request: &InferenceRequest,
        result: Result<&(Completion, Stop), &InferenceError>,
        timing: Timing,
    ) {
        let InferenceRequest::Complete {
            prompt,
            max_tokens,
            word_bias,
            next_word_bias,
            min_log_probability,
            typo_check,
            finished_word_fix,
            sentence_end,
            line_after,
            dictionary_guesses,
            masked_chars,
        } = request
        else {
            return;
        };
        let logged_prompt = masked_chars.mask_end_of(&prompt.0);
        let shared_chars = shared_start_chars(&logged_prompt, &self.prompt);
        let prompt_tail = logged_prompt.chars().skip(shared_chars).collect::<String>();
        self.prompt = logged_prompt;
        let logged_text = masked_chars.logged_text();
        let logged = |text: &str| logged_text.of(text).into_owned();
        let logged_guesses = dictionary_guesses
            .0
            .iter()
            .map(|guess| logged(guess))
            .collect::<Vec<_>>();
        let logged_next_words = next_word_bias
            .0
            .iter()
            .map(|(word, bias)| (logged(word), bias))
            .collect::<Vec<_>>();
        let completion = result.ok().map(|(completion, _)| completion);
        let correction = completion.and_then(|completion| completion.correction.as_ref());
        let stop = result.ok().map(|(_, stop)| stop);
        let fix_candidate = stop.and_then(|stop| stop.fix_candidate.as_ref());
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            prompt_shared_chars = shared_chars,
            prompt_tail,
            masked_chars = masked_chars.0,
            max_tokens = max_tokens.0,
            min_log_probability = min_log_probability.map(|min| min.0),
            ?typo_check,
            finished_word_fix = finished_word_fix.map(|min| min.0),
            dictionary_guesses = ?logged_guesses,
            ?sentence_end,
            line_after = line_after.as_str(),
            word_bias_version = word_bias.as_ref().map(|bias| bias.version),
            next_words = ?logged_next_words,
            text = completion.map(|completion| logged(&completion.text)),
            tokens = completion.map(|completion| completion.tokens.0),
            queue_wait_ms = milliseconds(timing.queue_wait),
            duration_ms = milliseconds(timing.duration),
            prompt_tokens = timing.prefill.prompt_tokens,
            cached_tokens = timing.prefill.cached_tokens(),
            prefill_ms = milliseconds(timing.prefill.duration),
            decode_ms = milliseconds(timing.decode()),
            tokens_per_second = completion.and_then(|completion| timing.tokens_per_second(completion.tokens.0)),
            word_log_probabilities = completion.map(|completion| {
                tracing::field::debug(
                    completion.word_log_probabilities.iter().map(|word| word.0).collect::<Vec<_>>(),
                )
            }),
            typed_log_probability = completion.map(|completion| completion.typed_log_probability.0),
            correction_typed = correction.map(|correction| logged(&correction.typed)),
            correction_fixed = correction.map(|correction| logged(&correction.fixed)),
            stop = stop.map(|stop| tracing::field::debug(stop.reason)),
            chosen_tokens = stop.map(|stop| stop.chosen_tokens),
            dropped_text = stop.map(|stop| logged(&stop.dropped_text)),
            cut_text = stop.map(|stop| logged(&stop.cut_text)),
            fix_candidate = fix_candidate.map(|fix| logged(&fix.letters)),
            fix_candidate_log_probability = fix_candidate.map(|fix| fix.log_probability.0),
            error = result.err().map(tracing::field::debug),
            "completed"
        );
    }
}

/// The number of characters at the start of `text` that a record takes from `earlier`: those that
/// both start with. Zero when they are less than half of `text`, so that the record of a new
/// session holds its full prompt, and a lost line does not change the prompts of later sessions.
fn shared_start_chars(text: &str, earlier: &str) -> usize {
    let shared = text
        .chars()
        .zip(earlier.chars())
        .take_while(|(character, earlier_character)| character == earlier_character)
        .count();
    if shared * 2 < text.chars().count() {
        0
    } else {
        shared
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::sync::{Arc, Mutex};

    use typealike_core::MaskedChars;
    use typealike_core::inference::{
        Correction, DictionaryGuesses, LogProbability, NextWordBias, Prompt, SentenceEnd, TokenCount,
        TypoCheck,
    };

    use crate::worker::correction::TypoFix;
    use crate::worker::generation::StopReason;

    use super::*;

    /// A made-up secret whose characters are in no other text of a record.
    const SECRET: &str = "ʘɮʢʞ";

    #[derive(Clone, Default)]
    struct WrittenLines(Arc<Mutex<Vec<u8>>>);

    impl io::Write for WrittenLines {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("no writer panics").write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// Writes the completion of each request of `requests` in one log, each with `answer`, and
    /// returns the records.
    fn records_of(requests: &[InferenceRequest], answer: &(Completion, Stop)) -> Vec<String> {
        let lines = WrittenLines::default();
        let writer = lines.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let mut log = CompletionLog::default();
            for request in requests {
                log.write_completed(request, Ok(answer), timing(500, 100));
            }
        });
        let written = lines.0.lock().expect("no writer panics").clone();
        let written = String::from_utf8(written).expect("the records are text");
        written.lines().map(str::to_owned).collect()
    }

    /// A request after `prompt`, whose guesses and next words hold [`SECRET`].
    fn request(prompt: &str, masked_chars: usize) -> InferenceRequest {
        InferenceRequest::Complete {
            prompt: Prompt(prompt.to_owned()),
            max_tokens: TokenCount(4),
            word_bias: None,
            next_word_bias: NextWordBias(vec![(SECRET.to_owned(), 1.0)]),
            min_log_probability: None,
            typo_check: TypoCheck::Off,
            finished_word_fix: None,
            sentence_end: SentenceEnd::Stop,
            line_after: String::new(),
            dictionary_guesses: DictionaryGuesses(vec![SECRET.to_owned()]),
            masked_chars: MaskedChars(masked_chars),
        }
    }

    /// An answer whose texts all hold [`SECRET`].
    fn answer_with_the_secret() -> (Completion, Stop) {
        let completion = Completion {
            text: SECRET.to_owned(),
            tokens: TokenCount(1),
            duration: Duration::ZERO,
            word_log_probabilities: Vec::new(),
            typed_log_probability: LogProbability(0.0),
            correction: Some(Correction {
                typed: SECRET.to_owned(),
                fixed: SECRET.to_owned(),
            }),
        };
        let stop = Stop {
            reason: StopReason::ModelEnd,
            chosen_tokens: 1,
            dropped_text: SECRET.to_owned(),
            cut_text: SECRET.to_owned(),
            fix_candidate: Some(TypoFix {
                token: None,
                letters: SECRET.to_owned(),
                log_probability: LogProbability(0.0),
            }),
        };
        (completion, stop)
    }

    #[test]
    fn record_of_a_request_with_masked_characters_holds_none_of_them() {
        let prompt = format!("App: Shellbox. Text: {SECRET}");

        let records = records_of(&[request(&prompt, 4)], &answer_with_the_secret());

        assert_eq!(
            (
                records.len(),
                records[0].contains(|character| SECRET.contains(character))
            ),
            (1, false)
        );
    }

    #[test]
    fn first_record_after_the_masked_ones_holds_the_whole_typed_text() {
        let requests = [
            request("App: Shellbox. Text: ma", 2),
            request("App: Shellbox. Text: map", 3),
            request("App: Shellbox. Text: mapl", 0),
        ];

        let records = records_of(&requests, &answer_with_the_secret());

        let expected = [
            r#"prompt_shared_chars=0 prompt_tail="App: Shellbox. Text: ••" masked_chars=2"#,
            r#"prompt_shared_chars=23 prompt_tail="•" masked_chars=3"#,
            r#"prompt_shared_chars=21 prompt_tail="mapl" masked_chars=0"#,
        ];
        let holds_expected = records
            .iter()
            .zip(expected)
            .map(|(record, expected)| record.contains(expected))
            .collect::<Vec<_>>();
        assert_eq!(holds_expected, [true; 3], "{records:#?}");
    }

    fn timing(duration_ms: u64, prefill_ms: u64) -> Timing {
        let mut prefill = Prefill::default();
        prefill.start_prompt(100, 70);
        prefill.add_batch(Duration::from_millis(prefill_ms));
        Timing {
            queue_wait: Duration::ZERO,
            duration: Duration::from_millis(duration_ms),
            prefill,
        }
    }

    #[test]
    fn cached_tokens_are_the_tokens_that_the_cache_kept_also_when_the_decodes_stopped_early() {
        let mut stopped = Prefill::default();

        stopped.start_prompt(702, 0);

        assert_eq!(stopped.cached_tokens(), 0);
    }

    #[test]
    fn later_prompt_of_the_same_completion_keeps_the_cached_tokens_of_its_first_prompt() {
        let mut prefill = Prefill::default();

        prefill.start_prompt(90, 80);
        prefill.add_batch(Duration::from_millis(5));
        prefill.start_prompt(100, 90);

        assert_eq!((prefill.prompt_tokens, prefill.cached_tokens()), (100, 80));
    }

    #[test]
    fn tokens_per_second_count_only_the_time_after_the_prompt_decodes() {
        let cases = [(timing(500, 100), Some(50.0)), (timing(100, 100), None)];

        let rates = cases.map(|(timing, _)| timing.tokens_per_second(20));

        assert_eq!(rates, cases.map(|(_, rate)| rate));
    }

    #[test]
    fn logged_prompt_takes_the_shared_start_only_when_it_is_at_least_half_of_the_prompt() {
        let earlier = "Notas: café con leche";
        let cases = [("Notas: café con pan", 16), ("Notas: otra cosa", 0), ("", 0)];

        let shared = cases.map(|(prompt, _)| shared_start_chars(prompt, earlier));

        assert_eq!(shared, cases.map(|(_, expected)| expected));
    }
}
