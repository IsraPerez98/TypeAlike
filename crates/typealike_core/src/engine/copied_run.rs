//! Finds what the suggestion of a completion copied from its prompt, for the suggestion log.

use std::ops::Range;

use crate::inference::Completion;
use crate::log_facts::{CopiedRun, LogFact, PromptPart, SuggestionCopy};
use crate::prompt::{LABELS, PLACE_PART_LABELS, PLACE_VALUE_START};

use super::Engine;
use super::preface_facts::PrefaceContents;
use super::suggestion::{is_word_character, word_spans, words};

/// The fewest words of a run that count as a copy. Most texts share shorter runs by chance.
const MIN_COPIED_WORDS: usize = 3;

/// The words of a preface that a suggestion can copy.
pub(super) struct CopySources {
    /// The words of each part, in lowercase.
    parts: Vec<(PromptPart, Vec<String>)>,
    writer_name: Vec<String>,
    window_title: Vec<String>,
}

impl CopySources {
    pub(super) fn of(contents: &PrefaceContents) -> Self {
        let words_of = |text: &str| words(text).collect::<Vec<_>>();
        let writer_name = contents
            .parts
            .iter()
            .find(|(part, _)| *part == PromptPart::WriterName)
            .map_or_else(Vec::new, |(_, name)| words_of(name));
        let window_title = contents.window_title.as_deref().map_or_else(Vec::new, words_of);
        let labels = LABELS.iter().map(|label| (PromptPart::Label, words_of(label)));
        let parts = contents.parts.iter().map(|(part, text)| (*part, words_of(text)));
        Self {
            parts: labels
                .chain([(PromptPart::WindowTitle, window_title.clone())])
                .chain(parts)
                .collect(),
            writer_name,
            window_title,
        }
    }

    /// Returns what `suggestion`, a text after `text_before`, copied from the prompt, if anything.
    fn copy_in(&self, suggestion: &str, text_before: &str) -> Option<(Option<CopiedRun>, Vec<PromptPart>)> {
        let suggested = words(suggestion).collect::<Vec<_>>();
        let before = (
            PromptPart::TextBeforeCaret,
            words(text_before).collect::<Vec<_>>(),
        );
        let sources = || self.parts.iter().chain([&before]);
        let longest = sources()
            .map(|(_, source)| longest_shared_run(&suggested, source))
            .reduce(longer_run)
            .filter(|run| run.len() >= MIN_COPIED_WORDS);
        let run = longest.map(|run| CopiedRun {
            words: run.len(),
            chars: chars_of_words(suggestion, &run),
            parts: parts_with(sources(), &suggested[run]),
        });
        let whole_copies = [
            (PromptPart::WriterName, holds_run(&suggested, &self.writer_name)),
            (PromptPart::WindowTitle, holds_run(&suggested, &self.window_title)),
            (PromptPart::Label, holds_place_label(suggestion)),
        ]
        .into_iter()
        .filter_map(|(part, is_copied)| is_copied.then_some(part))
        .collect::<Vec<_>>();
        (run.is_some() || !whole_copies.is_empty()).then_some((run, whole_copies))
    }
}

/// Returns the parts of `sources` that hold the words of `run`, each once.
fn parts_with<'sources>(
    sources: impl Iterator<Item = &'sources (PromptPart, Vec<String>)>,
    run: &[String],
) -> Vec<PromptPart> {
    let mut parts = sources
        .filter(|(_, source)| holds_run(source, run))
        .map(|(part, _)| *part)
        .collect::<Vec<_>>();
    parts.dedup();
    parts
}

/// Returns the place in `suggested` of the first longest run of words that `source` also holds.
fn longest_shared_run(suggested: &[String], source: &[String]) -> Range<usize> {
    (0..suggested.len())
        .flat_map(|start| {
            (0..source.len()).map(move |place| {
                let shared = suggested[start..]
                    .iter()
                    .zip(&source[place..])
                    .take_while(|(word, copied)| word == copied)
                    .count();
                start..start + shared
            })
        })
        .reduce(longer_run)
        .unwrap_or_default()
}

/// Returns the longer run, and `first` when both have the same length.
fn longer_run(first: Range<usize>, second: Range<usize>) -> Range<usize> {
    if second.len() > first.len() { second } else { first }
}

fn holds_run(source: &[String], run: &[String]) -> bool {
    !run.is_empty() && source.windows(run.len()).any(|window| window == run)
}

/// The characters of `text` from the first to the last word of `run`.
fn chars_of_words(text: &str, run: &Range<usize>) -> usize {
    let spans = word_spans(text).collect::<Vec<_>>();
    let copied = spans.get(run.clone()).and_then(|copied| {
        let ((start, _), (_, end)) = (copied.first()?, copied.last()?);
        text.get(*start..*end)
    });
    copied.map_or(0, |copied| copied.chars().count())
}

/// Whether `text` holds the label of a part of the place line with its colon, such as "Title: ".
/// Without the colon, the label is a usual word.
fn holds_place_label(text: &str) -> bool {
    PLACE_PART_LABELS.iter().any(|label| {
        text.match_indices(&format!("{label}{PLACE_VALUE_START}"))
            .any(|(index, _)| !text[..index].ends_with(is_word_character))
    })
}

/// Returns `completion` with the letters of the word that it finishes: the fixed word, or the
/// letters at the end of `text_before` when the completion goes on with a letter.
fn whole_suggestion(completion: &Completion, text_before: &str) -> String {
    let word_start = match &completion.correction {
        Some(correction) => correction.fixed.as_str(),
        None if completion.text.starts_with(is_word_character) => {
            let other_end = text_before.trim_end_matches(is_word_character).len();
            &text_before[other_end..]
        }
        None => "",
    };
    format!("{word_start}{}", completion.text)
}

impl Engine {
    /// Notes what `completion`, the answer to the newest request, copied from its prompt, while the
    /// suggestion log is on.
    pub(super) fn note_copy(&mut self, completion: &Completion) {
        let Some(request) = self
            .logged_request
            .as_ref()
            .filter(|_| !completion.text.is_empty())
        else {
            return;
        };
        let suggestion = whole_suggestion(completion, &request.text_before);
        let copy = request.preface.sources.copy_in(&suggestion, &request.text_before);
        self.log_facts.extend(copy.map(|(run, whole_copies)| {
            LogFact::SuggestionCopy(SuggestionCopy {
                preface: request.preface.number,
                suggested_words: words(&suggestion).count(),
                run,
                whole_copies,
            })
        }));
    }
}
