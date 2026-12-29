//! The records of the suggestion log that macOS writes: the fields that it reads, the screen text,
//! the ghost text and the text that Tab inserts. They hold what the user wrote, so only a build
//! with the `suggestion-log` feature has them.

use std::time::{Duration, Instant};

use objc2_application_services::AXUIElement;
use tracing::Span;
use typealike_core::controller::{Delivery, Ghost, GhostAtKey, GhostView, SuggestionEnd};
use typealike_core::desktop::{ScreenRead, ScreenReadId, ScreenSource, Surroundings};
use typealike_core::engine::{HidingRule, InputLineOutcome, NoGhostReason};
use typealike_core::inference::InferenceEvent;
use typealike_core::log_facts::{
    LogFact, NewPreface, PromptPart, ScreenWait, SuggestionCopy, SuggestionOutcome, TerminalSearch,
};
use typealike_core::{SUGGESTION_LOG_TARGET, SuggestionLog};

use crate::accessibility::{ROLE_ATTRIBUTE, SUBROLE_ATTRIBUTE, copy_string, frame};
use crate::focus::WindowSearchFacts;
use crate::mirror::Mirror;
use crate::overlay::Overlay;

/// Writes what the app knows about the focused field: the `surroundings` of `element`, its
/// Accessibility role, and the search that gave it when the app reports a window.
pub(crate) fn field(
    element: Option<&AXUIElement>,
    surroundings: &Surroundings,
    shows_text_only_on_screen: bool,
    window_search: Option<WindowSearchFacts>,
) {
    if !SuggestionLog::of_run().is_on() {
        return;
    }
    let role = element.and_then(|element| copy_string(element, ROLE_ATTRIBUTE));
    let subrole = element.and_then(|element| copy_string(element, SUBROLE_ATTRIBUTE));
    let labels = &surroundings.field_labels;
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        app_id = surroundings.app_id.as_deref(),
        app_name = surroundings.app_name.as_deref(),
        window_title = surroundings.window_title.as_deref(),
        domain = surroundings.domain.as_deref(),
        is_outside_web_pages = surroundings.is_outside_web_pages,
        caption = labels.caption.as_deref(),
        name = labels.name.as_deref(),
        placeholder = labels.placeholder.as_deref(),
        help = labels.help.as_deref(),
        role = role.as_deref(),
        subrole = subrole.as_deref(),
        frame = ?element.and_then(frame),
        chars_before_caret = surroundings.field_text.as_ref().map(|text| text.before_caret.chars().count()),
        chars_after_caret = surroundings.field_text.as_ref().map(|text| text.after_caret.chars().count()),
        is_search_field = surroundings.is_search_field,
        is_caret_line_hidden = surroundings.is_caret_line_hidden,
        has_unreadable_text = surroundings.has_unreadable_text,
        shows_text_only_on_screen,
        is_window_without_field = surroundings.is_window_without_field,
        window_search = window_search.map(|search| tracing::field::debug(search.outcome)),
        searched_elements = window_search.map(|search| search.read_elements),
        "read the field"
    );
}

/// Writes the lines of the screen read `answer` from `source`, which waited `waited` in the queue
/// of the reader and then took `duration`, with the frames of the lines, of the field and of the
/// caret, and the blocks of its look at the cursor.
pub(crate) fn screen_read(answer: &ScreenRead, source: ScreenSource, waited: Duration, duration: Duration) {
    let text = answer.text.as_ref();
    let cursor = answer.cursor.as_ref();
    tracing::info!(
        target: SUGGESTION_LOG_TARGET,
        read = ?answer.id,
        ?source,
        waited_ms = waited.as_secs_f64() * 1000.0,
        duration_ms = duration.as_secs_f64() * 1000.0,
        lines = text.map(|text| {
            tracing::field::debug(text.lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>())
        }),
        line_frames = text.map(|text| {
            tracing::field::debug(text.lines.iter().map(|line| line.frame).collect::<Vec<_>>())
        }),
        field = text.map(|text| tracing::field::debug(text.field)),
        caret = text.and_then(|text| text.caret).map(tracing::field::debug),
        cursor_blocks = cursor.map(|look| look.blocks.len()),
        cursor_block_frames = cursor.map(|look| tracing::field::debug(&look.blocks)),
        cursor_field = cursor.map(|look| tracing::field::debug(look.field)),
        "read the screen"
    );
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

/// Where a ghost text shows after a draw.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Drawn {
    /// The overlay at the caret.
    Overlay,
    /// The mirror next to the field, or the card below the caret.
    Mirror,
    /// Nothing: the field gave no caret and no frame, or the overlay could not show the text.
    Nothing,
}

impl Drawn {
    /// Where the ghost text of `overlay` and `mirror` shows now.
    pub(crate) fn of(overlay: &Overlay, mirror: &Mirror) -> Self {
        if overlay.is_shown() {
            Self::Overlay
        } else if mirror.is_shown() {
            Self::Mirror
        } else {
            Self::Nothing
        }
    }
}

/// Whether the suggestion `event` gives text that a ghost text can show: a part of a completion, or
/// a completion with text or a fix.
fn gives_text(event: &InferenceEvent) -> bool {
    match event {
        InferenceEvent::Partial(_) => true,
        InferenceEvent::Completed(Ok(completion)) => completion.gives_text(),
        InferenceEvent::Completed(Err(_))
        | InferenceEvent::Loaded { .. }
        | InferenceEvent::GpuMemory { .. } => false,
    }
}

/// Writes the records of the shell: the ghost text and the text that Tab inserts, each with the
/// completion and the screen read that came last before it.
#[derive(Debug)]
pub(crate) struct ShellRecords {
    /// The span of the completion of the newest suggestion event.
    completion: Span,
    /// The newest screen read that the shell gave to core.
    screen_read: Option<ScreenReadId>,
    /// The time of the last key down that no ghost text showed after yet.
    key_down: Option<Instant>,
    /// The time of the last key down, also after a ghost text showed.
    last_key_down: Option<Instant>,
    /// Where the ghost text shows after the last draw or hide.
    drawn: Drawn,
    /// The time when the last ghost text that showed hid.
    ghost_hidden_at: Option<Instant>,
}

impl Default for ShellRecords {
    fn default() -> Self {
        Self {
            completion: Span::none(),
            screen_read: None,
            key_down: None,
            last_key_down: None,
            drawn: Drawn::Nothing,
            ghost_hidden_at: None,
        }
    }
}

impl ShellRecords {
    /// Notes `delivery` before the shell gives it to core. `span` is the span of the thread that
    /// sent it, which for a suggestion event names its completion. The look at the cursor of a read
    /// before its text also names that read. Only an event with text names
    /// the completion of the ghost text: the empty answer of a prompt that core only prepares can
    /// come while an earlier ghost text shows.
    pub(crate) fn note_delivery(&mut self, delivery: &Delivery, span: Span) {
        match delivery {
            Delivery::Suggestion(event) if gives_text(event) => self.completion = span,
            Delivery::Screen(ScreenRead { id: read, .. }) | Delivery::CursorLook { read, .. } => {
                self.screen_read = Some(*read);
            }
            _ => {}
        }
    }

    /// Notes a key down, so that the next ghost text that shows tells the time since it.
    pub(crate) fn note_key_down(&mut self) {
        let now = Instant::now();
        self.key_down = Some(now);
        self.last_key_down = Some(now);
    }

    /// Notes where the ghost text shows after a draw or a hide, so that a Tab that goes to the app
    /// tells the time since the last ghost text hid.
    pub(crate) fn note_drawn(&mut self, drawn: Drawn) {
        let was_shown = !matches!(self.drawn, Drawn::Nothing);
        if was_shown && matches!(drawn, Drawn::Nothing) {
            self.ghost_hidden_at = Some(Instant::now());
        }
        self.drawn = drawn;
    }

    /// Writes the ghost text of `view`, masked as it tells, and where it shows after the draw. The
    /// first ghost text that shows after a key down also tells the time since that key.
    pub(crate) fn ghost(&mut self, view: &GhostView, drawn: Drawn) {
        let key_to_ghost = match drawn {
            Drawn::Overlay | Drawn::Mirror => self.key_down.take().map(|key_down| key_down.elapsed()),
            Drawn::Nothing => None,
        };
        let key_to_ghost_ms = key_to_ghost.map(|time| time.as_secs_f64() * 1000.0);
        let logged = |text| view.logged_text.of(text);
        let wrapped = view.wrapped.as_ref().map(|wrapped| {
            let lines = wrapped.lines.iter().map(|line| logged(line));
            tracing::field::debug(lines.collect::<Vec<_>>())
        });
        let screen_read = self.screen_read.map(tracing::field::debug);
        let placement = tracing::field::debug(view.placement);
        let mirror_anchor = view
            .mirror_anchor
            .map(|anchor| tracing::field::debug(anchor.kind));
        let mirror_anchor_frame = view
            .mirror_anchor
            .map(|anchor| tracing::field::debug(anchor.frame));
        let drawn = tracing::field::debug(drawn);
        match &view.ghost {
            Ghost::Text(text) => tracing::info!(
                target: SUGGESTION_LOG_TARGET,
                parent: &self.completion,
                text = &*logged(text),
                wrapped,
                placement,
                mirror_anchor,
                mirror_anchor_frame,
                drawn,
                screen_read,
                key_to_ghost_ms,
                "showed the ghost text"
            ),
            Ghost::Fix(fix) => tracing::info!(
                target: SUGGESTION_LOG_TARGET,
                parent: &self.completion,
                typo = &*logged(&fix.typo),
                word = &*logged(&fix.word),
                rest = &*logged(&fix.rest),
                wrapped,
                placement,
                mirror_anchor,
                mirror_anchor_frame,
                drawn,
                screen_read,
                key_to_ghost_ms,
                "showed a fix"
            ),
        }
    }

    /// Writes the ghost text of `view` that a redraw kept after the keys, with its taken part
    /// clear, where it shows after the draw, and the time since the last key down.
    pub(crate) fn redrawn_ghost(&self, view: &GhostView, drawn: Drawn) {
        let key_to_redraw_ms = self
            .last_key_down
            .map(|key_down| key_down.elapsed().as_secs_f64() * 1000.0);
        let logged = |text| view.logged_text.of(text);
        let taken_part = &*logged(&view.taken_part);
        let drawn = tracing::field::debug(drawn);
        match &view.ghost {
            Ghost::Text(text) => tracing::info!(
                target: SUGGESTION_LOG_TARGET,
                parent: &self.completion,
                text = &*logged(text),
                taken_part,
                drawn,
                key_to_redraw_ms,
                "redrew the ghost text"
            ),
            Ghost::Fix(fix) => tracing::info!(
                target: SUGGESTION_LOG_TARGET,
                parent: &self.completion,
                typo = &*logged(&fix.typo),
                word = &*logged(&fix.word),
                rest = &*logged(&fix.rest),
                taken_part,
                drawn,
                key_to_redraw_ms,
                "redrew a fix"
            ),
        }
    }

    /// Writes a Tab that went to the app, with the `ghost` text that showed when the Tab came and
    /// the time since the last ghost text hid.
    pub(crate) fn passed_tab(&self, ghost: GhostAtKey) {
        let since_ghost_hid_ms = self
            .ghost_hidden_at
            .map(|hidden_at| hidden_at.elapsed().as_secs_f64() * 1000.0);
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            parent: &self.completion,
            ghost_at_key = ?ghost,
            since_ghost_hid_ms,
            "Tab went to the app"
        );
    }

    /// Writes the `rule` that hid the suggestion of the newest completion.
    pub(crate) fn hidden_suggestion(&self, rule: HidingRule) {
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            parent: &self.completion,
            ?rule,
            "hid the suggestion"
        );
    }

    /// Writes the `reason` why the answer of the newest completion with text shows no ghost text,
    /// and the event that ended its suggestion (`ended_by`), when core knows it.
    pub(crate) fn no_ghost(&self, reason: NoGhostReason, ended_by: Option<SuggestionEnd>) {
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            parent: &self.completion,
            ?reason,
            ended_by = ended_by.map(tracing::field::debug),
            "drew no ghost text"
        );
    }

    /// Writes what the newest screen read gave the session from the input line of a terminal.
    pub(crate) fn input_line(&self, outcome: InputLineOutcome) {
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            screen_read = self.screen_read.map(tracing::field::debug),
            ?outcome,
            "read the input line"
        );
    }

    /// Writes a `fact` that core found during `event`.
    pub(crate) fn fact(&self, fact: &LogFact, event: Option<SuggestionEnd>) {
        match fact {
            LogFact::NewPreface(preface) => new_preface(preface, event),
            LogFact::SuggestionCopy(copy) => self.suggestion_copy(copy),
            LogFact::ScreenWait(wait) => screen_wait(*wait),
            LogFact::TerminalSearch(search) => terminal_search(*search),
            LogFact::SuggestionOutcome(outcome) => self.suggestion_outcome(*outcome, event),
        }
    }

    /// Writes which parts of the prompt the newest completion with text copied. It holds no text.
    fn suggestion_copy(&self, copy: &SuggestionCopy) {
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            parent: &self.completion,
            preface = copy.preface.0,
            suggested_words = copy.suggested_words,
            run_words = copy.run.as_ref().map(|run| run.words),
            run_chars = copy.run.as_ref().map(|run| run.chars),
            run_parts = copy.run.as_ref().map(|run| tracing::field::debug(&run.parts)),
            whole_copies = ?copy.whole_copies,
            "copied from the prompt"
        );
    }

    /// Writes what became of the suggestion of the newest completion with text, and the event that
    /// ended it (`ended_by`), when core knows it.
    fn suggestion_outcome(&self, outcome: SuggestionOutcome, ended_by: Option<SuggestionEnd>) {
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            parent: &self.completion,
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

    /// Writes that Tab types `text`, as the record holds it, in place of the `deleted` characters
    /// before the caret.
    pub(crate) fn tab(&self, deleted: usize, text: &str) {
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            parent: &self.completion,
            deleted,
            text,
            "Tab inserted text"
        );
    }
}

#[cfg(test)]
mod written_records;

#[cfg(test)]
mod tests {
    use typealike_core::LoggedText;
    use typealike_core::controller::{GhostPlacement, WrappedLines};
    use typealike_core::desktop::{CursorLook, ScreenRect};
    use typealike_core::engine::WordFix;
    use typealike_core::inference::{Completion, InferenceError, LogProbability, TokenCount};
    use typealike_core::key::Key;
    use typealike_core::log_facts::{
        CopiedRun, ExampleFact, ExampleRule, FirstWord, LeftOutApp, NoScreenReason, OtherAppFact,
        OtherAppFacts, PrefaceCause, PrefaceNumber, PrefaceState, ScreenWaitEnd, SuggestionKind,
        TerminalSearchEnd,
    };

    use super::written_records::written_by;

    use super::*;

    fn completed(text: &str) -> InferenceEvent {
        InferenceEvent::Completed(Ok(Completion {
            text: text.to_owned(),
            tokens: TokenCount(0),
            duration: Duration::ZERO,
            word_log_probabilities: Vec::new(),
            typed_log_probability: LogProbability(0.0),
            correction: None,
        }))
    }

    #[test]
    fn only_an_event_with_text_names_the_completion_of_the_ghost_text() {
        let events = [
            InferenceEvent::Partial(" soon".to_owned()),
            completed(" soon"),
            completed(""),
            InferenceEvent::Completed(Err(InferenceError::Superseded)),
        ];

        let names_completion = events.each_ref().map(gives_text);

        assert_eq!(names_completion, [true, true, false, false]);
    }

    #[test]
    fn records_name_the_newest_screen_read_that_core_got() {
        let mut records = ShellRecords::default();
        let screen = Delivery::Screen(ScreenRead {
            id: ScreenReadId::default(),
            text: None,
            cursor: None,
        });
        let suggestion = Delivery::Suggestion(InferenceEvent::Partial("Dear".to_owned()));

        records.note_delivery(&screen, Span::none());
        records.note_delivery(&suggestion, Span::none());

        assert_eq!(records.screen_read, Some(ScreenReadId::default()));
    }

    #[test]
    fn records_name_the_read_whose_cursor_core_got_before_its_text() {
        let mut records = ShellRecords::default();
        let cursor = Delivery::CursorLook {
            read: ScreenReadId::default(),
            look: CursorLook {
                field: ScreenRect::default(),
                blocks: Vec::new(),
            },
        };

        records.note_delivery(&cursor, Span::none());

        assert_eq!(records.screen_read, Some(ScreenReadId::default()));
    }

    #[test]
    fn key_time_waits_for_a_ghost_text_that_shows() {
        let mut records = ShellRecords::default();
        let view = GhostView::new(
            Ghost::Text(" soon".to_owned()),
            "See you",
            GhostPlacement::AfterCaret,
        );

        records.note_key_down();
        records.ghost(&view, Drawn::Nothing);
        let is_waiting_after_nothing = records.key_down.is_some();
        records.ghost(&view, Drawn::Overlay);

        assert_eq!(
            (is_waiting_after_nothing, records.key_down.is_some()),
            (true, false)
        );
    }

    /// A view whose texts all hold `text`, which a record can hold only masked.
    fn masked_view(ghost: Ghost, text: &str) -> GhostView {
        GhostView {
            wrapped: Some(WrappedLines {
                left: 0,
                lines: vec![text.to_owned()],
            }),
            taken_part: text.to_owned(),
            logged_text: LoggedText::Masked,
            ..GhostView::new(ghost, text, GhostPlacement::AfterCaret)
        }
    }

    #[test]
    fn records_of_a_masked_view_hold_none_of_its_texts() {
        let secret = "ʘɮʢʞ";
        let fix = WordFix {
            typo: secret.to_owned(),
            word: secret.to_owned(),
            rest: secret.to_owned(),
        };
        let views = [
            masked_view(Ghost::Text(secret.to_owned()), secret),
            masked_view(Ghost::Fix(fix), secret),
        ];

        let written = written_by(|| {
            let mut records = ShellRecords::default();
            for view in &views {
                records.ghost(view, Drawn::Mirror);
                records.redrawn_ghost(view, Drawn::Mirror);
            }
        });

        let holds_secret = written
            .iter()
            .map(|record| record.contains(|character| secret.contains(character)))
            .collect::<Vec<_>>();
        assert_eq!(holds_secret, [false; 4]);
    }

    #[test]
    fn redraw_keeps_the_key_time_for_the_next_ghost_text() {
        let mut records = ShellRecords::default();
        let view = GhostView::new(
            Ghost::Text(" soon".to_owned()),
            "See you",
            GhostPlacement::AfterCaret,
        );

        records.note_key_down();
        records.redrawn_ghost(&view, Drawn::Overlay);

        assert!(records.key_down.is_some());
    }

    #[test]
    fn end_of_a_suggestion_writes_its_counts_and_its_event_under_the_span_of_its_completion() {
        let outcome = SuggestionOutcome {
            preface: Some(PrefaceNumber(7)),
            kind: SuggestionKind::Text,
            first_word: FirstWord::Right,
            suggested_chars: 11,
            early_chars: 0,
            typed_chars: 6,
            accepted_chars: 3,
            was_visible: true,
            is_answered: true,
        };

        let written = written_by(|| {
            let mut records = ShellRecords::default();
            let answer = Delivery::Suggestion(completed("est regards"));
            records.note_delivery(&answer, tracing::info_span!("completion"));
            records.fact(
                &LogFact::SuggestionOutcome(outcome),
                Some(SuggestionEnd::Key(Key::Escape)),
            );
        });

        assert_eq!(
            written,
            [
                "completion: suggestion ended kind=Text first_word=Right suggested_chars=11 early_chars=0 \
                 typed_chars=6 accepted_chars=3 was_visible=true is_answered=true ended_by=Key(Escape) preface=7"
            ]
        );
    }

    #[test]
    fn new_preface_writes_the_size_of_each_part_and_no_text() {
        let preface = NewPreface {
            number: PrefaceNumber(7),
            cause: PrefaceCause::ScreenText,
            state: PrefaceState::WaitsForSettle,
            sizes: vec![
                (PromptPart::Frame, TokenCount(60)),
                (PromptPart::AboveField, TokenCount(210)),
            ],
            other_apps: OtherAppFacts {
                in_prompt: vec![OtherAppFact {
                    rank: 1,
                    tokens: TokenCount(90),
                    read_age: Duration::from_secs(30),
                    is_cut: false,
                }],
                left_out: vec![LeftOutApp {
                    rank: 2,
                    reason: NoScreenReason::TooOld,
                }],
            },
            examples: vec![ExampleFact {
                days_ago: Some(2),
                is_same_app: true,
                rule: ExampleRule::NewestInPlace,
                rank: 1,
            }],
            screen_read: Some(ScreenReadId::default()),
            screen_age: Some(Duration::from_secs(4)),
        };

        let written = written_by(|| {
            ShellRecords::default().fact(&LogFact::NewPreface(preface), Some(SuggestionEnd::ScreenText));
        });

        assert_eq!(
            written,
            [
                "built a preface preface=7 cause=ScreenText state=WaitsForSettle during=ScreenText \
                 frame_tokens=60 notes_tokens=0 writer_name_tokens=0 place_tokens=0 \
                 earlier_writing_tokens=0 clipboard_tokens=0 below_field_tokens=0 above_field_tokens=210 \
                 last_line_above_tokens=0 after_caret_tokens=0 other_apps=[OtherAppFact { rank: 1, \
                 tokens: TokenCount(90), read_age: 30s, is_cut: false }] \
                 left_out_apps=[LeftOutApp { rank: 2, reason: TooOld }] examples=[ExampleFact { days_ago: Some(2), \
                 is_same_app: true, rule: NewestInPlace, rank: 1 }] screen_read=ScreenReadId(0) \
                 screen_age_s=4"
            ]
        );
    }

    #[test]
    fn copy_writes_its_run_its_parts_and_the_completion_that_made_it() {
        let copy = SuggestionCopy {
            preface: PrefaceNumber(7),
            suggested_words: 9,
            run: Some(CopiedRun {
                words: 4,
                chars: 21,
                parts: vec![PromptPart::Clipboard],
            }),
            whole_copies: vec![PromptPart::WriterName],
        };

        let written = written_by(|| {
            let records = ShellRecords {
                completion: tracing::info_span!(target: SUGGESTION_LOG_TARGET, "completion"),
                ..ShellRecords::default()
            };
            records.fact(&LogFact::SuggestionCopy(copy), Some(SuggestionEnd::Completion));
        });

        assert_eq!(
            written,
            [
                "completion: copied from the prompt preface=7 suggested_words=9 run_words=4 run_chars=21 \
                 run_parts=[Clipboard] whole_copies=[WriterName]"
            ]
        );
    }

    #[test]
    fn wait_of_a_read_writes_its_start_and_its_end() {
        let written = written_by(|| {
            let records = ShellRecords::default();
            records.fact(&LogFact::ScreenWait(ScreenWait::Started), None);
            records.fact(&LogFact::ScreenWait(ScreenWait::Ended(ScreenWaitEnd::Key)), None);
        });

        assert_eq!(
            written,
            [
                "the read of the screen waits",
                "the wait of the read ended ended_by=Key"
            ]
        );
    }

    #[test]
    fn end_of_a_terminal_search_writes_its_looks() {
        let written = written_by(|| {
            let search = TerminalSearch {
                end: TerminalSearchEnd::LooksUsedUp,
                looks: 4,
                typed_chars: 9,
            };
            ShellRecords::default().fact(&LogFact::TerminalSearch(search), None);
        });

        assert_eq!(
            written,
            ["ended the search for a terminal end=LooksUsedUp looks=4 typed_chars=9"]
        );
    }

    #[test]
    fn only_the_hide_of_a_shown_ghost_text_notes_its_time() {
        let mut records = ShellRecords::default();

        records.note_drawn(Drawn::Nothing);
        let is_noted_without_ghost_text = records.ghost_hidden_at.is_some();
        records.note_drawn(Drawn::Overlay);
        records.note_drawn(Drawn::Nothing);

        assert_eq!(
            (is_noted_without_ghost_text, records.ghost_hidden_at.is_some()),
            (false, true)
        );
    }
}
