//! The records of the suggestion log that Windows writes: the screen text, the ghost text and the
//! text that Tab inserts. They hold what the user wrote, so only a build with the `suggestion-log`
//! feature has them.

use std::time::Duration;

use typealike_core::SUGGESTION_LOG_TARGET;
use typealike_core::controller::{Ghost, GhostAtKey, GhostView, SuggestionEnd};
use typealike_core::desktop::{ScreenRead, ScreenSource};
use typealike_core::engine::{HidingRule, NoGhostReason};
use typealike_core::log_facts::{
    LogFact, NewPreface, PromptPart, ScreenWait, SuggestionCopy, SuggestionOutcome, TerminalSearch,
};

/// Writes the lines of the screen read `answer` from `source`, which waited `waited` in the queue
/// of the reader and then took `duration`, and the count of the blocks that its look at the cursor
/// found.
pub(crate) fn screen_read(answer: &ScreenRead, source: ScreenSource, waited: Duration, duration: Duration) {
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        read = ?answer.id,
        ?source,
        waited_ms = waited.as_secs_f64() * 1000.0,
        duration_ms = duration.as_secs_f64() * 1000.0,
        lines = answer.text.as_ref().map(|text| {
            tracing::field::debug(text.lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>())
        }),
        cursor_blocks = answer.cursor.as_ref().map(|look| look.blocks.len()),
        "read the screen"
    );
}

/// Writes the ghost text of `view`, masked as it tells, with the kind and the frame of the anchor of
/// its mirror in a field without a caret.
pub(crate) fn ghost(view: &GhostView) {
    let logged = |text| view.logged_text.of(text);
    let wrapped = view.wrapped.as_ref().map(|wrapped| {
        let lines = wrapped.lines.iter().map(|line| logged(line));
        tracing::field::debug(lines.collect::<Vec<_>>())
    });
    let mirror_anchor = view
        .mirror_anchor
        .map(|anchor| tracing::field::debug(anchor.kind));
    let mirror_anchor_frame = view
        .mirror_anchor
        .map(|anchor| tracing::field::debug(anchor.frame));
    match &view.ghost {
        Ghost::Text(text) => tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            text = &*logged(text),
            wrapped,
            mirror_anchor,
            mirror_anchor_frame,
            "showed the ghost text"
        ),
        Ghost::Fix(fix) => tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            typo = &*logged(&fix.typo),
            word = &*logged(&fix.word),
            rest = &*logged(&fix.rest),
            wrapped,
            mirror_anchor,
            mirror_anchor_frame,
            "showed a fix"
        ),
    }
}

/// Writes the ghost text of `view` that a redraw kept after the keys, with its taken part clear.
pub(crate) fn redrawn_ghost(view: &GhostView) {
    let logged = |text| view.logged_text.of(text);
    let taken_part = &*logged(&view.taken_part);
    match &view.ghost {
        Ghost::Text(text) => tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            text = &*logged(text),
            taken_part,
            "redrew the ghost text"
        ),
        Ghost::Fix(fix) => tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            typo = &*logged(&fix.typo),
            word = &*logged(&fix.word),
            rest = &*logged(&fix.rest),
            taken_part,
            "redrew a fix"
        ),
    }
}

/// Writes a Tab that went to the app, with the `ghost` text that showed when the Tab came.
pub(crate) fn passed_tab(ghost: GhostAtKey) {
    tracing::info!(target: SUGGESTION_LOG_TARGET, ghost_at_key = ?ghost, "Tab went to the app");
}

/// Writes the `rule` that hid the suggestion of the newest completion.
pub(crate) fn hidden_suggestion(rule: HidingRule) {
    tracing::info!(target: SUGGESTION_LOG_TARGET, ?rule, "hid the suggestion");
}

/// Writes the `reason` why the answer of the newest completion with text shows no ghost text, and
/// the event that ended its suggestion (`ended_by`), when core knows it.
pub(crate) fn no_ghost(reason: NoGhostReason, ended_by: Option<SuggestionEnd>) {
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        ?reason,
        ended_by = ended_by.map(tracing::field::debug),
        "drew no ghost text"
    );
}

/// Writes a `fact` that core found during `event`.
pub(crate) fn fact(fact: &LogFact, event: Option<SuggestionEnd>) {
    match fact {
        LogFact::NewPreface(preface) => new_preface(preface, event),
        LogFact::SuggestionCopy(copy) => suggestion_copy(copy),
        LogFact::ScreenWait(wait) => screen_wait(*wait),
        LogFact::TerminalSearch(search) => terminal_search(*search),
        LogFact::SuggestionOutcome(outcome) => suggestion_outcome(*outcome, event),
    }
}

/// Writes the start or the end of the wait before a read of the screen of a user who clicks around.
fn screen_wait(wait: ScreenWait) {
    match wait {
        ScreenWait::Started => {
            tracing::info!(target: SUGGESTION_LOG_TARGET, "the read of the screen waits");
        }
        ScreenWait::Ended(ended_by) => tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            ?ended_by,
            "the wait of the read ended"
        ),
    }
}

/// Writes how a session in a window without a field ended its search for a terminal.
fn terminal_search(search: TerminalSearch) {
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        end = ?search.end,
        looks = search.looks,
        typed_chars = search.typed_chars,
        "ended the search for a terminal"
    );
}

/// Writes what a new preface of a session is made of, and the event that the controller handled when
/// the engine built it (`during`). It holds no text of the prompt.
fn new_preface(preface: &NewPreface, during: Option<SuggestionEnd>) {
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        preface = preface.number.0,
        cause = ?preface.cause,
        state = ?preface.state,
        during = during.map(tracing::field::debug),
        frame_tokens = preface.tokens_of(PromptPart::Frame),
        notes_tokens = preface.tokens_of(PromptPart::Notes),
        writer_name_tokens = preface.tokens_of(PromptPart::WriterName),
        place_tokens = preface.tokens_of(PromptPart::Place),
        earlier_writing_tokens = preface.tokens_of(PromptPart::EarlierWriting),
        clipboard_tokens = preface.tokens_of(PromptPart::Clipboard),
        below_field_tokens = preface.tokens_of(PromptPart::BelowField),
        above_field_tokens = preface.tokens_of(PromptPart::AboveField),
        last_line_above_tokens = preface.tokens_of(PromptPart::LastLineAbove),
        after_caret_tokens = preface.tokens_of(PromptPart::AfterCaret),
        other_apps = ?preface.other_apps.in_prompt,
        left_out_apps = ?preface.other_apps.left_out,
        examples = ?preface.examples,
        screen_read = preface.screen_read.map(tracing::field::debug),
        screen_age_s = preface.screen_age.map(|age| age.as_secs()),
        "built a preface"
    );
}

/// Writes which parts of its prompt a completion copied. It holds no text.
fn suggestion_copy(copy: &SuggestionCopy) {
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        preface = copy.preface.0,
        suggested_words = copy.suggested_words,
        run_words = copy.run.as_ref().map(|run| run.words),
        run_chars = copy.run.as_ref().map(|run| run.chars),
        run_parts = copy.run.as_ref().map(|run| tracing::field::debug(&run.parts)),
        whole_copies = ?copy.whole_copies,
        "copied from the prompt"
    );
}

/// Writes what became of a suggestion, and the event that ended it (`ended_by`), when core knows it.
fn suggestion_outcome(outcome: SuggestionOutcome, ended_by: Option<SuggestionEnd>) {
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        kind = ?outcome.kind,
        first_word = ?outcome.first_word,
        suggested_chars = outcome.suggested_chars,
        early_chars = outcome.early_chars,
        typed_chars = outcome.typed_chars,
        accepted_chars = outcome.accepted_chars,
        was_visible = outcome.was_visible,
        is_answered = outcome.is_answered,
        ended_by = ended_by.map(tracing::field::debug),
        preface = outcome.preface.map(|preface| preface.0),
        "suggestion ended"
    );
}

/// Writes that Tab types `text`, as the record holds it, in place of the `deleted` characters before
/// the caret.
pub(crate) fn tab(deleted: usize, text: &str) {
    tracing::info!(target: SUGGESTION_LOG_TARGET, deleted, text, "Tab inserted text");
}
