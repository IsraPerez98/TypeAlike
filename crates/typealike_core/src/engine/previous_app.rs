//! Keeps the screen text of the apps that the user used in the last minutes, so that a session in
//! another app can show the screen of the app that the user used just before. When it keeps no read
//! of an app that the user left, it reads the window of that app once.

use std::time::Duration;

use crate::desktop::{
    AppWindow, Desktop, Field, OcrRead, ScreenRead, ScreenReadId, ScreenText, Surroundings, Timestamp,
};
use crate::inference::TokenCount;
use crate::place;
use crate::private_window;
use crate::prompt::PreviousScreen;
use crate::screen::{self, FieldContent, LineScope};
use crate::settings::HistoryScope;

use super::{Engine, read_surroundings};

/// The age after which the screen of another app has no relation to the text that the user types.
pub(crate) const MAX_PREVIOUS_SCREEN_AGE: Duration = Duration::from_mins(10);
/// The most apps whose window a session can read before its prompt.
const MAX_PREVIOUS_APPS: usize = 3;
/// The most estimated tokens of the screen text of the previous app in a prompt.
const PREVIOUS_SCREEN_TOKENS: TokenCount = TokenCount(300);

/// The newest screen read in an app.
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

/// An app that the user used, from the settles of the input in it.
struct UsedApp {
    app_id: String,
    app_name: Option<String>,
    /// The first settle of the input in the app since the focus came to it.
    since: Timestamp,
    /// The first settle of the input in the next app, or `None` while the app has the focus.
    left_at: Option<Timestamp>,
    /// Whether the focused window of the app was a private window at the last settle.
    is_private_window: bool,
    /// The domain of the web page of the last settle in a web page of the app. A settle outside
    /// each web page, as in the address bar, keeps it.
    domain: Option<String>,
    /// Whether the user typed a secret in the app, as in a sign-in window.
    has_secret: bool,
    /// Whether the engine asked for a read of the window of the app since the user left it.
    is_read_asked: bool,
    screen: Option<AppScreen>,
}

impl UsedApp {
    /// The focused app of `surroundings` at `now`, without a screen read. `None` without an app id.
    fn of(surroundings: &Surroundings, now: Timestamp) -> Option<Self> {
        Some(Self {
            app_id: surroundings.app_id.clone()?,
            app_name: surroundings.app_name.clone(),
            since: now,
            left_at: None,
            is_private_window: private_window::is_private_window(surroundings),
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

/// The apps that the user used in the last minutes, the app with the focus first, each with its
/// newest screen read.
#[derive(Default)]
pub(super) struct AppScreens {
    used: Vec<UsedApp>,
    window_read: Option<AppWindowWait>,
}

impl AppScreens {
    /// Notes that `app` has the focus, and forgets the apps that the user left more than
    /// [`MAX_PREVIOUS_SCREEN_AGE`] before. A focus change in the same app, such as a click, keeps
    /// the time when the focus came to it.
    fn note_focus(&mut self, mut app: UsedApp) {
        if let Some(focused) = self.focused_mut(&app.app_id) {
            focused.is_private_window = app.is_private_window;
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

    pub(super) fn forget(&mut self) {
        *self = Self::default();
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
    /// window or from a terminal that the app draws in its window. That terminal also counts while
    /// the platform does not tell that its window has no field, as when a search ran out of time.
    pub(super) fn keep_app_screen(&mut self, desktop: &dyn Desktop) {
        let (Some(text), Some(read_at)) = (self.screen_reads.text().cloned(), desktop.now()) else {
            return;
        };
        let surroundings = read_surroundings(desktop);
        let Some(app) = UsedApp::of(&surroundings, read_at) else {
            return;
        };
        let is_hidden_place = desktop.field() == Field::Excluded
            || surroundings.is_window_without_field
            || self.drawn_terminal_cursor().is_some()
            || place::is_excluded_field(&surroundings)
            || app.is_private_window;
        if is_hidden_place || !self.gives_previous_screen(&app.app_id, app.domain.as_deref()) {
            return;
        }
        let app_id = app.app_id.clone();
        self.app_screens.note_focus(app);
        if let Some(focused) = self.app_screens.focused_mut(&app_id) {
            focused.screen = Some(AppScreen {
                text,
                scope: LineScope::of(&surroundings),
                domain: surroundings.domain,
                read_at,
                is_outdated: false,
            });
        }
    }

    /// Notes the focused app of `desktop`, for the read of its window after the user leaves it.
    pub(crate) fn note_focused_app(&mut self, desktop: &dyn Desktop) {
        let app = desktop
            .now()
            .and_then(|now| UsedApp::of(&desktop.surroundings(), now));
        if let Some(app) = app {
            self.app_screens.note_focus(app);
        }
    }

    /// Notes that a read of the focused app waits. When the user leaves the app before that read, a
    /// session in the next app reads the window of the app.
    pub(crate) fn note_waiting_read(&mut self) {
        let focused = self.app_screens.used.first_mut();
        if let Some(screen) = focused.and_then(|focused| focused.screen.as_mut()) {
            screen.is_outdated = true;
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
            .take(MAX_PREVIOUS_APPS + 1)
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
            && !app.is_private_window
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
            app.screen = Some(AppScreen {
                text,
                scope: LineScope::Window,
                domain: wait.domain,
                read_at,
                is_outdated: false,
            });
        }
        true
    }

    /// Returns the screen of the app that the user used just before the app of `surroundings`, for
    /// a session that starts at `now`: the read of the last other app with a read at most
    /// [`MAX_PREVIOUS_SCREEN_AGE`] old, while that app gives its screen to other apps and the app of
    /// `surroundings` gets screens of other apps. A session keeps the screen that it got at its
    /// start.
    pub(super) fn previous_screen(
        &self,
        surroundings: &Surroundings,
        now: Option<Timestamp>,
    ) -> Option<PreviousScreen> {
        if let Some(session) = &self.session {
            return session.preface.previous_screen.clone();
        }
        let app_id = surroundings.app_id.as_deref()?;
        let now = now?;
        if !self.shares_with_all_apps(app_id) {
            return None;
        }
        self.app_screens
            .used
            .iter()
            .filter(|app| app.app_id != app_id)
            .find_map(|app| self.shown_screen(app, now))
    }

    /// Returns the lines of the kept read of `app` that a prompt at `now` can show, when it has any.
    fn shown_screen(&self, app: &UsedApp, now: Timestamp) -> Option<PreviousScreen> {
        let screen = app.screen.as_ref().filter(|screen| {
            is_recent(screen.read_at, now)
                && self.gives_previous_screen(&app.app_id, screen.domain.as_deref())
        })?;
        let lines = lines_near_field(&screen.text, screen.scope);
        (!lines.trim().is_empty()).then(|| PreviousScreen {
            app_name: app.app_name.clone(),
            lines,
        })
    }

    /// Whether the app of `desktop` gets the screens of other apps.
    pub(crate) fn uses_previous_screens(&self, desktop: &dyn Desktop) -> bool {
        desktop
            .surroundings()
            .app_id
            .is_some_and(|app_id| self.shares_with_all_apps(&app_id))
    }

    /// Whether the screen text of the app with `app_id` on the website of `domain` can go into a
    /// session of another app: the screen text of the previous app is on there, the app shares its
    /// earlier writing with all apps, and suggestions are not off on the website.
    fn gives_previous_screen(&self, app_id: &str, domain: Option<&str>) -> bool {
        self.screen_text.allows_previous_app(app_id)
            && self.shares_with_all_apps(app_id)
            && self.suggestion_places.allows(None, domain)
    }

    /// Whether the app with `app_id` gives its earlier writing to all apps and gets theirs. An app
    /// that keeps no earlier writing, or that uses only its own, gets no screen of another app.
    fn shares_with_all_apps(&self, app_id: &str) -> bool {
        self.personalization.scope_of(app_id) == HistoryScope::AllApps
    }
}

/// Returns the lines of `text` in `scope` nearest to its field or its caret that fit in
/// [`PREVIOUS_SCREEN_TOKENS`], in reading order. The lines of the field stay, because the prompt
/// of the other app does not show that field.
fn lines_near_field(text: &ScreenText, scope: LineScope) -> String {
    let nearby = screen::nearby_lines(
        text,
        FieldContent::Hidden { typed: "" },
        PREVIOUS_SCREEN_TOKENS,
        scope,
    );
    nearby
        .above
        .into_iter()
        .chain(nearby.below)
        .collect::<Vec<_>>()
        .join("\n")
}
