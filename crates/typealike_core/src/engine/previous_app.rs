//! Keeps the screen text of the apps that the user used in the last minutes, so that a session in
//! another app can show the screens of these apps. When it keeps no read of an app that the user
//! left, it reads the window of that app once.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use crate::desktop::{
    AppWindow, Desktop, Field, OcrRead, ScreenRead, ScreenReadId, ScreenRect, ScreenText, Surroundings,
    Timestamp,
};
use crate::excerpt::estimated_tokens;
use crate::history::topic_words;
use crate::inference::TokenCount;
use crate::log_facts::{LeftOutApp, NoScreenReason, OtherAppFact, OtherAppFacts};
use crate::place;
use crate::private_window;
use crate::prompt::PreviousScreen;
use crate::screen::{self, FieldContent, LineScope};
use crate::settings::{HistoryAccess, HistoryScope, is_terminal};

use super::preface::newest_lines;
use super::{Engine, read_surroundings};

/// The age after which the screen of another app has no relation to the text that the user types.
pub(crate) const MAX_PREVIOUS_SCREEN_AGE: Duration = Duration::from_mins(10);
/// The most estimated tokens of the screen text of one other app in a prompt.
const PREVIOUS_SCREEN_TOKENS: TokenCount = TokenCount(300);
/// The fewest estimated tokens of a part of a screen, about 4 lines. Fewer tell nothing.
const MIN_PART_TOKENS: u32 = 50;

/// The newest screen read in an app.
#[derive(Clone)]
struct AppScreen {
    text: ScreenText,
    /// The lines of `text` that a prompt can show.
    scope: LineScope,
    /// The domain of the web page of the read, if any.
    domain: Option<String>,
    read_at: Timestamp,
    /// Whether the app can show other lines now, because a later read of its screen waits.
    is_outdated: bool,
}

impl AppScreen {
    /// Returns the lines nearest to the field or the caret of the read that fit in `budget`, in
    /// reading order. The lines of the field stay, because the prompt of the other app does not
    /// show that field.
    fn lines_near_field(&self, budget: TokenCount) -> String {
        let nearby = screen::nearby_lines(&self.text, FieldContent::Hidden { typed: "" }, budget, self.scope);
        nearby
            .above
            .into_iter()
            .chain(nearby.below)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// An app that the user used, from the settles of the input in it.
struct UsedApp {
    app_id: String,
    app_name: Option<String>,
    /// The first settle of the input in the app since the focus came to it.
    since: Timestamp,
    /// The first settle of the input in the next app, or `None` while the app has the focus.
    left_at: Option<Timestamp>,
    /// Whether the engine reads no window of the app after the user leaves it: at the last settle,
    /// the focused window was a private window, or the focus was in a terminal panel that gives no
    /// screen to other apps.
    is_window_hidden: bool,
    /// The domain of the web page of the last settle in a web page of the app. A settle outside
    /// each web page, as in the address bar, keeps it.
    domain: Option<String>,
    /// Whether the user typed a secret in the app, as in a sign-in window.
    has_secret: bool,
    /// Whether the engine asked for a read of the window of the app since the user left it.
    is_read_asked: bool,
    screen: Option<Rc<AppScreen>>,
}

impl UsedApp {
    /// The focused app of `surroundings` at `now`, without a screen read. `None` without an app id.
    fn of(surroundings: &Surroundings, now: Timestamp) -> Option<Self> {
        Some(Self {
            app_id: surroundings.app_id.clone()?,
            app_name: surroundings.app_name.clone(),
            since: now,
            left_at: None,
            is_window_hidden: private_window::is_private_window(surroundings),
            domain: surroundings.domain.clone(),
            has_secret: false,
            is_read_asked: false,
            screen: None,
        })
    }

    /// Whether the kept read came after the focus came to the app, on the website of the last
    /// settle there, and no later read waits.
    fn has_read_since_focus(&self) -> bool {
        self.screen.as_ref().is_some_and(|screen| {
            screen.read_at >= self.since && screen.domain == self.domain && !screen.is_outdated
        })
    }
}

/// A read of the window of an app that does not have the focus, which waits for its answer.
struct AppWindowWait {
    id: ScreenReadId,
    app_id: String,
    domain: Option<String>,
}

/// The screens of other apps that a preface shows, the newest first, and where each comes from for
/// the suggestion log.
pub(super) struct OtherApps {
    pub(super) screens: Vec<PreviousScreen>,
    pub(super) facts: OtherAppFacts,
    /// What the session keeps for its next preface.
    pub(super) found: FoundApps,
}

/// The reads of other apps that the start of a session found.
#[derive(Clone, Default)]
pub(super) struct FoundApps {
    /// The reads that a preface can show, the newest app first.
    screens: Vec<FoundScreen>,
    left_out: Vec<LeftOutApp>,
}

/// The read of an app that a preface can show.
#[derive(Clone)]
struct FoundScreen {
    /// The place of the app in the order of use, where 1 is the app that the user used last.
    rank: usize,
    read: Rc<AppScreen>,
    /// The time from the read to the start of the session.
    read_age: Duration,
    /// The name of the app and all the lines of the read that a preface can show.
    shown: PreviousScreen,
    /// Whether the prefaces show the read. It stays true for the rest of the session, so that the
    /// start of the prompt does not change back and forth.
    is_related: bool,
}

impl FoundApps {
    /// Notes which reads share one of `words`, the topic words of the text of the user.
    fn relate_to(&mut self, words: &BTreeSet<String>) {
        for found in &mut self.screens {
            found.is_related |= found.shares_one_of(words);
        }
    }
}

impl FoundScreen {
    fn shares_one_of(&self, words: &BTreeSet<String>) -> bool {
        !topic_words(&self.shown.lines).is_disjoint(words)
    }
}

/// The apps that the user used in the last minutes, the app with the focus first, each with its
/// newest screen read.
#[derive(Default)]
pub(super) struct AppScreens {
    used: Vec<UsedApp>,
    window_read: Option<AppWindowWait>,
    /// The ids of the apps in whose window a look found a terminal that the app draws.
    apps_with_drawn_terminals: BTreeSet<String>,
}

impl AppScreens {
    /// Notes that `app` has the focus, and forgets the apps that the user left more than
    /// [`MAX_PREVIOUS_SCREEN_AGE`] before. A focus change in the same app, such as a click, keeps
    /// the time when the focus came to it.
    fn note_focus(&mut self, mut app: UsedApp) {
        if let Some(focused) = self.focused_mut(&app.app_id) {
            focused.is_window_hidden = app.is_window_hidden;
            focused.domain = app.domain.or(focused.domain.take());
            return;
        }
        let now = app.since;
        if let Some(left) = self.used.first_mut() {
            left.left_at = Some(now);
        }
        if let Some(used_before) = self.used.iter().position(|used| used.app_id == app.app_id) {
            app.screen = self.used.remove(used_before).screen;
        }
        self.used
            .retain(|used| used.left_at.is_some_and(|left_at| is_recent(left_at, now)));
        self.used.insert(0, app);
    }

    /// The id of the app that had the focus at the last settle of the input.
    pub(super) fn focused_app_id(&self) -> Option<&str> {
        self.used.first().map(|focused| focused.app_id.as_str())
    }

    fn focused_mut(&mut self, app_id: &str) -> Option<&mut UsedApp> {
        self.used.first_mut().filter(|focused| focused.app_id == app_id)
    }

    /// Forgets the read of `app_id`, and keeps the reads of its window off until the focus leaves
    /// it and comes back.
    fn forget_app(&mut self, app_id: &str) {
        for app in self.used.iter_mut().filter(|app| app.app_id == app_id) {
            app.screen = None;
            app.has_secret = true;
        }
        self.window_read.take_if(|wait| wait.app_id == app_id);
    }

    /// Forgets the used apps and their screens, but not which apps draw a terminal.
    pub(super) fn forget(&mut self) {
        self.used.clear();
        self.window_read = None;
    }

    /// Notes that the app with `app_id` draws a terminal in its window.
    pub(super) fn note_drawn_terminal(&mut self, app_id: String) {
        self.apps_with_drawn_terminals.insert(app_id);
    }
}

/// Whether `then` is at most [`MAX_PREVIOUS_SCREEN_AGE`] before `now`.
fn is_recent(then: Timestamp, now: Timestamp) -> bool {
    Duration::from_secs(now.0.saturating_sub(then.0)) <= MAX_PREVIOUS_SCREEN_AGE
}

impl Engine {
    /// Keeps the newest screen read of the focused app of `desktop`, for a session in another app.
    /// It keeps none from an app that gives no screen to other apps
    /// ([`Engine::gives_previous_screen`]), from a field that gets no suggestions, from a private
    /// window, or from a window without a field. A terminal inside another app gives its screen only
    /// while [`Engine::uses_recent_terminals`]. The session tells a terminal that the app draws in
    /// its window also while the platform does not, as when a search ran out of time.
    pub(super) fn keep_app_screen(&mut self, desktop: &dyn Desktop) {
        let (Some(text), Some(read_at)) = (self.screen_reads.text().cloned(), desktop.now()) else {
            return;
        };
        let surroundings = read_surroundings(desktop);
        let Some(app) = UsedApp::of(&surroundings, read_at) else {
            return;
        };
        let is_drawn_terminal = self.drawn_terminal_cursor().is_some();
        let hides_terminal_panel = is_terminal_panel(&surroundings) && !self.uses_recent_terminals();
        let is_hidden_place = desktop.field() == Field::Excluded
            || hides_terminal_panel
            || (surroundings.is_window_without_field && !is_drawn_terminal)
            || place::is_excluded_field(&surroundings)
            || app.is_window_hidden;
        if is_hidden_place || !self.gives_previous_screen(&app.app_id, app.domain.as_deref()) {
            return;
        }
        let app_id = app.app_id.clone();
        self.app_screens.note_focus(app);
        if let Some(focused) = self.app_screens.focused_mut(&app_id) {
            focused.screen = Some(Rc::new(AppScreen {
                text: with_newest_output_nearest(
                    text,
                    is_drawn_terminal || is_terminal_panel(&surroundings) || is_terminal(&app_id),
                ),
                scope: LineScope::of(&surroundings),
                domain: surroundings.domain,
                read_at,
                is_outdated: false,
            }));
        }
    }

    /// Notes the focused app of `desktop`, for the read of its window after the user leaves it.
    pub(crate) fn note_focused_app(&mut self, desktop: &dyn Desktop) {
        let surroundings = desktop.surroundings();
        let app = desktop.now().and_then(|now| UsedApp::of(&surroundings, now));
        if let Some(mut app) = app {
            app.is_window_hidden |= is_terminal_panel(&surroundings) && !self.uses_recent_terminals();
            self.app_screens.note_focus(app);
        }
    }

    /// Notes that a read of the focused app waits. When the user leaves the app before that read, a
    /// session in the next app reads the window of the app.
    pub(crate) fn note_waiting_read(&mut self) {
        let focused = self.app_screens.used.first_mut();
        if let Some(screen) = focused.and_then(|focused| focused.screen.as_mut()) {
            Rc::make_mut(screen).is_outdated = true;
        }
    }

    /// Forgets the screen of the focused app of `desktop`, for when the user types a secret there,
    /// as in a sign-in window. Until the focus leaves the app and comes back, the engine reads no
    /// window of it.
    pub(crate) fn forget_app_screen(&mut self, desktop: &dyn Desktop) {
        self.note_focused_app(desktop);
        if let Some(app_id) = desktop.surroundings().app_id {
            self.app_screens.forget_app(&app_id);
        }
    }

    /// Starts a read of the window of the newest app that the user left and whose window needs a
    /// read ([`Engine::needs_window_read`]), and returns its id and its window. One read runs at a
    /// time. It starts none before the input settles in the focused app of `desktop`. The read can
    /// use `ocr` after the read of the tree ([`AppWindow::ocr_after`]).
    pub(crate) fn start_app_window_read(
        &mut self,
        desktop: &dyn Desktop,
        ocr: Option<OcrRead>,
    ) -> Option<(ScreenReadId, AppWindow)> {
        let now = desktop.now()?;
        let is_settled = self.app_screens.focused_app_id() == desktop.surroundings().app_id.as_deref();
        if !is_settled || self.app_screens.window_read.is_some() {
            return None;
        }
        let position = self
            .app_screens
            .used
            .iter()
            .take(self.max_previous_apps + 1)
            .position(|app| self.needs_window_read(app, now))?;
        let read = self.screen_reads.next_id();
        let app = &mut self.app_screens.used[position];
        app.is_read_asked = true;
        let app_id = app.app_id.clone();
        self.app_screens.window_read = Some(AppWindowWait {
            id: read,
            app_id: app_id.clone(),
            domain: app.domain.clone(),
        });
        Some((read, AppWindow { app_id, ocr }))
    }

    /// Whether the engine must read the window of `app` at `now`: the user left it at most
    /// [`MAX_PREVIOUS_SCREEN_AGE`] ago, it gives its screen to other apps
    /// ([`Engine::gives_previous_screen`]), its window was not private, the user typed no secret
    /// there, and no read of it came or was asked for since the focus came to it.
    fn needs_window_read(&self, app: &UsedApp, now: Timestamp) -> bool {
        app.left_at.is_some_and(|left_at| is_recent(left_at, now))
            && !app.is_read_asked
            && !app.has_secret
            && !app.is_window_hidden
            && !app.has_read_since_focus()
            && self.gives_previous_screen(&app.app_id, app.domain.as_deref())
    }

    /// Whether `read` is the read of the window of another app that waits for its answer.
    pub(crate) fn is_app_window_read(&self, read: ScreenReadId) -> bool {
        self.waiting_app_window_read() == Some(read)
    }

    /// The id of the read of the window of another app that waits for its answer.
    pub(crate) fn waiting_app_window_read(&self) -> Option<ScreenReadId> {
        self.app_screens.window_read.as_ref().map(|wait| wait.id)
    }

    /// Keeps the text of the answer `read` to the read of the window of another app, at the time
    /// of `desktop`, while that app still gives its screen to other apps. Returns whether `read`
    /// answers that read.
    pub(crate) fn on_app_window_read(&mut self, read: ScreenRead, desktop: &dyn Desktop) -> bool {
        let Some(wait) = self.app_screens.window_read.take_if(|wait| wait.id == read.id) else {
            return false;
        };
        let (Some(text), Some(read_at)) = (read.text, desktop.now()) else {
            return true;
        };
        let is_allowed = self.gives_previous_screen(&wait.app_id, wait.domain.as_deref());
        let app = self
            .app_screens
            .used
            .iter_mut()
            .find(|app| is_allowed && app.app_id == wait.app_id);
        if let Some(app) = app {
            app.screen = Some(Rc::new(AppScreen {
                text: with_newest_output_nearest(text, is_terminal(&wait.app_id)),
                scope: LineScope::Window,
                domain: wait.domain,
                read_at,
                is_outdated: false,
            }));
        }
        true
    }

    /// Returns the screens of the other apps that a preface shows in the app of `surroundings` at
    /// `now`, the newest first. An app shows its screen only when it shares a topic word with
    /// `context`, the text that tells what the user writes about, because the text of unrelated apps
    /// gives worse suggestions (`docs/core/prompt.md`). [`shares_of_budget`] splits their budget.
    pub(super) fn other_apps(
        &self,
        surroundings: &Surroundings,
        context: &str,
        now: Option<Timestamp>,
    ) -> OtherApps {
        let mut found = self.session.as_ref().map_or_else(
            || self.found_apps(surroundings, now),
            |session| session.found_apps.clone(),
        );
        found.relate_to(&self.words_of_others(context));
        let (related, unrelated): (Vec<_>, Vec<_>) =
            found.screens.iter().partition(|screen| screen.is_related);
        let sizes = related
            .iter()
            .map(|screen| estimated_tokens(&screen.shown.lines).0)
            .collect::<Vec<_>>();
        let shares = shares_of_budget(self.previous_screens_tokens.0, &sizes);
        let mut screens = Vec::new();
        let mut facts = OtherAppFacts {
            in_prompt: Vec::new(),
            left_out: found.left_out.clone(),
        };
        facts.left_out.extend(unrelated.iter().map(|screen| LeftOutApp {
            rank: screen.rank,
            reason: NoScreenReason::Unrelated,
        }));
        for ((share, size), screen) in shares.into_iter().zip(sizes).zip(related) {
            let is_cut = share != size;
            let lines = if is_cut {
                screen.read.lines_near_field(TokenCount(share))
            } else {
                screen.shown.lines.clone()
            };
            if lines.is_empty() {
                facts.left_out.push(LeftOutApp {
                    rank: screen.rank,
                    reason: NoScreenReason::NoRoom,
                });
                continue;
            }
            facts.in_prompt.push(OtherAppFact {
                rank: screen.rank,
                tokens: estimated_tokens(&lines),
                read_age: screen.read_age,
                is_cut,
            });
            screens.push(PreviousScreen {
                app_name: screen.shown.app_name.clone(),
                lines,
            });
        }
        facts.left_out.sort_by_key(|app| app.rank);
        OtherApps {
            screens,
            facts,
            found,
        }
    }

    /// Whether the last lines of the text of the user in the session have a topic word of an app
    /// whose screen the preface does not show.
    pub(crate) fn names_another_app(&self) -> bool {
        let Some(session) = &self.session else {
            return false;
        };
        let mut hidden = session
            .found_apps
            .screens
            .iter()
            .filter(|screen| !screen.is_related)
            .peekable();
        if hidden.peek().is_none() {
            return false;
        }
        let words = self.words_of_others(&newest_lines(&session.text_before));
        hidden.any(|screen| screen.shares_one_of(&words))
    }

    /// Returns the topic words of `text` without the name of the user, which stands in many windows.
    fn words_of_others(&self, text: &str) -> BTreeSet<String> {
        let mut words = topic_words(text);
        for name in topic_words(&self.writer_name.0) {
            words.remove(&name);
        }
        words
    }

    /// Returns the reads of the last apps that the user used before the app of `surroundings`, at most
    /// `Settings::max_previous_apps` and the newest first, for a session that starts at `now`: the
    /// reads of other apps at most [`MAX_PREVIOUS_SCREEN_AGE`] old, while these apps give their
    /// screens to other apps and the app of `surroundings` gets screens of other apps. It also has the
    /// reason why each other used app gives none.
    fn found_apps(&self, surroundings: &Surroundings, now: Option<Timestamp>) -> FoundApps {
        let (Some(app_id), Some(now)) = (surroundings.app_id.as_deref(), now) else {
            return FoundApps::default();
        };
        let gets_screens = self.shares_with_all_apps(app_id);
        let other_apps = self.app_screens.used.iter().filter(|app| app.app_id != app_id);
        let mut found = FoundApps::default();
        for (app, rank) in other_apps.zip(1..) {
            let screen = if !gets_screens {
                Err(NoScreenReason::SessionScope)
            } else if found.screens.len() == self.max_previous_apps {
                Err(NoScreenReason::MoreAppsThanLimit)
            } else {
                self.shown_screen(app, now)
            };
            match screen {
                Ok((read, shown)) => found.screens.push(FoundScreen {
                    rank,
                    read_age: Duration::from_secs(now.0.saturating_sub(read.read_at.0)),
                    read,
                    shown,
                    is_related: false,
                }),
                Err(reason) => found.left_out.push(LeftOutApp { rank, reason }),
            }
        }
        found
    }

    /// Returns the kept read of `app` and all the lines of it that a prompt at `now` can show, or
    /// why it has none.
    fn shown_screen(
        &self,
        app: &UsedApp,
        now: Timestamp,
    ) -> Result<(Rc<AppScreen>, PreviousScreen), NoScreenReason> {
        let read = app.screen.as_ref().ok_or_else(|| self.reason_without_read(app))?;
        if let Some(reason) = self.setting_against_screen(&app.app_id, read.domain.as_deref()) {
            return Err(reason);
        }
        if !is_recent(read.read_at, now) {
            return Err(NoScreenReason::TooOld);
        }
        let lines = read.lines_near_field(PREVIOUS_SCREEN_TOKENS);
        if lines.trim().is_empty() {
            return Err(NoScreenReason::NoLines);
        }
        let shown = PreviousScreen {
            app_name: app.app_name.clone(),
            lines,
        };
        Ok((Rc::clone(read), shown))
    }

    /// Whether the app of `desktop` gets the screens of other apps.
    pub(crate) fn uses_previous_screens(&self, desktop: &dyn Desktop) -> bool {
        desktop
            .surroundings()
            .app_id
            .is_some_and(|app_id| self.shares_with_all_apps(&app_id))
    }

    /// Whether the screen text of the app with `app_id` on the website of `domain` can go into a
    /// session of another app: the screen text of the previous app is on there, suggestions are not
    /// off on the website, and the app shares its earlier writing with all apps. While
    /// [`Engine::uses_recent_terminals`], each terminal app also gives its screen. Else an app that
    /// draws a terminal in its window gives none, because its window can show that terminal.
    fn gives_previous_screen(&self, app_id: &str, domain: Option<&str>) -> bool {
        self.setting_against_screen(app_id, domain).is_none()
    }

    /// The setting that keeps the screen of the app with `app_id` on the website of `domain` out of
    /// the sessions of other apps, if one does.
    fn setting_against_screen(&self, app_id: &str, domain: Option<&str>) -> Option<NoScreenReason> {
        if !self.screen_text.allows_previous_app(app_id) {
            return Some(NoScreenReason::ScreenTextOff);
        }
        if !self.suggestion_places.allows(None, domain) {
            return Some(NoScreenReason::WebsiteOff);
        }
        let shares_writing = self.shares_with_all_apps(app_id);
        let is_terminal_app = is_terminal(app_id);
        if !shares_writing && !is_terminal_app {
            return Some(NoScreenReason::HistoryScope);
        }
        let draws_terminal = self.app_screens.apps_with_drawn_terminals.contains(app_id);
        let needs_terminal_switch = draws_terminal || !shares_writing;
        (needs_terminal_switch && !self.uses_recent_terminals()).then_some(NoScreenReason::TerminalTextOff)
    }

    /// Why the engine keeps no read of `app`.
    fn reason_without_read(&self, app: &UsedApp) -> NoScreenReason {
        let window_read = self.app_screens.window_read.as_ref();
        let is_waiting = window_read.is_some_and(|wait| wait.app_id == app.app_id);
        if let Some(reason) = self.setting_against_screen(&app.app_id, app.domain.as_deref()) {
            reason
        } else if app.has_secret {
            NoScreenReason::TypedSecret
        } else if app.is_window_hidden {
            NoScreenReason::HiddenWindow
        } else if is_waiting {
            NoScreenReason::ReadNotAnswered
        } else if app.is_read_asked {
            NoScreenReason::ReadWithoutText
        } else {
            NoScreenReason::NoRead
        }
    }

    /// Whether each terminal gives its screen text to the sessions of other apps. While the earlier
    /// writing is off, no app gets the screen of another app, so no terminal gives its screen.
    pub(super) fn uses_recent_terminals(&self) -> bool {
        self.screen_text.uses_recent_terminals() && self.personalization.history == HistoryAccess::On
    }

    /// Whether the app with `app_id` gives its earlier writing to all apps and gets theirs. An app
    /// that keeps no earlier writing, or that uses only its own, gets no screen of another app.
    fn shares_with_all_apps(&self, app_id: &str) -> bool {
        self.personalization.scope_of(app_id) == HistoryScope::AllApps
    }
}

/// Whether the focused field of `surroundings` is the input box of a terminal that an app shows as
/// web content, such as the terminal panel of VS Code.
fn is_terminal_panel(surroundings: &Surroundings) -> bool {
    surroundings.is_caret_line_hidden
}

/// Returns `text` with a caret at the bottom of its field when it is a read of a terminal without a
/// caret, because the newest output of a terminal is at the bottom.
fn with_newest_output_nearest(mut text: ScreenText, is_terminal: bool) -> ScreenText {
    if is_terminal && text.caret.is_none() {
        text.caret = Some(ScreenRect {
            top: text.field.bottom,
            ..text.field
        });
    }
    text
}

/// Splits `budget` over the screens with `sizes`, the newest first. The newest screen takes all it
/// needs. The older screens share the rest evenly, and a short one leaves its rest to the others.
/// A part of a screen gets at least [`MIN_PART_TOKENS`], so a newer screen takes a share below that.
fn shares_of_budget(budget: u32, sizes: &[u32]) -> Vec<u32> {
    let mut left = budget;
    (0..sizes.len())
        .map(|index| {
            let (size, later) = (sizes[index], &sizes[index + 1..]);
            let even_share = left / u32::try_from(later.len() + 1).expect("a prompt shows few screens");
            let takes_all = index == 0 || even_share < MIN_PART_TOKENS;
            let least = if takes_all { left } else { even_share };
            let share = size.min(least.max(left.saturating_sub(later.iter().sum())));
            if share < size.min(MIN_PART_TOKENS) {
                return 0;
            }
            left -= share;
            share
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::desktop::{Confidence, ScreenLine};

    use super::*;

    #[test]
    fn newest_screen_takes_all_it_needs_and_the_older_screens_share_the_rest() {
        let cases: [(u32, &[u32], &[u32]); 8] = [
            (600, &[], &[]),
            (600, &[300], &[300]),
            (600, &[300, 300], &[300, 300]),
            (600, &[300, 300, 300], &[300, 150, 150]),
            (600, &[300, 300, 90], &[300, 210, 90]),
            (600, &[300, 90, 300], &[300, 90, 210]),
            (300, &[300, 300, 300], &[300, 0, 0]),
            (300, &[90, 300, 300], &[90, 105, 105]),
        ];

        let shares = cases.map(|(budget, sizes, _)| shares_of_budget(budget, sizes));

        assert_eq!(shares, cases.map(|(_, _, expected)| expected.to_vec()));
    }

    /// An app that the user left, whose screen has `line_count` lines of about 10 tokens.
    fn left_app(app_id: &str, line_count: i32) -> UsedApp {
        let line = |index| ScreenLine {
            text: "See you at the lake on Friday.".to_owned(),
            confidence: Confidence::CERTAIN,
            frame: ScreenRect {
                left: 0,
                top: 20 * index,
                right: 500,
                bottom: 20 * index + 18,
            },
        };
        let text = ScreenText {
            lines: (0..line_count).map(line).collect(),
            ..ScreenText::default()
        };
        UsedApp {
            app_id: app_id.to_owned(),
            app_name: None,
            since: Timestamp(0),
            left_at: Some(Timestamp(0)),
            is_window_hidden: false,
            domain: None,
            has_secret: false,
            is_read_asked: false,
            screen: Some(Rc::new(AppScreen {
                text,
                scope: LineScope::Window,
                domain: None,
                read_at: Timestamp(0),
                is_outdated: false,
            })),
        }
    }

    #[test]
    fn screen_without_room_in_the_budget_gives_its_reason() {
        let mut engine = Engine {
            max_previous_apps: 2,
            previous_screens_tokens: TokenCount(300),
            ..Engine::default()
        };
        engine.app_screens.used = vec![
            left_app("com.example.first", 27),
            left_app("com.example.second", 27),
        ];
        let surroundings = Surroundings {
            app_id: Some("com.example.chat".to_owned()),
            ..Surroundings::default()
        };

        let other_apps = engine.other_apps(&surroundings, "See you on Friday", Some(Timestamp(0)));

        let ranks = other_apps
            .facts
            .in_prompt
            .iter()
            .map(|app| app.rank)
            .collect::<Vec<_>>();
        let no_room = LeftOutApp {
            rank: 2,
            reason: NoScreenReason::NoRoom,
        };
        assert_eq!((ranks, other_apps.facts.left_out), (vec![1], vec![no_room]));
    }

    #[test]
    fn screen_that_would_show_only_a_fragment_gives_its_share_to_a_newer_screen_or_goes() {
        let cases: [(&[u32], &[u32]); 3] = [
            (&[240, 300, 300], &[240, 60, 0]),
            (&[280, 300, 300], &[280, 0, 0]),
            (&[280, 15, 300], &[280, 15, 0]),
        ];

        let shares = cases.map(|(sizes, _)| shares_of_budget(300, sizes));

        assert_eq!(shares, cases.map(|(_, expected)| expected.to_vec()));
    }
}
