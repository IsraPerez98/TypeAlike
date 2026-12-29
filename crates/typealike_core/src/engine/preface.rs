//! Builds what the model reads before the text, with the screen text and the recent copy.

use std::borrow::Cow;
use std::time::Duration;

use crate::desktop::{
    Desktop, OcrRead, ReadArea, ScreenRead, ScreenReadId, ScreenSource, ScreenText, Surroundings, Timestamp,
    TreeRead,
};
use crate::history;
use crate::log_facts::{PrefaceCause, PrefaceState};
use crate::prompt::{self, Example, ScreenPart, Writer};
use crate::screen::{self, ConversationLines, FieldContent, LineScope};
use crate::settings::{ClipboardAccess, ReplyWords, ScreenTextSettings};

use super::preface_facts::{AnsweredRead, BuiltPreface, PrefaceContents, example_fact};
use super::session::NewestPreface;
use super::{Engine, InputPace, Session, read_surroundings};

/// The age after which a copy has no relation to the text that the user types.
pub(super) const MAX_CLIPBOARD_AGE: Duration = Duration::from_mins(5);
/// The estimated tokens of the text before the caret, about 8 words, after which a settle of the
/// input picks the examples of the session again, and again each time the text doubles. A new
/// pick decodes the prompt again from the examples on, so the picks get rarer as the text grows.
pub(super) const EXAMPLE_STEP_TOKENS: u32 = 16;
/// The estimated tokens of the first step in a field that shows its text only on the screen, about
/// 2 words. The first pick there never has the text of the field, and most texts there are short.
pub(super) const SCREEN_ONLY_EXAMPLE_STEP_TOKENS: u32 = 4;
/// The most reads that a session starts after waits for the OCR while the OCR gives no answer: one
/// after the warm-up, and one after a recognition past its deadline. Without this limit, an OCR that
/// is always too late runs without a pause.
const MAX_READS_AFTER_OCR_WAITS: u32 = 2;
/// The lines before the caret and the messages above the field that tell what the user writes about
/// now. A long message takes more than one line, and the older ones are often about other things.
const TOPIC_LINES: usize = 3;

/// What the engine knows of the text near the field on the screen.
#[derive(Default)]
enum Screen {
    #[default]
    Unknown,
    /// The platform reads the screen from `source`. A session that starts now gets the text when
    /// the answer comes. An OCR read keeps the answer of the read of the tree that it replaces, for
    /// an answer without lines.
    Reading {
        id: ScreenReadId,
        source: ScreenSource,
        tree_answer: Option<(ScreenReadId, ScreenText)>,
    },
    /// The newest read, for the next session.
    Read(ScreenText),
}

/// Whether the screen text of a session has the lines of the OCR that it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OcrLines {
    /// The OCR answered, or the screen text needs no OCR.
    Complete,
    /// The OCR could not read. The session reads the screen again after the wait for the OCR.
    Missing,
}

/// What the engine did with the answer to a read of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScreenAnswer {
    /// The answer is not for the newest read, so the engine dropped it.
    Dropped,
    /// The engine keeps the text of the answer.
    Kept,
    /// The engine keeps the text, which changed the preface of the session after the request of
    /// the suggestion that runs or shows. The user pressed no key after that request.
    ChangedSuggestionPrompt,
}

/// The reads of the screen that the engine starts, and the text of the newest answer.
#[derive(Default)]
pub(super) struct ScreenReads {
    screen: Screen,
    /// The read that gave the text of `screen`, if it has text.
    answered: Option<AnsweredRead>,
    /// The id of the newest read that the engine started.
    newest: ScreenReadId,
    /// The lines above the field that the newest preface with screen text showed. The next preface
    /// in the field keeps them first while they are on the screen.
    shown_above: Vec<String>,
    /// The lines of the reads of the conversation of the newest answer.
    conversation: ConversationLines,
}

impl ScreenReads {
    pub(super) fn is_reading(&self) -> bool {
        self.reading_source().is_some()
    }

    /// The source of the read that runs, if any.
    fn reading_source(&self) -> Option<ScreenSource> {
        match self.screen {
            Screen::Reading { source, .. } => Some(source),
            Screen::Unknown | Screen::Read(_) => None,
        }
    }

    /// Whether the read that runs reads the pane of a terminal that an app draws in its window.
    pub(super) fn is_reading_pane(&self) -> bool {
        self.reading_source().is_some_and(|source| {
            let (ScreenSource::Accessibility(TreeRead { area }) | ScreenSource::Ocr(OcrRead { area })) =
                source
            else {
                return false;
            };
            matches!(area, ReadArea::PaneAround(_))
        })
    }

    /// Whether `read` is the newest read, which runs.
    pub(super) fn is_newest_reading(&self, read: ScreenReadId) -> bool {
        matches!(self.screen, Screen::Reading { id, .. } if id == read)
    }

    /// The id of a new read that does not read the text of the screen, as a look at the cursor.
    pub(super) fn next_id(&mut self) -> ScreenReadId {
        self.newest = self.newest.next();
        self.newest
    }

    fn start(&mut self, source: ScreenSource) -> ScreenReadId {
        self.newest = self.newest.next();
        self.screen = Screen::Reading {
            id: self.newest,
            source,
            tree_answer: None,
        };
        self.newest
    }

    /// Starts the OCR read `ocr` in place of `read`, when `read` is the newest read and reads the
    /// accessibility tree, and returns its id. `tree_text` is the answer of `read`.
    fn start_ocr_after(
        &mut self,
        read: ScreenReadId,
        tree_text: Option<ScreenText>,
        ocr: OcrRead,
    ) -> Option<ScreenReadId> {
        let is_newest_tree_read = matches!(
            self.screen,
            Screen::Reading { id, source: ScreenSource::Accessibility(_), .. } if id == read
        );
        is_newest_tree_read.then(|| {
            self.newest = self.newest.next();
            self.screen = Screen::Reading {
                id: self.newest,
                source: ScreenSource::Ocr(ocr),
                tree_answer: tree_text.map(|text| (read, text)),
            };
            self.newest
        })
    }

    /// Keeps the text of `read` when it answers the newest read at `now`, and returns whether it
    /// does. An OCR answer without lines keeps the text of the read of the tree before it.
    fn answer(&mut self, read: ScreenRead, now: Option<Timestamp>) -> bool {
        let Screen::Reading { id, tree_answer, .. } = &mut self.screen else {
            return false;
        };
        if *id != read.id {
            return false;
        }
        let has_lines = read.text.as_ref().is_some_and(|text| !text.lines.is_empty());
        let own_answer = read.text.map(|text| (read.id, text));
        let answer = if has_lines {
            own_answer
        } else {
            tree_answer.take().or(own_answer)
        };
        if let Some((_, text)) = &answer {
            self.conversation.add_read(text, now);
        }
        self.answered = answer.as_ref().map(|(id, _)| AnsweredRead {
            id: *id,
            answered_at: now,
        });
        self.screen = answer.map_or(Screen::Unknown, |(_, text)| Screen::Read(text));
        true
    }

    /// Ends the read that runs as an answer without text at `now`, and returns whether a read ran.
    fn end_unanswered(&mut self, now: Option<Timestamp>) -> bool {
        let Screen::Reading { id, .. } = self.screen else {
            return false;
        };
        self.answer(
            ScreenRead {
                id,
                text: None,
                cursor: None,
            },
            now,
        )
    }

    /// The text of the newest answer, if it has text.
    pub(super) fn text(&self) -> Option<&ScreenText> {
        match &self.screen {
            Screen::Read(text) => Some(text),
            Screen::Unknown | Screen::Reading { .. } => None,
        }
    }

    /// The read that gave the text of the newest answer, if it has text.
    fn answered_read(&self) -> Option<AnsweredRead> {
        self.answered.filter(|_| self.text().is_some())
    }

    /// The text of the newest answer for a prompt in `scope` at `now`. In the column of a chat or
    /// an email app, the lines that earlier reads of the conversation showed and the newest read
    /// does not show are above its lines.
    fn prompt_text(&self, scope: LineScope, now: Option<Timestamp>) -> Option<Cow<'_, ScreenText>> {
        let text = self.text()?;
        let taller = match scope {
            LineScope::Column => self.conversation.taller_screen(text, now),
            LineScope::Window => None,
        };
        Some(taller.map_or(Cow::Borrowed(text), Cow::Owned))
    }

    /// The number of the lines of the conversation that the reads keep.
    pub(super) fn conversation_lines(&self) -> usize {
        self.conversation.count()
    }

    fn forget(&mut self) {
        self.screen = Screen::Unknown;
        self.shown_above.clear();
        self.conversation = ConversationLines::default();
    }
}

impl Engine {
    /// Starts a read of the screen from `source`, and returns its id. A session that has its final
    /// screen text or waits for a read starts none.
    pub(crate) fn start_screen_read(&mut self, source: ScreenSource) -> Option<ScreenReadId> {
        if let Some(session) = &mut self.session {
            let is_reading = self.screen_reads.is_reading();
            if session.has_screen_read || is_reading {
                return None;
            }
            session.start_screen_read();
        }
        Some(self.screen_reads.start(source))
    }

    /// Whether the session reads the screen now: it is in a text field that gets suggestions, of
    /// an app that `screen_text` allows, and it has no final screen text and waits for no read.
    pub(crate) fn is_session_screen_read_due(&self, screen_text: &ScreenTextSettings) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        let is_allowed = session
            .field
            .app
            .as_ref()
            .is_some_and(|app| screen_text.allows(&app.app_id));
        session.field.holds_text()
            && !session.field.is_excluded
            && is_allowed
            && !session.has_screen_read
            && !self.screen_reads.is_reading()
    }

    /// Starts the OCR read `ocr` in place of `read`, when `read` is the newest read and reads the
    /// accessibility tree, and returns its id. When the OCR gives no lines, the screen text is
    /// `tree_text`, the answer of `read`.
    pub(crate) fn start_ocr_after(
        &mut self,
        read: ScreenReadId,
        tree_text: Option<ScreenText>,
        ocr: OcrRead,
    ) -> Option<ScreenReadId> {
        let ocr_read = self.screen_reads.start_ocr_after(read, tree_text, ocr)?;
        if let Some(session) = &mut self.session {
            session.start_screen_read();
        }
        Some(ocr_read)
    }

    /// Keeps the text of `read` when it answers the newest read. A session without its final
    /// screen text gets the new text, with what else surrounds the caret in `desktop` now, when its
    /// preface changes. The session then has its final screen text. The next session also gets
    /// the new text, and a session in another app can get its lines near the field.
    pub(crate) fn on_screen_read(&mut self, read: ScreenRead, desktop: &dyn Desktop) -> ScreenAnswer {
        if !self.screen_reads.answer(self.in_field_pane(read), desktop.now()) {
            return ScreenAnswer::Dropped;
        }
        self.keep_app_screen(desktop);
        self.give_screen_to_session(desktop)
    }

    /// The source of the read of the screen that waits for its answer, else
    /// [`ScreenSource::Cursor`] while only a look at the cursor waits. `None` while nothing waits.
    pub(crate) fn waiting_screen_read(&self) -> Option<ScreenSource> {
        let is_looking = self
            .session
            .as_ref()
            .is_some_and(|session| session.cursor_looks.is_running());
        self.screen_reads
            .reading_source()
            .or(is_looking.then_some(ScreenSource::Cursor))
    }

    /// Whether a read of the text of the screen waits for its answer.
    pub(crate) fn is_reading_screen(&self) -> bool {
        self.screen_reads.is_reading()
    }

    /// Ends the read of the screen and the look at the cursor that wait for their answers, as
    /// answers without text. An OCR read keeps the text of the read of the tree before it. The
    /// session still reads the screen again, as if it had no answer, and the late answers drop.
    pub(crate) fn end_unanswered_screen_reads(&mut self, desktop: &dyn Desktop) -> ScreenAnswer {
        if let Some(session) = &mut self.session {
            session.cursor_looks.end_unanswered();
        }
        if !self.screen_reads.end_unanswered(desktop.now()) {
            return ScreenAnswer::Dropped;
        }
        let answer = self.give_screen_to_session(desktop);
        self.read_screen_again();
        answer
    }

    /// Gives the newest screen text to a session without its final screen text, and tells what
    /// that did to the suggestion that runs or shows.
    fn give_screen_to_session(&mut self, desktop: &dyn Desktop) -> ScreenAnswer {
        let is_preface_changed = self.add_screen_to_session(desktop);
        if is_preface_changed && self.has_untouched_offer() {
            ScreenAnswer::ChangedSuggestionPrompt
        } else {
            ScreenAnswer::Kept
        }
    }

    /// Gives the screen text to a session without its final screen text, and returns whether the
    /// preface of the session changed. While the user types, a preface with few new words waits
    /// for the next settle of the input ([`Engine::take_waiting_preface`]).
    fn add_screen_to_session(&mut self, desktop: &dyn Desktop) -> bool {
        let is_waiting = self
            .session
            .as_ref()
            .is_some_and(|session| !session.has_screen_read);
        let has_text = self.screen_reads.text().is_some();
        let update = (is_waiting && has_text).then(|| {
            let surroundings = self.as_session_sees(read_surroundings(desktop));
            (
                self.build_preface(&surroundings, desktop),
                self.reply_words(&surroundings),
            )
        });
        let Some(session) = &mut self.session else {
            return false;
        };
        session.has_screen_read = true;
        let Some((built, reply_to)) = update else {
            return false;
        };
        session.reply_to = reply_to;
        let preface = &built.preface;
        let is_changed = *preface != session.preface;
        let waits = is_changed
            && self.input_pace == InputPace::Typing
            && !preface.has_news_since(&session.preface, &session.text_before);
        if waits {
            session.newest_preface = NewestPreface::WaitsForSettle;
            self.note_new_preface(
                built.contents,
                PrefaceCause::ScreenText,
                PrefaceState::WaitsForSettle,
            );
            return false;
        }
        session.newest_preface = NewestPreface::InUse;
        if is_changed {
            self.use_preface_in_session(built, PrefaceCause::ScreenText);
        }
        is_changed
    }

    /// Makes `built`, the preface that the engine built for `cause`, the preface of the session.
    fn use_preface_in_session(&mut self, built: BuiltPreface, cause: PrefaceCause) {
        let logged_preface = self.note_new_preface(built.contents, cause, PrefaceState::InUse);
        if let Some(session) = &mut self.session {
            session.use_preface(built.preface);
            session.found_apps = built.found_apps;
            session.logged_preface = logged_preface;
        }
    }

    /// Returns the words of the message that the user answers in the field of `surroundings`, from
    /// the screen text of the newest read. It has none while the reply words are off.
    pub(super) fn reply_words(&self, surroundings: &Surroundings) -> Vec<String> {
        let screen = self
            .screen_reads
            .text()
            .filter(|_| self.personalization.reply_words == ReplyWords::On);
        screen
            .map(|screen| history::reply_words(screen, surroundings, &self.history))
            .unwrap_or_default()
    }

    /// Picks the examples and the other apps of the session again with what surrounds the caret in
    /// `desktop`, when its text before the caret reached another step since the last pick
    /// (`Session::example_step_now`) or names another app ([`Engine::names_another_app`]). Returns
    /// whether the preface of the session changed.
    pub(crate) fn pick_texts_again(&mut self, desktop: &dyn Desktop) -> bool {
        let is_wanted = |session: &&Session| !session.field.is_excluded && !session.withholds_suggestions();
        let Some(session) = self.session.as_ref().filter(is_wanted) else {
            return false;
        };
        let cause = if session.example_step_now() != session.example_step {
            PrefaceCause::ExampleStep
        } else if self.names_another_app() {
            PrefaceCause::RelatedApp
        } else {
            return false;
        };
        self.renew_preface(desktop, cause)
    }

    /// Gives the session the preface that waits for the settle of the input, with new examples. The
    /// preface still waits while a completion runs, because the model could not decode it before
    /// the next key. Returns whether the preface of the session changed.
    pub(crate) fn take_waiting_preface(&mut self, desktop: &dyn Desktop) -> bool {
        let is_waiting = self
            .session
            .as_ref()
            .is_some_and(|session| session.newest_preface == NewestPreface::WaitsForSettle);
        is_waiting
            && self.unanswered_requests == 0
            && self.renew_preface(desktop, PrefaceCause::WaitingPreface)
    }

    /// Builds the preface of the session again for `cause`, with what surrounds the caret in
    /// `desktop`, and returns whether it changed.
    fn renew_preface(&mut self, desktop: &dyn Desktop, cause: PrefaceCause) -> bool {
        let surroundings = self.as_session_sees(read_surroundings(desktop));
        let built = self.build_preface(&surroundings, desktop);
        let Some(session) = &mut self.session else {
            return false;
        };
        session.example_step = session.example_step_now();
        session.newest_preface = NewestPreface::InUse;
        let is_changed = built.preface != session.preface;
        if is_changed {
            self.use_preface_in_session(built, cause);
        }
        is_changed
    }

    /// Notes `lines` for the newest answer to a read of the screen in the session.
    pub(crate) fn note_ocr_lines(&mut self, lines: OcrLines) {
        let Some(session) = &mut self.session else {
            return;
        };
        session.ocr_lines = lines;
        if lines == OcrLines::Complete {
            session.reads_after_ocr_waits = 0;
        }
    }

    /// Lets a session whose screen text misses the lines of the OCR read the screen once more, for
    /// when the OCR can read again. A session does so at most [`MAX_READS_AFTER_OCR_WAITS`] times
    /// until the OCR answers.
    pub(crate) fn on_ocr_wait_end(&mut self) {
        let Some(session) = &mut self.session else {
            return;
        };
        let reads_again = session.ocr_lines == OcrLines::Missing
            && session.reads_after_ocr_waits < MAX_READS_AFTER_OCR_WAITS;
        if reads_again {
            session.ocr_lines = OcrLines::Complete;
            session.reads_after_ocr_waits += 1;
            session.has_screen_read = false;
        }
    }

    /// Lets the session read the screen once more, for when a scroll moved the text on the screen.
    pub(crate) fn read_screen_again(&mut self) {
        if let Some(session) = &mut self.session {
            session.has_screen_read = false;
        }
    }

    /// Forgets the screen text, the read that runs and the screen lines of the last preface, for
    /// when another field can have the focus.
    pub(crate) fn forget_screen(&mut self) {
        self.screen_reads.forget();
    }

    /// Returns what the model reads before the text of the field in `surroundings`. The engine
    /// keeps the lines above the field that a preface with screen text shows, for the next preface.
    pub(super) fn build_preface(
        &mut self,
        surroundings: &Surroundings,
        desktop: &dyn Desktop,
    ) -> BuiltPreface {
        let recent_copy = match self.clipboard_access {
            ClipboardAccess::Allowed => desktop
                .copied_text()
                .filter(|copied| copied.age.is_some_and(|age| age < MAX_CLIPBOARD_AGE)),
            ClipboardAccess::Denied => None,
        };
        let screen = self.screen_reads.text();
        let texts = history::session_texts(&self.history, surroundings, &self.personalization);
        let now = desktop.now();
        let session_text = self
            .session
            .as_ref()
            .map_or("", Session::text_without_screen_text);
        let (example_facts, examples) =
            history::examples(&texts, surroundings, session_text, screen, self.matching_examples)
                .into_iter()
                .map(|example| {
                    let days_ago = now
                        .zip(example.written_at)
                        .map(|(now, written_at)| now.day().saturating_sub(written_at.day()));
                    let fact = example_fact(&example, days_ago);
                    let text = example.text;
                    (fact, Example { text, days_ago })
                })
                .unzip();
        let writer = Writer {
            notes: &self.writer_notes.0,
            notes_origin: self.notes_origin,
            name: &self.writer_name.0,
            examples,
        };
        let prompt_screen = self.screen_reads.prompt_text(LineScope::of(surroundings), now);
        let typed = self.session.as_ref().map_or("", Session::text_before_screen_read);
        let screen_part = prompt_screen.as_deref().map(|text| ScreenPart {
            text,
            max_tokens: self.screen_tokens,
            shown_above: &self.screen_reads.shown_above,
            typed,
        });
        let clipboard = recent_copy.map(|copied| copied.text);
        let context = topic_context(surroundings, session_text, prompt_screen.as_deref());
        let other_apps = self.other_apps(surroundings, &context, now);
        let contents = self.suggestion_log.is_on().then(|| PrefaceContents {
            parts: prompt::part_texts(
                &writer,
                surroundings,
                clipboard.as_deref(),
                screen_part,
                &other_apps.screens,
            ),
            window_title: prompt::shown_title(surroundings),
            other_apps: other_apps.facts,
            examples: example_facts,
            screen: self.screen_reads.answered_read(),
            built_at: now,
        });
        let (preface, screen_lines_above) = prompt::preface_with_screen_lines(
            &writer,
            surroundings,
            clipboard.as_deref(),
            screen_part,
            other_apps.screens,
        );
        if self.screen_reads.text().is_some() {
            self.screen_reads.shown_above = screen_lines_above;
        }
        BuiltPreface {
            preface,
            contents,
            found_apps: other_apps.found,
        }
    }
}

/// Returns the text that tells what the user writes about now: the last lines of the field of
/// `surroundings` before the caret, of the text of the session before the caret, and of the messages
/// of `screen` above the field. Each part gives at most [`TOPIC_LINES`] lines.
fn topic_context(surroundings: &Surroundings, session_text: &str, screen: Option<&ScreenText>) -> String {
    let field_text = surroundings
        .field_text
        .as_ref()
        .map_or("", |text| text.before_caret.as_str());
    let messages = screen
        .map(|screen| screen::message_lines_above(screen, FieldContent::of(surroundings, "")))
        .unwrap_or_default();
    [field_text, session_text, &messages.join("\n")]
        .map(newest_lines)
        .join("\n")
}

/// Returns the last [`TOPIC_LINES`] lines of `text`, the newest first.
pub(super) fn newest_lines(text: &str) -> String {
    text.lines()
        .rev()
        .take(TOPIC_LINES)
        .collect::<Vec<_>>()
        .join("\n")
}
