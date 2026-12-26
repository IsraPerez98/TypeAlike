//! Decides what ghost text to show as the user types, and what Tab inserts.

mod autocorrect;
mod copied_run;
mod cursor_anchor;
mod drawn_terminal;
mod earlier_writing;
mod ended_session;
mod followed_suggestion;
mod new_line;
mod offer;
mod preface;
mod preface_facts;
mod previous_app;
mod reaction;
mod request;
mod session;
mod shown_suggestions;
mod spelling;
mod suggestion;

use std::collections::BTreeSet;
use std::fmt;

use crate::desktop::{AfterCaret, Desktop, LinesBelow, Surroundings, Timestamp};
use crate::diagnostics::KeptItems;
use crate::excerpt::{icons_as_spaces, plain_spaces, without_zero_width_spaces};
use crate::history::{HistoryEntry, HistoryTables};
use crate::inference::{SentenceEnd, TokenCount, TypoCheck};
use crate::key::{Key, Press};
use crate::log_facts::{LogFact, PrefaceCause, PrefaceNumber, PrefaceState};
use crate::prompt::NotesOrigin;
use crate::settings::{
    ClipboardAccess, PersonalizationSettings, ScreenTextApp, ScreenTextSettings, Settings, SuggestionLength,
    SuggestionPlaces, TextLimits, TypoFix, WriterName, WriterNotes,
};
use crate::suggestion_log::SuggestionLog;

use cursor_anchor::CursorCells;
use earlier_writing::needs_new_tables;
use ended_session::KeyEndedSession;
use followed_suggestion::FollowedSuggestion;
use offer::Offer;
use preface::ScreenReads;
use preface_facts::LoggedRequest;
use previous_app::AppScreens;
use session::{InputLineText, Session};
use spelling::Dictionary;
use suggestion::{ends_with_typo, fix_after_delimiter, typed_after_letters};

pub use crate::screen::NoInputLineText;
pub use cursor_anchor::{InputLineOutcome, MirrorAnchor, MirrorAnchorKind};
pub use offer::NoGhostReason;
pub(crate) use preface::ScreenAnswer;
pub use reaction::{AfterAccept, Reaction, WordFix};
pub use suggestion::HidingRule;
pub(crate) use suggestion::split_next_part;

/// Whether the user pressed a key since the input settled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputPace {
    Typing,
    Settled,
}

/// The number of the request, the phrase or the earlier suggestion that an offer comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct OfferSource(u64);

impl OfferSource {
    fn next(self) -> Self {
        Self(self.0.wrapping_add(1))
    }
}

/// Tracks the text at the caret and the model's suggestion for it.
pub(crate) struct Engine {
    session: Option<Session>,
    /// The session that the last key ended before the app handled the key, while the history waits
    /// to keep its text.
    key_ended_session: Option<KeyEndedSession>,
    offer: Offer,
    /// Where the newest offer comes from.
    offer_source: OfferSource,
    unanswered_requests: usize,
    writer_notes: WriterNotes,
    /// Where `writer_notes` come from, which the engine finds when the notes change.
    notes_origin: NotesOrigin,
    writer_name: WriterName,
    clipboard_access: ClipboardAccess,
    suggestion_length: SuggestionLength,
    typo_check: TypoCheck,
    typo_fix: TypoFix,
    sentence_end: SentenceEnd,
    /// The most texts of the history that match the topic of the field, which a prompt shows.
    matching_examples: usize,
    /// The most estimated tokens of the screen text in a prompt.
    screen_tokens: TokenCount,
    /// The most other apps whose screens a prompt shows.
    max_previous_apps: usize,
    /// The most estimated tokens of the screens of all the other apps in a prompt.
    previous_screens_tokens: TokenCount,
    /// How much text before the caret a session keeps.
    text_limits: TextLimits,
    screen_reads: ScreenReads,
    /// The apps that the user used in the last minutes, with their newest screen reads.
    app_screens: AppScreens,
    /// The cell of the block cursor in each app whose field shows its text only on the screen.
    cursor_cells: CursorCells,
    /// Where TypeAlike reads the screen text, and whether a session uses the screen text of other
    /// apps.
    screen_text: ScreenTextSettings,
    /// The apps and the websites where suggestions show, for the websites whose window a session
    /// in another app must not read.
    suggestion_places: SuggestionPlaces,
    personalization: PersonalizationSettings,
    /// The earlier writing of the user, oldest first.
    history: Vec<HistoryEntry>,
    /// Whether `history` changed since the last [`Engine::history_to_save`].
    has_unsaved_history: bool,
    /// The preference for the words of each pool of `history`, the phrases that it repeats and the
    /// words after its runs of words, which have none when the word choice is off.
    tables: HistoryTables,
    /// The newest version of a word bias of `tables`.
    word_bias_version: u64,
    /// The words of `history` in lowercase, which a suggestion may write although no dictionary
    /// knows them.
    history_words: BTreeSet<String>,
    /// The newest time of the clock of the desktop, read at the start of each session.
    clock: Option<Timestamp>,
    /// The time of the clock when the engine built `tables`.
    tables_clock: Option<Timestamp>,
    /// The dictionary of the OS that cuts a suggestion before a word that the model made up, if
    /// the platform has one.
    dictionary: Option<Dictionary>,
    /// Whether the user rejected a suggestion in the field, so that the keys there get none.
    is_field_paused: bool,
    /// Whether the text before the caret changed after the last suggestion, so that the input
    /// settle asks for one: the OS repeated a held key, or a read of the field changed the text.
    is_suggestion_due: bool,
    input_pace: InputPace,
    /// The last key that the user pressed. After a dead key, its accent waits in the app for the
    /// next key.
    last_key: Option<Key>,
    /// The rule that hid the suggestion of the completion of the newest request.
    hiding_rule: Option<HidingRule>,
    /// Why the answer of the last completion shows no ghost text, when no rule hid it.
    no_ghost_reason: Option<NoGhostReason>,
    /// What the newest read of the screen gave the session from its input line.
    input_line_outcome: Option<InputLineOutcome>,
    /// Whether the engine collects the facts for the suggestion log.
    suggestion_log: SuggestionLog,
    /// The facts for the suggestion log that the shell did not get yet.
    log_facts: Vec<LogFact>,
    /// The number of the newest preface in the suggestion log.
    newest_preface_number: PrefaceNumber,
    /// The newest request for a suggestion, while the suggestion log is on.
    logged_request: Option<LoggedRequest>,
    /// The suggestion of a completion that did not end yet, while the suggestion log is on.
    followed_suggestion: Option<FollowedSuggestion>,
}

impl Default for Engine {
    /// Returns an engine that uses the default settings.
    fn default() -> Self {
        let settings = Settings::default();
        let mut engine = Self {
            session: None,
            key_ended_session: None,
            offer: Offer::default(),
            offer_source: OfferSource::default(),
            unanswered_requests: 0,
            writer_notes: WriterNotes(String::new()),
            notes_origin: NotesOrigin::Own,
            writer_name: WriterName::default(),
            clipboard_access: ClipboardAccess::default(),
            suggestion_length: SuggestionLength::default(),
            typo_check: TypoCheck::Off,
            typo_fix: TypoFix::default(),
            sentence_end: SentenceEnd::default(),
            matching_examples: 0,
            screen_tokens: TokenCount(0),
            max_previous_apps: 0,
            previous_screens_tokens: TokenCount(0),
            text_limits: settings.text_limits(),
            screen_reads: ScreenReads::default(),
            app_screens: AppScreens::default(),
            cursor_cells: CursorCells::default(),
            screen_text: ScreenTextSettings::default(),
            suggestion_places: SuggestionPlaces::default(),
            personalization: PersonalizationSettings::default(),
            history: Vec::new(),
            has_unsaved_history: false,
            tables: HistoryTables::default(),
            word_bias_version: 0,
            history_words: BTreeSet::new(),
            clock: None,
            tables_clock: None,
            dictionary: None,
            is_field_paused: false,
            is_suggestion_due: false,
            input_pace: InputPace::Settled,
            last_key: None,
            hiding_rule: None,
            no_ghost_reason: None,
            input_line_outcome: None,
            suggestion_log: SuggestionLog::Off,
            log_facts: Vec::new(),
            newest_preface_number: PrefaceNumber::default(),
            logged_request: None,
            followed_suggestion: None,
        };
        engine.use_settings(&settings);
        engine
    }
}

impl fmt::Debug for Engine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Engine")
            .field("text_before_chars", &self.text_before_caret().chars().count())
            .field("is_growing", &matches!(self.offer, Offer::Growing { .. }))
            .field("has_suggestion", &!self.offer.shown().is_empty())
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// Uses the writer name, the writer notes, the clipboard access, the personalization, the
    /// number of matching examples, the budgets of the screen text and of the screens of other apps,
    /// the access to these screens and the limits of the text before the caret of `settings` from
    /// the next session on. When the screen text of other apps is off, it forgets their screens.
    /// Uses its suggestion length, its typo rule, its typo fix and its sentence end from the next
    /// request on.
    pub(crate) fn use_settings(&mut self, settings: &Settings) {
        let needs_new_tables = needs_new_tables(&self.personalization, &settings.personalization);
        if settings.writer_notes != self.writer_notes {
            self.notes_origin = NotesOrigin::of(&settings.writer_notes);
            self.writer_notes = settings.writer_notes.clone();
        }
        self.writer_name = settings.writer_name.clone();
        self.personalization = settings.personalization.clone();
        self.clipboard_access = settings.clipboard_access;
        self.suggestion_length = settings.suggestion_length_in_use();
        self.typo_check = settings.typo_check();
        self.typo_fix = settings.typo_fix;
        self.sentence_end = settings.sentence_end;
        self.matching_examples = settings.matching_examples();
        self.screen_tokens = settings.screen_tokens();
        self.max_previous_apps = settings.max_previous_apps();
        self.previous_screens_tokens = settings.previous_screens_tokens();
        let stops_terminals =
            self.screen_text.uses_recent_terminals() && !settings.screen_text.uses_recent_terminals();
        self.screen_text = settings.screen_text.clone();
        if stops_terminals || !self.screen_text.uses_previous_app() {
            self.app_screens.forget();
        }
        self.suggestion_places = settings.suggestion_places.clone();
        self.text_limits = settings.text_limits();
        self.drop_reply_words_when_off();
        if needs_new_tables {
            self.refresh_tables();
        }
    }

    /// Updates the text at the caret for a key pressed in the focused field of `desktop`. A key
    /// that the OS repeats changes the text, but asks for no suggestion until
    /// [`suggest_when_due`](Self::suggest_when_due). A dead key keeps the ghost text, and the key
    /// after it goes to the accent in the app: Tab and Escape then do not act on the ghost text.
    pub(crate) fn on_key(&mut self, key: Key, press: Press, desktop: &dyn Desktop) -> Reaction {
        self.input_pace = InputPace::Typing;
        let is_after_dead_key = self.last_key.replace(key) == Some(Key::Dead);
        if let Some(session) = &mut self.session {
            session.has_untouched_request = false;
        }
        if key != Key::Enter {
            self.read_field_after_enter(desktop);
        }
        self.follow_key_ended_session_at(key, desktop);
        match key {
            Key::Char(character) if !character.is_control() => {
                self.start_session(desktop)
                    .append_text(character.encode_utf8(&mut [0; 4]));
                self.on_typed(character, press)
            }
            Key::Backspace => {
                self.start_session(desktop).delete_last_character();
                self.suggest_after(press)
            }
            Key::Tab if !is_after_dead_key && desktop.is_ghost_shown() => self.accept(desktop),
            Key::Escape if !is_after_dead_key && desktop.is_ghost_shown() => self.pause_field(),
            // The keys before Escape can belong to a list over the window, which Escape closes.
            Key::Escape if self.is_in_unproven_window() => self.reset(),
            Key::Escape => self.reject(),
            Key::Dead => self.offer.reaction(),
            Key::Enter => self.wait_for_new_line(desktop, press),
            Key::Tab => self.reset(),
            Key::Char(_) | Key::Other => self.end_session_at_key(desktop),
        }
    }

    /// Whether the line of the caret has no text after the caret, also without a session, as a look
    /// that sees `after` shows it. `false` in a field that hides that line, because text can follow
    /// the caret there.
    #[must_use]
    pub(crate) fn is_caret_at_line_end(&self, after: AfterCaret) -> bool {
        self.session
            .as_ref()
            .is_none_or(|session| session.is_caret_at_line_end(after))
    }

    /// What the field shows on the lines below the line of the caret, as the text after the caret
    /// of the session shows it. Without a session, the lines are empty.
    #[must_use]
    pub(crate) fn lines_below_caret(&self) -> LinesBelow {
        self.session
            .as_ref()
            .map_or(LinesBelow::Empty, Session::lines_below)
    }

    /// Ends the session, for when the caret moved somewhere unknown. The history keeps the text
    /// before the caret, and the text of a session that a key ended, when the personalization
    /// allows it.
    pub(crate) fn reset(&mut self) -> Reaction {
        self.keep_key_ended_session();
        if let Some(session) = self.take_session() {
            self.keep_text_of(&session);
        }
        self.end_offer();
        Reaction::Hide
    }

    /// Ends the session, for when suggestions turn off in its place. The history keeps none of its
    /// text.
    pub(crate) fn discard_session(&mut self) {
        self.take_session();
        self.end_offer();
    }

    fn end_offer(&mut self) {
        self.offer = Offer::Idle;
        self.is_suggestion_due = false;
    }

    /// Ends the pause of the suggestions in the field, so that the next key there gets a suggestion
    /// again.
    pub(crate) fn end_field_pause(&mut self) {
        self.is_field_paused = false;
    }

    /// The number of the items in each collection of the engine that grows while TypeAlike runs.
    #[must_use]
    pub(crate) fn kept_items(&self) -> KeptItems {
        KeptItems {
            history_entries: self.history.len(),
            history_words: self.history_words.len(),
            dictionary_answers: self.dictionary.as_ref().map_or(0, Dictionary::kept_answers),
            shown_suggestions: self
                .session
                .as_ref()
                .map_or(0, |session| session.shown_suggestions.count()),
            conversation_lines: self.screen_reads.conversation_lines(),
        }
    }

    /// Whether a session runs.
    #[must_use]
    pub(crate) fn has_session(&self) -> bool {
        self.session.is_some()
    }

    /// Whether [`on_key`](Self::on_key) with `key` starts a session: a key that types or deletes a
    /// character while no session runs.
    #[must_use]
    pub(crate) fn starts_session_with(&self, key: Key) -> bool {
        key.edits_text() && self.session.is_none()
    }

    /// Whether the ghost text has a suggestion or a fix, or the completion of the newest request
    /// still runs and can give one.
    #[must_use]
    pub(crate) fn has_offer(&self) -> bool {
        !matches!(self.offer, Offer::Idle)
    }

    /// Whether the ghost text is a part of the completion of the newest request, which still
    /// runs.
    #[must_use]
    pub(crate) fn shows_running_part(&self) -> bool {
        matches!(&self.offer, Offer::Growing { shown, .. } if !shown.is_empty())
    }

    /// Notes that the input settled, so that a preface with few new words waits no more.
    pub(crate) fn end_typing(&mut self) {
        self.input_pace = InputPace::Settled;
    }

    /// Whether a suggestion runs or shows, and the user pressed no key after its request.
    fn has_untouched_offer(&self) -> bool {
        self.has_offer()
            && self
                .session
                .as_ref()
                .is_some_and(|session| session.has_untouched_request)
    }

    /// Whether a suggestion runs or shows, and the last key accepted no part of it.
    pub(crate) fn has_unaccepted_offer(&self) -> bool {
        self.has_untouched_offer() || (self.has_offer() && self.last_key != Some(Key::Tab))
    }

    /// The app of the session, if a session runs in an app with an id.
    #[must_use]
    pub(crate) fn session_app(&self) -> Option<&ScreenTextApp> {
        self.session.as_ref()?.field.app.as_ref()
    }

    /// The host of the website of the session, if a session runs on a website.
    #[must_use]
    pub(crate) fn session_domain(&self) -> Option<&str> {
        self.session.as_ref()?.field.domain.as_deref()
    }

    /// Whether a session runs in a private window of a browser.
    #[must_use]
    pub(crate) fn is_session_in_private_window(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|session| session.field.is_private_window)
    }

    /// Returns the session, and starts it with what surrounds the caret in `desktop` when there
    /// is none.
    fn start_session(&mut self, desktop: &dyn Desktop) -> &mut Session {
        if self.session.is_none() {
            self.follow_clock(desktop);
        }
        let has_earlier_read = self.screen_reads.is_reading();
        let session = self.session.take().unwrap_or_else(|| {
            let surroundings = read_surroundings(desktop);
            let built = self.build_preface(&surroundings, desktop);
            let mut session = Session::new(built.preface, &surroundings, desktop.now(), self.text_limits);
            session.found_apps = built.found_apps;
            session.logged_preface =
                self.note_new_preface(built.contents, PrefaceCause::SessionStart, PrefaceState::InUse);
            session.reply_to = self.reply_words(&surroundings);
            if has_earlier_read {
                session.input_line = InputLineText::Closed;
            }
            session
        });
        self.session.insert(session)
    }

    fn on_typed(&mut self, character: char, press: Press) -> Reaction {
        if let Offer::Fix(fix) = &self.offer
            && let Some(kept) = fix_after_delimiter(fix, character)
        {
            self.offer = Offer::Fix(kept);
            return self.offer.reaction();
        }
        self.follow_typed(character);
        let rest = match self.offer.shown().strip_prefix(character) {
            Some(rest) if !rest.is_empty() => rest.to_owned(),
            _ if self.keeps_completion_after(character) => String::new(),
            _ => return self.suggest_after(press),
        };
        self.offer.take(character.encode_utf8(&mut [0; 4]), &rest);
        self.offer.reaction()
    }

    fn accept(&mut self, desktop: &dyn Desktop) -> Reaction {
        if let Offer::Fix(fix) = &self.offer {
            let fix = fix.clone();
            return self.accept_fix(fix, desktop);
        }
        let suggestion = self.offer.shown().to_owned();
        let Some(session) = self.session.as_mut().filter(|_| !suggestion.is_empty()) else {
            return self.reset();
        };
        let (part, rest) = split_next_part(&suggestion);
        session.append_text(part);
        session.has_accepted = true;
        self.follow_accepted(part);
        self.offer.take(part, rest);
        Reaction::Accept {
            text: part.to_owned(),
            then: self.after_accept(rest),
        }
    }

    /// Replaces the typo of `fix` before the caret with its word, and keeps the rest as the ghost
    /// text. When the field of `desktop` shows that the app changed the typo, it replaces nothing
    /// and ends the session, so that the next key starts from the text of the field.
    fn accept_fix(&mut self, fix: WordFix, desktop: &dyn Desktop) -> Reaction {
        if is_typo_changed_in(desktop, &fix) {
            self.reset();
            return Reaction::Swallow;
        }
        let Some(session) = self.session.as_mut() else {
            return self.reset();
        };
        session.replace_end(&fix.typo, &fix.word);
        session.has_accepted = true;
        self.follow_accepted_fix(&fix);
        self.offer.take(&fix.word, &fix.rest);
        Reaction::Replace {
            deleted: fix.typo.chars().count(),
            then: self.after_accept(&fix.rest),
            text: fix.word,
        }
    }

    /// Returns what follows a part that Tab typed: `rest`, the rest of the suggestion, else what a
    /// typed key gets, also the turn after the key. A completion that still runs gets no new
    /// request, because it can add words.
    fn after_accept(&mut self, rest: &str) -> AfterAccept {
        if !rest.is_empty() {
            return AfterAccept::Rest(rest.to_owned());
        }
        let next = if matches!(self.offer, Offer::Growing { .. }) {
            Reaction::Hide
        } else {
            self.suggest_after(Press::First)
        };
        AfterAccept::Next(Box::new(next))
    }

    /// Returns the text before the caret in the session, empty without a session.
    #[must_use]
    pub(crate) fn text_before_caret(&self) -> &str {
        self.session
            .as_ref()
            .map_or("", |session| session.text_before.as_str())
    }
}

/// Whether the field of `desktop` shows other text than the typo of `fix`, because the app changed
/// the word at the space or the sign that the fix kept, as an autocorrect does. It reads the field
/// only for a fix that kept a space or a sign, also with the typed start of the next word after
/// that space. A field without text counts as unchanged.
fn is_typo_changed_in(desktop: &dyn Desktop, fix: &WordFix) -> bool {
    !typed_after_letters(fix).is_empty()
        && read_surroundings(desktop)
            .field_text
            .is_some_and(|field_text| !ends_with_typo(&field_text.before_caret, fix))
}

/// Reads what surrounds the caret in `desktop`, with plain spaces for no-break spaces and icons,
/// and no zero-width spaces in the field text. A web editor shows a space that the user typed at
/// the end of a text as a no-break space.
fn read_surroundings(desktop: &dyn Desktop) -> Surroundings {
    let mut surroundings = desktop.surroundings();
    if let Some(field_text) = &mut surroundings.field_text {
        field_text.before_caret = plain_field_text(&field_text.before_caret);
        field_text.after_caret = plain_field_text(&field_text.after_caret);
    }
    surroundings
}

fn plain_field_text(text: &str) -> String {
    without_zero_width_spaces(&icons_as_spaces(&plain_spaces(text)))
}

#[cfg(test)]
mod tests;
