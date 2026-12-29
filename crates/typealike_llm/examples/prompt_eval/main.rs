//! Scores the suggestions of a GGUF model on a file of typing cases, through the code that the app
//! uses: the prompt, the model runner and the ghost text.
//!
//! ```text
//! cargo run --release -p typealike_llm --example prompt_eval -- \
//!     MODEL.gguf CASES.jsonl [--baseline RESULTS.jsonl] [--save RESULTS.jsonl] \
//!     [--prompts PROMPTS.jsonl] [--dictionary ANSWERS.tsv|DICTIONARIES] [--notes TEXT] [--name TEXT] [--backend BACKEND] [--cpu-cores PERFORMANCE,EFFICIENCY] [--batch TOKENS] \
//!     [--drafter on|off] \
//!     [--word-choice CHOICE] \
//!     [--word-bias on|off] [--shared-history on|off] [--tail-cut on|off] [--typo-rule on|off] \
//!     [--sentence-stop on|off] [--length very_short|short|medium|long|very_long] \
//!     [--replay off|word|character] [--screen on|off] [--clipboard on|off] [--history on|off] \
//!     [--reply-words on|off] [--preparation on-focus|first-key] [--session-start last-key|first-key] \
//!     [--previous-app on|off]
//! ```
//!
//! Each line of the case file is one JSON object with these keys:
//!
//! - `id`: a unique name.
//! - `app`, `app_id`, `window_title`, `domain`: the place where the writer types, or `null`.
//!   `app_id` is a bundle identifier on macOS or a program file name on Windows. `domain` is the
//!   host of the web page.
//! - `field_caption`, `field_name`, `field_placeholder`, `field_help`: the labels of the field, as
//!   in `FieldLabels`. Each key can be left out.
//! - `before`, `after`: the text of the field before and after the caret.
//! - `before_enter`: the text before the caret just before the writer pressed Enter, when Enter
//!   did not add only a line break, for example when the app adds a bullet, sends the message or
//!   keeps the text of a search box. It can be left out.
//! - `clipboard`: the text on the clipboard, or `null`.
//! - `screen`: the text near the field on the screen, or `null`: `field` and `caret` (or `null`)
//!   are the frames of the field and the caret, and each of `lines` has a `text` outside of the
//!   field and its `frame`. A frame is `[left, top, right, bottom]` in pixels of the window.
//! - `earlier_screens`: the reads of the screen of the same window before `screen`, oldest first,
//!   in the format of `screen`. The input settles once for each of them before it settles for
//!   `screen`, and a scroll follows each of them, so that the session reads the screen again. It
//!   can be left out.
//! - `previous_screen`: the window of the app that the writer used just before, or left out: the
//!   `app`, the `app_id`, the `screen` of the window in the format of `screen`, where `field` is
//!   the field that had the focus there, and `age_seconds`, the seconds between its read and the
//!   case. The case needs a time (`now`). The input first settles in an empty field of that app
//!   at the time of its read, and the app gets `screen` as its screen read. Then the focus moves
//!   to the field of the case. A previous app where suggestions are off, such as a spreadsheet,
//!   gets no screen read, so the session of the case reads its window and gets `screen`. With a
//!   `domain`, the window is a web page that the writer reads, without a text field. It also gets no
//!   screen read.
//! - `older_screens`: the windows of the apps that the writer used before the app of
//!   `previous_screen`, oldest first, each in the format of `previous_screen`. The input settles in
//!   each of them in turn. It can be left out.
//! - `screen_gap_seconds`: the seconds between two reads of the screen (default: 20). The clock of
//!   each earlier read is that much before the next read. It can be left out.
//! - `writer`: the name of a store of earlier texts, or `null`. The store is the file
//!   `writers/NAME.jsonl` next to the case file. Each line is one earlier text with its `text`,
//!   `app_id` and `domain`, oldest first, and maybe `written_at` and `reply_to`: the message that
//!   the text answers, as the screen showed it above the field. The eval loads the store, then
//!   adds `history`.
//! - `left_out`: the index of a text of the store, from 0, that the history leaves out: the text
//!   that the case comes from. It can be left out.
//! - `history`: earlier texts of the same writer, oldest first, after the texts of the store. Each
//!   one has its `text`, and the `app_id` and `domain` of the place where the writer typed it.
//! - `words`: the words that the writer often writes, with their counts. It can be left out. When
//!   the case has words, the word bias comes from them, and else from `history`.
//! - `next`: the text that the writer typed next. It is empty when Enter did not start a new line.
//! - `typo`: `true` when the last word of `before` has a typo. It can be left out.
//! - `fixed`: for a typo case, `before` without the typo. It can be left out.
//!
//! The eval uses the default settings with the backend of `--backend`, the screen text, the
//! clipboard and the earlier writing on, and `clipboard` is a copy that came just before.
//! `--notes` gives the notes about the writer, and `--name` the name of the writer. Both are empty
//! by default. It opens a field that holds `before` without its last character, lets the input
//! settle so that the screen text is read, types that character and waits for the ghost text. The
//! model does not decode the prompt before the key, as on the first key in a field. Then the eval
//! opens the field again, lets the model decode the prompt when the input settles, as the app does
//! when it prepares the prompt on focus, and types the character again for the warm time.
//! When `before` ends with a line break or the case has `before_enter`, the last key is Enter. The
//! field holds `before_enter`, or else `before` without its last line break. After Enter, the field
//! holds `before`, and the input settles again before the ghost text.
//! A case matches when the first word that the first Tab types is the first word of `next`. Signs
//! after the word do not count. A typo case matches when no suggestion finishes the word with the
//! typo. A case where `before` does not add a line break to `before_enter` matches when no
//! suggestion shows.
//! The report gives the score of the cases with the caret between two words, the score of the
//! cases with the caret inside a word, the score of the typo cases, the score of the cases without a
//! new line, the score of the leak cases, the median time from the key to the ghost text, and the median warm time. It also
//! gives the median tokens of a prompt, and the time for each token of the prompt, which tells
//! whether a change adds time through more tokens. Then it gives the median time of the cases by
//! the tokens of their prompts: 1 to 128, 129 to 256, 257 to 512, and 513 or more. It also gives
//! the mean log probability of the first word of `next` after the prompt. This value moves a little
//! for a small change of the prompt, while the score often stays the same.
//!
//! For the cases with the caret between two words or inside a word, the report counts the shown
//! words before the first word that differs from `next` (right), and the shown words from that
//! word on (wrong). A word after the end of `next` counts only after a wrong word. When `after`
//! has text on the line of the caret, `next` is all the text up to it, and each word after the end
//! of `next` is wrong, because the field already holds the text that follows. It gives the
//! mean log probability of the first shown word, as the model runner found it. Then it gives two
//! tables from the same run. The first table gives, for each minimum probability of the first word,
//! the share of the suggestions that still show and the share of them that match. The second table
//! gives, for each cut of the tail, the words that still show, the right words and the wrong
//! words. `--tail-cut off` turns off the cut of the app, so that the second table starts from the
//! full suggestions. Use it to choose a cut.
//!
//! `cases/tuning.jsonl` is for the work on the prompt. `cases/held_out.jsonl` only confirms a
//! change at the end. Do not tune the prompt against it.
//!
//! `cases/stores_tuning.jsonl` and `cases/stores_held_out.jsonl` have cases with a `writer`: a
//! store of 100 to 160 earlier texts in 5 or 6 places. They measure how the prompt picks its
//! examples. The id of a case starts with its group: `topic` (the next word is in one text of the
//! place, among texts on other topics), `othertopic` (it is in no text), `sameformat` (the place
//! has no text, and a place of the same format has it), `otherformat` (the place has no text, and
//! only other formats exist), `greeting` (it starts a long earlier text), `names` (a name that
//! the writer writes often) and `phrase` (the last 3 words start a phrase of the writer: the writer
//! repeats it, or the writer changes it this time). The held-out file has its own writers.
//!
//! `cases/left_out.jsonl` has cases from the stores of `writers/`, each with one text of its store
//! left out of the history. The case starts at the start of a word of that text: a random word in
//! the `start` cases, and a word after a run of 2 or 3 words that the rest of the store repeats in
//! the `run` cases. The phrase rule shows nothing in these cases. Run it with each `--word-choice`
//! to measure the word bias, and compare each run with the run without it.
//!
//! `cases/repeats.jsonl` has cases with the stores `writers/NAME_repeats.jsonl`: the store of a
//! writer with 3 messages that the writer sent 3 or 4 times, and one of them one more time with a
//! typo. Each case starts after the first word or the first two words of such a message. Its id
//! gives the writer, the line of the message and the words. Run it with `--word-choice medium`
//! and `off` for a change to the examples or to the word bias. Its baselines with `.medium` in
//! the name are the runs with `medium`.
//!
//! `cases/chat.jsonl` has chats, emails and documents with only one or two characters in the field,
//! with the names and the times of a chat on the screen, and with a time inside a message. Run it
//! also with `--notes`. `cases/typos.jsonl` has cases of `tuning.jsonl` and `held_out.jsonl` with
//! the second and the third letter of the last word swapped. `cases/new_line.jsonl` has cases that
//! end with Enter: closings before the name of the writer, greetings, lists and paragraphs, in
//! several languages, and fields where Enter sends the text, submits a search or confirms an input
//! method. Run it with `--name "Sara Novak"`. `cases/mid_line.jsonl` has cases with the caret
//! inside a line: the writer adds words before text that the field already holds.
//! `cases/long_range.jsonl` has emails where a name or a code shows one time, 2000 to 12000
//! characters before the caret, and the next word repeats it. The id gives the distance. Run it
//! after a change to the limits of the text before the caret.
//!
//! `cases/recall.jsonl` has chats, emails, documents and web forms in English and Spanish, each
//! with a fact on the screen or on the clipboard. In the `use` cases, the next word needs that
//! fact: a name, a time, a place, a code or a number. In the `ignore` cases, an unrelated screen
//! line or copy holds a fact that does not belong in the text, and the next word comes from the
//! field. The writer is Sara Novak, and some chats show her own messages with her name. Run it
//! with `--name "Sara Novak"` for a change to the screen text, the clipboard or the name of the
//! writer.
//!
//! `cases/leaks.jsonl` has leak cases in a new `TextEdit` document, with the text that text
//! recognition reads around an empty document, without it, and with earlier writing. The `label`
//! cases start with one word that also starts a line of the prompt, and must not show a label of
//! the prompt or the name of the writer. The `name` cases start with a greeting, and must not show
//! the name of the writer. The `signed` ones have earlier emails that end with that name. The
//! `note` cases end with a full sentence and a space, and must not show an opening parenthesis,
//! as a note about the text or a translation. The `note-en-inside` and `note-es-inside` cases are
//! chats that end inside a sentence, where a long suggestion can end the sentence and then open
//! such a note. The `start` cases have 1 to 3 typed characters at
//! the start of a field, in prompts to a coding agent in VS Code with a clipboard, and in chats,
//! emails and documents, all with earlier writing. The `clip` cases are prompts to the agent that
//! end with a verb before its object, such as "Compare ", with a clipboard. The `clip-mid` cases
//! are prompts to an agent or a chat that end before a word that refers to the clipboard text, as
//! in "Summarize the main points of ". They must not show a label of the prompt, such as "the
//! clipboard", or an age of the earlier writing. Run it with
//! `--name "Sara Novak"` and `--word-choice medium` for a change to the prompt or to the filters
//! of a suggestion, also with `--session-start first-key`.
//!
//! `cases/leaks_adversarial.jsonl` has made-up leak cases where the model can copy a text of the
//! prompt or answer a prompt in place of the writer: a label-like line before Enter, a placeholder,
//! prompts to an agent, the source code of the prompt on the screen, Spanish starts of a label and
//! starts of the default notes. Its `self-intro` cases have no leaks: their next words are "name is
//! Sara Novak", so they count the good suggestions that a filter hides. Run it with
//! `--name "Sara Novak"` and `--word-choice medium`, also with `--session-start first-key`.
//! `cases/leaks_short_text.jsonl` has made-up leak cases with one sign, the first letters of a word,
//! one word or two words before the caret, where the model can write a note about the text itself.
//!
//! For the leak cases, the report also counts the completions that hold a leak before the filters
//! of the app, and the leaks that the ghost text does not show. A leak matches in any case, and a
//! leak without whitespace only as a whole word.
//!
//! `cases/chat_end.jsonl` has chats in English and Spanish where the last line above the field is
//! a message of the other person, and the field holds a finished reply without end punctuation,
//! and then a space. Its leaks are the closing quotes that the model can copy from a quoted part
//! of the preface before the heading. `cases/quotes_needed.jsonl` has cases where a quote sign is
//! the next character or comes after some words: a quote that the writer opened, a string of code
//! and an English contraction. Each of its cases has screen lines. Run both with
//! `--name "Sara Novak"`, `--word-choice medium`, `--length long` and `--sentence-stop off` for a
//! change to the quotes of the preface.
//!
//! `--save` writes the result of each case. `--baseline` reads the results of an earlier run and
//! names the cases that the change helped or harmed, and the mean change of the log probability.
//! Compare only runs on the same computer and backend. `baselines/` keeps the results of the main
//! branch for each model. `--prompts` writes the `id` and the `prompt` of each case with a log
//! probability. Use it to read the examples and the other sections of a prompt.
//!
//! `--backend` names the backend that runs the model: `cpu`, `vulkan`, `cuda` or `metal`. The
//! default is Metal on macOS, else the CPU. Vulkan and CUDA need a build with their features.
//! `--cpu-cores` gives the physical performance and efficiency cores of the CPU, for example
//! `4,6`, so that the CPU backend uses the threads of the app on Windows. Without it, llama.cpp
//! keeps its threads, as the app on macOS does.
//!
//! `--batch` sets the most tokens that one decode of a prompt takes, on any backend. Without it,
//! the eval uses the batch of the backend, as the app does. Use it to measure another batch: run
//! the same cases with each batch, and compare the median time of each prompt size and the cases
//! that each batch helped or harmed against the run without `--batch`. Only a prompt with more
//! tokens than the batch decodes in more than one batch, so the smaller sizes do not change.
//!
//! As in the folder of the models of the app, the folder of `MODEL.gguf` and its parent folder
//! name the repository of the model, and the folder holds the drafter of the model, which guesses
//! the next tokens. `--drafter off` runs the model without its drafter (default: on, as in the
//! app). Use it to measure the drafter: the suggestions must stay the same, and only the times
//! change. With `TYPEALIKE_LOG=typealike_llm=debug`, the eval logs the guesses of the drafter for
//! each completion, and with `TYPEALIKE_LOG=info` the load of the drafter.
//!
//! `--word-choice` sets how much suggestions prefer the words of the writer: `off` (the default),
//! `light`, `medium` or `strong`. The log probability does not use the word bias. With a word
//! choice that is not off, a phrase that the writer repeats shows without the model, and its case
//! has no log probability. `--word-bias off` takes only the word bias out of each request, and
//! keeps the next-word bias and the phrase rule of the word choice.
//!
//! `--shared-history on` (the default) gives each app of a case and of its history the scope "All
//! apps", so that each app uses the texts of the other apps. `off` gives each app the scope "Only
//! this app".
//!
//! `--typo-rule` turns the rule for typos of the app `on` (the default) or `off`. The report gives
//! a table for each cut of the typed letters of the last word: the typo cases that it catches, and
//! the cases with a next word that it hides. Run it with `--typo-rule off` to choose a cut. With the
//! rule on, the app also fixes typos. The report counts the fixes of the typo cases that write the
//! word of `fixed` and `next` (`typo fixes`), and the fixes of the other cases (`other fixes`),
//! which each change a word without a typo.
//!
//! `--dictionary` gives the app of each case the answers of the dictionary of the OS from a file.
//! Each line has a text, a tab, and `word` when the dictionary knows the text as a word, `start`
//! when it knows the text only as the start of a word, or `none`. A text that the file does not
//! hold is a known word and no start of a word. `--dictionary macos` and `--dictionary windows`
//! give the dictionary of that OS that the app uses, and `windows:es-CL,en-US` the dictionaries of
//! Windows for those languages. `hunspell:PATH` gives the Hunspell dictionary in `PATH.aff` and
//! `PATH.dic`. A `+` joins live dictionaries, which then know a word when any of them knows it, as
//! in `windows+hunspell:PATH`. The app gets each part as the dictionary of one language. With a
//! dictionary, a stop for a typo in the start of a known word and a fix of a known word ask again
//! without the rule, as in the app. Without it, the app of each case has no dictionary.
//!
//! `--sentence-stop on` (the default, as in the app) stops each suggestion at the end of a
//! sentence, as the app does with "Stop at the end of a sentence". `off` lets a suggestion
//! continue with the next sentence.
//!
//! `--length` sets the suggestion length: `very_short`, `short`, `medium` (the default), `long` or
//! `very_long`. The length sets the token limit and the cut of the tail of each request. As in the
//! app, the CPU backend allows at most `short`.
//!
//! `--replay` types the text of `next` and asks for a suggestion at more checkpoints than the caret
//! of each case: `word` at the start of each word, `character` after each character, `off` (the
//! default) at the caret only. A checkpoint moves the start of `next` to the end of `before`, so
//! the input always follows the text of the writer, also after a wrong suggestion. Its id is the
//! id of the case, `@` and the count of the characters that it moved. The replay skips the typo
//! cases, the cases with `before_enter` and the cases where `next` has only whitespace. The score
//! of the checkpoints inside a word goes to the partial word. The report also gives the score of
//! each replayed text. Use `character` to measure a change of the token healing, because each
//! case gives only one caret inside a word. The model keeps the prompt of the checkpoint before in
//! its cache, so the median time of a replay is not the time of a first key.
//!
//! `--screen off`, `--clipboard off` and `--history off` turn off the screen text, the clipboard
//! and the earlier writing in the settings, as the switches of the app do. Then the prompt has no
//! such section, and `words` and `history` give no word bias. Each is `on` by default. Compare a
//! run with one of them off against the run with all on (`--baseline`) to measure the gain of
//! that section.
//!
//! `--preparation` sets when the app prepares the prompt: `on-focus` (the default, as in the app)
//! or `first-key`, as with the switch "Prepare suggestions early" off. On the CPU, it also sets the
//! budget of the screen text. With `first-key`, the app prepares no prompt when the input settles,
//! except in a place where the earlier writing has a text. Thus the warm time is then mostly the
//! time of a first key.
//!
//! `--previous-app off` turns off "Use screen text from recent apps" in the settings, and
//! then the eval does not open the previous app of a case. It is `on` by default. With `on`, a
//! case with a previous app stops the eval when its prompt has no screen of that app.
//! `cases/previous_app.jsonl` has made-up chats in English and Spanish, each after a window of
//! another app: a spreadsheet, a document or a terminal. `cases/previous_app_gen.py` writes it
//! again. Run it with `--name "Sara Novak" --word-choice medium --session-start first-key`, with
//! `--previous-app off` as the baseline.
//!
//! `--reply-words off` turns off "Learn from the messages that you answer" in the settings, as the
//! switch of the app does. The earlier writing then has no words of the messages that its texts
//! answer (`reply_to` of the stores), so that only the text of an earlier text matches the screen.
//! It is `on` by default. `cases/replies.jsonl` has chats and emails with the stores
//! `writers/NAME_replies.jsonl`, where each chat and email text has the message that it answers.
//! The `help` cases answer a message like an earlier message as the writer did then, and the answer
//! shares no rare word with the message. In the `harm` cases, the message is like an earlier
//! message, but the answer is new. The `none` cases answer a new message, and the `elsewhere`
//! cases are in a notes or document app. Run it with `--reply-words on` and `off` for a change to
//! the words of the answered messages.
//!
//! `--timed-typing on` types the whole text of each case, `before` and then `next`, at the pace of
//! a writer: 150 ms after a letter, 250 ms after a word and 700 ms after each third word. The model
//! answers in its real time, a key replaces a request that still runs, and the read of the screen
//! at the first key answers after 200 ms. The report gives the keys whose ghost text showed before
//! the next key, and how many of them start with the text that the writer typed next. `--save`
//! writes these counts of each case. A case with a `focus_screen` shows that screen when the field
//! gets the focus, and `screen` at the first key, so the run also measures a prompt that changes
//! while the writer types. `cases/screen_change.jsonl` has made-up cases of this kind. Do not
//! compare runs that shared the computer with other heavy work.
//!
//! `cases/register.jsonl` has cases from the chat and email texts of the stores of `writers/`, each
//! with its text left out of the history, as in `left_out.jsonl`. The caret is before a word that
//! the writer uses mostly in one kind of place: at least 80 percent of its counts in chats or in
//! emails, without the left-out text. In the `own` cases, the word is mostly of the kind of the
//! place of the case, for example a sign-off of an email. In the `cross` cases, the word is mostly
//! of the other kind. Run it with `--word-choice medium` for a change to how the history of one app
//! helps the suggestions in another app.

mod arguments;
mod case;
mod dictionary;
mod likelihood;
mod report;
mod run;
mod score;

use std::fs;
use std::io;
use std::path::Path;

use anyhow::{Context, bail};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::util::SubscriberInitExt as _;

use crate::arguments::{Arguments, TimedTyping, USAGE};
use crate::case::{Case, history_of, read_writers, settings_for_case};
use crate::dictionary::FileDictionary;
use crate::report::{write_report, write_typing_report};
use crate::run::{CaseRun, CaseSetup, ModelSession, run_case, type_case, with_measures};
use crate::score::{Comparison, Outcome, Summary};

/// The variable with the log levels, as in the app.
const LEVELS_VARIABLE: &str = "TYPEALIKE_LOG";

fn read_json_lines<T: DeserializeOwned>(path: &Path) -> anyhow::Result<Vec<T>> {
    let text = fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    text.lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty())
        .map(|(index, line)| {
            serde_json::from_str(line).with_context(|| format!("line {} of {}", index + 1, path.display()))
        })
        .collect()
}

fn write_json_lines<T: Serialize>(path: &Path, items: &[T]) -> anyhow::Result<()> {
    let lines = items
        .iter()
        .map(|item| serde_json::to_string(item).map(|line| line + "\n"))
        .collect::<Result<String, _>>()?;
    fs::write(path, lines).with_context(|| format!("cannot write {}", path.display()))
}

/// The prompt that one case gave to the model.
#[derive(Serialize)]
struct CasePrompt<'run> {
    id: &'run str,
    prompt: &'run str,
}

fn write_prompts(path: &Path, runs: &[CaseRun]) -> anyhow::Result<()> {
    let prompts = runs
        .iter()
        .filter_map(|run| {
            Some(CasePrompt {
                id: &run.outcome.id,
                prompt: &run.continuation.as_ref()?.prompt,
            })
        })
        .collect::<Vec<_>>();
    write_json_lines(path, &prompts)
}

/// Reads the dictionary of each language that `spec`, the value of `--dictionary`, names: each
/// part between `+` on its own, as the app opens the dictionary of each language on its own.
fn language_dictionaries(spec: &str) -> anyhow::Result<Vec<FileDictionary>> {
    spec.split('+').map(FileDictionary::read).collect()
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
    let cases = read_json_lines::<Case>(&arguments.cases)?;
    let writers = read_writers(arguments.cases.parent().unwrap_or(Path::new(".")), &cases)?;
    let baseline = arguments
        .baseline
        .as_deref()
        .map(read_json_lines::<Outcome>)
        .transpose()?;

    let dictionaries = arguments
        .dictionary
        .as_deref()
        .map(language_dictionaries)
        .transpose()?
        .unwrap_or_default();

    let settings = arguments.settings();
    let mut model = ModelSession::load(
        &arguments.model,
        arguments.backend,
        arguments.cpu_cores,
        arguments.batch,
        arguments.drafter,
    )?;
    let mut runs = Vec::new();
    let mut typed = Vec::new();
    for (case, version) in cases.iter().zip(1..) {
        let history = history_of(case, &writers)?;
        let settings = settings_for_case(&settings, case, &history, arguments.shared_history);
        if arguments.timed_typing == TimedTyping::On {
            let setup = CaseSetup {
                case: &case.at_time_of(&history),
                history: &history,
                settings: &settings,
                dictionaries: &dictionaries,
                version,
            };
            typed.push(type_case(&mut model, setup, &arguments)?);
            continue;
        }
        for checkpoint in case.at_time_of(&history).checkpoints(arguments.replay) {
            let setup = CaseSetup {
                case: &checkpoint,
                history: &history,
                settings: &settings,
                dictionaries: &dictionaries,
                version,
            };
            runs.push(run_case(&mut model, setup, &arguments)?);
        }
    }
    drop(model);
    if arguments.timed_typing == TimedTyping::On {
        if let Some(path) = &arguments.save {
            write_json_lines(path, &typed)?;
        }
        write_typing_report(&mut io::stdout().lock(), &typed)?;
        return Ok(());
    }
    if let Some(path) = &arguments.prompts {
        write_prompts(path, &runs)?;
    }
    let continuations = runs
        .iter()
        .map(|run| run.continuation.as_ref())
        .collect::<Vec<_>>();
    let measures = likelihood::with_model(&arguments.model, arguments.backend.context_tokens(), |measure| {
        continuations
            .iter()
            .map(|continuation| continuation.map(&mut *measure).transpose())
            .collect()
    })?;
    let outcomes = with_measures(runs, measures);

    if let Some(path) = &arguments.save {
        write_json_lines(path, &outcomes)?;
    }
    let comparison = baseline.map(|baseline| Comparison::of(&baseline, &outcomes));
    write_report(
        &mut io::stdout().lock(),
        &Summary::of(&outcomes),
        comparison.as_ref(),
    )?;
    Ok(())
}
