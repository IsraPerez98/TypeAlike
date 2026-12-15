//! Replays a suggestion log, and measures for each section of the prompt how much it raises the
//! log probability of the word that the user really typed next.
//!
//! ```text
//! cargo run --release -p typealike_llm --example replay_eval -- \
//!     MODEL.gguf --log suggestions.jsonl [--out SCORES.jsonl] [--max-rows N] [--seed N] \
//!     [--apps APP,APP]
//! ```
//!
//! The log holds what the user wrote. The eval reads it only from `--log`, and it writes no text of
//! the log: the report gives only counts, app names and numbers, and `--out` only ids, variant
//! names and numbers.
//!
//! - It rebuilds the prompt of each `completed` record (`docs/llm.md`, "Suggestion log"). The app
//!   of a request is the app of the last `read the field` record before it. A log of Windows has
//!   no such record, so each of its rows has the app `(unknown)`.
//! - A key request has a `max_tokens` above 0. Its typed text is the text after the last heading of
//!   its prompt. A row is a key request whose typed text ends with a space.
//! - The text that the user typed next is the longest typed text of the later key requests in the
//!   same app that starts with the typed text of the row. The next word is the first word of the
//!   rest, without the signs at its end, when a space or a sign comes after it.
//! - Of the rows with the same typed text and next word, only the last one stays.
//! - `--apps` keeps the rows of these apps. `--max-rows` keeps that many rows at random, with
//!   `--seed` (default: 0).
//! - The variants of each row are the whole prompt, and a copy without each section of the preface
//!   that the prompt has: `screen` (the lines below and above the field and the last line above it
//!   together), `previous_app`, `examples` (the earlier writing), `clipboard`, `last_line` (only
//!   the second copy of the last line above the field) and `after_caret`.
//! - The gain of a section is the log probability of the next word with the whole prompt less the
//!   log probability without the section. The report gives, for each section and for all apps and
//!   each app, the rows, the mean gain with its 95% interval, and the rows where the section raises
//!   (`up`) or lowers (`down`) the log probability.
//! - `--out` gets one JSON line for each scored variant (`id`, `variant`, `log_probability`,
//!   `prompt_tokens`) after each row, so a stopped run keeps the rows that it finished. The `id`
//!   is the line of the `completed` record in the log.

#[path = "../prompt_eval/likelihood.rs"]
mod likelihood;
mod rows;
mod sections;
mod suggestion_log;
mod summary;

use std::fs::File;
use std::io::{self, BufReader, BufWriter, Write};
use std::path::PathBuf;

use anyhow::{Context, bail};
use typealike_core::inference::TokenCount;

use crate::likelihood::{Continuation, Measured};
use crate::rows::{Row, find_rows, keep_apps, pick_rows};
use crate::sections::{Variant, variants};
use crate::suggestion_log::read_log;
use crate::summary::{Counts, ScoredRow, write_report};

const USAGE: &str =
    "usage: replay_eval MODEL.gguf --log PATH [--out FILE] [--max-rows N] [--seed N] [--apps APP,APP]";
/// The context of a graphics card backend (`Backend::context_tokens`), which holds each prompt
/// that the app builds.
const CONTEXT_TOKENS: TokenCount = TokenCount(8192);
/// The rows between two lines of progress on stderr.
const PROGRESS_ROWS: usize = 25;

#[derive(Debug, PartialEq, Eq)]
struct Arguments {
    model: PathBuf,
    log: PathBuf,
    out: Option<PathBuf>,
    max_rows: Option<usize>,
    seed: u64,
    /// The apps whose rows stay, or none for each app.
    apps: Vec<String>,
}

impl Arguments {
    /// Returns the arguments after the program name, or `None` when they do not follow [`USAGE`].
    fn parse(arguments: &[String]) -> Option<Self> {
        let [model, options @ ..] = arguments else {
            return None;
        };
        let mut log = None;
        let mut parsed = Self {
            model: PathBuf::from(model),
            log: PathBuf::new(),
            out: None,
            max_rows: None,
            seed: 0,
            apps: Vec::new(),
        };
        for pair in options.chunks(2) {
            let [flag, value] = pair else {
                return None;
            };
            match flag.as_str() {
                "--log" => log = Some(PathBuf::from(value)),
                "--out" => parsed.out = Some(PathBuf::from(value)),
                "--max-rows" => parsed.max_rows = Some(value.parse().ok()?),
                "--seed" => parsed.seed = value.parse().ok()?,
                "--apps" => parsed.apps = value.split(',').map(|app| app.trim().to_owned()).collect(),
                _ => return None,
            }
        }
        parsed.log = log?;
        Some(parsed)
    }
}

/// Scores each variant of each of `rows` with `measure`, writes each score to `out` after each
/// row, and returns the scored rows and the count of failed measures.
fn score_rows(
    rows: &[Row],
    measure: &mut dyn FnMut(&Continuation) -> anyhow::Result<Measured>,
    out: &mut dyn Write,
) -> anyhow::Result<(Vec<ScoredRow>, usize)> {
    let mut scored = Vec::new();
    let mut failed_measures = 0;
    for (index, row) in rows.iter().enumerate() {
        let mut log_probabilities = Vec::new();
        for (variant, prompt) in variants(&row.prompt) {
            let continuation = Continuation {
                prompt,
                text: row.target.clone(),
            };
            let measured = match measure(&continuation) {
                Ok(measured) => measured,
                Err(error) => {
                    failed_measures += 1;
                    writeln!(
                        io::stderr(),
                        "row {} {}: cannot measure: {error:#}",
                        row.id,
                        variant.name()
                    )?;
                    continue;
                }
            };
            let Some(log_probability) = measured.log_probability else {
                continue;
            };
            let score = serde_json::json!({
                "id": row.id,
                "variant": variant.name(),
                "log_probability": log_probability,
                "prompt_tokens": measured.prompt_tokens,
            });
            writeln!(out, "{score}")?;
            log_probabilities.push((variant, log_probability));
        }
        out.flush()?;
        scored.extend(scored_row(row, log_probabilities));
        if (index + 1) % PROGRESS_ROWS == 0 {
            writeln!(io::stderr(), "scored {} of {} rows", index + 1, rows.len())?;
        }
    }
    Ok((scored, failed_measures))
}

/// Returns the scores of `row`, or `None` without a score of the whole prompt.
fn scored_row(row: &Row, log_probabilities: Vec<(Variant, f64)>) -> Option<ScoredRow> {
    let (full, removed): (Vec<_>, Vec<_>) = log_probabilities
        .into_iter()
        .partition(|(variant, _)| *variant == Variant::Full);
    let &(_, full) = full.first()?;
    Some(ScoredRow {
        app: row.app.clone(),
        full,
        removed,
    })
}

fn main() -> anyhow::Result<()> {
    // SAFETY: no other thread runs yet.
    unsafe { typealike_llm::disable_metal_residency_sets() };
    let arguments = std::env::args().skip(1).collect::<Vec<_>>();
    let Some(arguments) = Arguments::parse(&arguments) else {
        bail!("{USAGE}");
    };
    let log =
        File::open(&arguments.log).with_context(|| format!("cannot open {}", arguments.log.display()))?;
    let log = read_log(BufReader::new(log)).context("cannot read the log")?;
    let mut rows = find_rows(&log.requests);
    let rows_found = rows.len();
    keep_apps(&mut rows, &arguments.apps);
    if let Some(max_rows) = arguments.max_rows {
        pick_rows(&mut rows, max_rows, arguments.seed);
    }
    let mut out: Box<dyn Write> = match &arguments.out {
        Some(path) => Box::new(BufWriter::new(
            File::create(path).with_context(|| format!("cannot create {}", path.display()))?,
        )),
        None => Box::new(io::sink()),
    };

    let (scored, failed_measures) = if rows.is_empty() {
        (Vec::new(), 0)
    } else {
        likelihood::with_model(&arguments.model, CONTEXT_TOKENS, |measure| {
            score_rows(&rows, measure, &mut *out)
        })?
    };

    let counts = Counts {
        key_requests: log.requests.len(),
        bad_lines: log.bad_lines,
        lost_prompts: log.lost_prompts,
        rows_found,
        rows_picked: rows.len(),
        failed_measures,
    };
    write_report(&mut io::stdout().lock(), &counts, &scored)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_owned).collect()
    }

    fn row(target: &str) -> Row {
        Row {
            id: 4,
            app: "Chatter".to_owned(),
            prompt: "I type.\nText on my clipboard: “Slip 14”\n\nThe part of my writing that I am typing now:\nAhoy "
                .to_owned(),
            target: target.to_owned(),
        }
    }

    /// Measures -1 for a prompt with the clipboard and -3 for a prompt without it.
    fn measure_by_clipboard() -> impl FnMut(&Continuation) -> anyhow::Result<Measured> {
        |continuation| {
            let has_clipboard = continuation.prompt.contains("clipboard");
            Ok(Measured {
                prompt_tokens: 12,
                log_probability: Some(if has_clipboard { -1.0 } else { -3.0 }),
            })
        }
    }

    #[test]
    fn parse_reads_each_option() {
        let parsed = Arguments::parse(&arguments(
            "model.gguf --log in.jsonl --out out.jsonl --max-rows 40 --seed 3 --apps Chatter,Inkpad",
        ));

        assert_eq!(
            parsed,
            Some(Arguments {
                model: PathBuf::from("model.gguf"),
                log: PathBuf::from("in.jsonl"),
                out: Some(PathBuf::from("out.jsonl")),
                max_rows: Some(40),
                seed: 3,
                apps: vec!["Chatter".to_owned(), "Inkpad".to_owned()],
            })
        );
    }

    #[test]
    fn parse_needs_the_log_and_known_options_with_values() {
        let cases = [
            "model.gguf",
            "model.gguf --log",
            "model.gguf --log in.jsonl --top 3",
        ];

        let parsed = cases.map(|case| Arguments::parse(&arguments(case)));

        assert_eq!(parsed, [None, None, None]);
    }

    #[test]
    fn score_rows_scores_the_whole_prompt_and_each_removed_section() {
        let rows = [row("matey")];

        let (scored, failed_measures) =
            score_rows(&rows, &mut measure_by_clipboard(), &mut io::sink()).expect("no write fails");

        assert_eq!(
            (scored, failed_measures),
            (
                vec![ScoredRow {
                    app: "Chatter".to_owned(),
                    full: -1.0,
                    removed: vec![(Variant::Clipboard, -3.0)],
                }],
                0
            )
        );
    }

    #[test]
    fn scores_hold_only_ids_variants_and_numbers() {
        let rows = [row("matey")];
        let mut out = Vec::new();

        score_rows(&rows, &mut measure_by_clipboard(), &mut out).expect("no write fails");

        let lines = String::from_utf8(out)
            .expect("the scores are UTF-8")
            .lines()
            .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("each line is JSON"))
            .collect::<Vec<_>>();
        assert_eq!(
            lines,
            [
                serde_json::json!({"id": 4, "variant": "full", "log_probability": -1.0, "prompt_tokens": 12}),
                serde_json::json!({"id": 4, "variant": "clipboard", "log_probability": -3.0, "prompt_tokens": 12}),
            ]
        );
    }

    #[test]
    fn row_without_a_score_of_the_whole_prompt_is_not_scored() {
        let rows = [row("matey")];
        let mut measure = |_: &Continuation| -> anyhow::Result<Measured> { bail!("the prompt is too long") };

        let (scored, failed_measures) =
            score_rows(&rows, &mut measure, &mut io::sink()).expect("no write fails");

        assert_eq!((scored, failed_measures), (Vec::new(), 2));
    }
}
