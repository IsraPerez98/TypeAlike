//! Keeps the newest screen text of the apps where the user was, so that a session in another app
//! can show the screen of the app that the user used just before. When it keeps no read of that
//! app, a session can read the window of that app once.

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

/// The age after which the screen of the previous app has no relation to the text that the user
/// types.
pub(crate) const MAX_PREVIOUS_SCREEN_AGE: Duration = Duration::from_mins(10);
/// The most estimated tokens of the screen text of the previous app in a prompt.
const PREVIOUS_SCREEN_TOKENS: TokenCount = TokenCount(300);

/// The lines of the newest screen read in one app.
struct AppScreen {
    app_id: String,
    screen: PreviousScreen,
    read_at: Timestamp,
    /// Whether the app can show other lines now, because a later read of its screen waits.
    is_outdated: bool,
}

/// An app that had the focus, from the settles of the input in it.
struct FocusedApp {
    app_id: String,
    app_name: Option<String>,
    /// The first settle of the input in the app since the focus came to it.
    since: Timestamp,
    /// Whether the focused window of the app was a private window at the last settle.
    is_private_window: bool,
    /// The domain of the web page of the last settle in a web page of the app. A settle outside
    /// each web page, as in the address bar, keeps it.
    domain: Option<String>,
    /// Whether the user typed a secret in the app, as in a sign-in window.
    has_secret: bool,
    /// Whether a session in the next app asked for a read of the window of the app.
    is_read_asked: bool,
}

/// A read of the window of an app that does not have the focus, which waits for its answer.
struct AppWindowWait {
    id: ScreenReadId,
    app_id: String,
    app_name: Option<String>,
}

/// The newest screen read of the app where the user was last, and the newest one of the app before
/// it, with the app that has the focus and the app before it. A focus change in the same app, such
/// as a click, keeps them.
#[derive(Default)]
pub(super) struct AppScreens {
    newest: Option<AppScreen>,
    before: Option<AppScreen>,
    focused: Option<FocusedApp>,
    left: Option<FocusedApp>,
    window_read: Option<AppWindowWait>,
}

impl AppScreens {
    /// Notes that `app` has the focus. Another app before it becomes the app that the user left.
    fn note_focus(&mut self, app: FocusedApp) {
        if let Some(focused) = self
            .focused
            .as_mut()
            .filter(|focused| focused.app_id == app.app_id)
        {
            focused.is_private_window = app.is_private_window;
            if app.domain.is_some() {
                focused.domain = app.domain;
            }
            return;
        }
        self.left = self.focused.replace(app);
    }

    /// The id of the app that had the focus at the last settle of the input.
    pub(super) fn focused_app_id(&self) -> Option<&str> {
        self.focused.as_ref().map(|focused| focused.app_id.as_str())
    }

    /// Whether a kept read of `app` came after the focus came to it, and no later read waits.
    fn has_read_since_focus(&self, app: &FocusedApp) -> bool {
        [&self.newest, &self.before]
            .into_iter()
            .flatten()
            .any(|screen| screen.app_id == app.app_id && screen.read_at >= app.since && !screen.is_outdated)
    }

    /// Keeps `screen` as the newest read. The newest read of another app becomes the read before.
    fn keep(&mut self, screen: AppScreen) {
        if self
            .newest
            .as_ref()
            .is_some_and(|newest| newest.app_id != screen.app_id)
        {
            self.before = self.newest.take();
        }
        self.newest = Some(screen);
    }

    /// Forgets the reads of `app_id`, and keeps the reads of its window off until the focus leaves
    /// it and comes back.
    fn forget_app(&mut self, app_id: &str) {
        self.newest.take_if(|screen| screen.app_id == app_id);
        self.before.take_if(|screen| screen.app_id == app_id);
        if let Some(focused) = self.focused.as_mut().filter(|focused| focused.app_id == app_id) {
            focused.has_secret = true;
        }
    }

    pub(super) fn forget(&mut self) {
        *self = Self::default();
    }

    /// The newest read of an app other than the app with `app_id`.
    fn of_other_app(&self, app_id: &str) -> Option<&AppScreen> {
        [&self.newest, &self.before]
            .into_iter()
            .flatten()
            .find(|screen| screen.app_id != app_id)
    }
}

impl Engine {
    /// Keeps the lines of the newest screen read near the focused field of `desktop`, for a session
    /// in another app. It keeps none from an app that gives no screen to other apps
    /// ([`Engine::gives_previous_screen`]), from a field that gets no suggestions, from a private
    /// window or from a terminal that the app draws in its window. That terminal also counts while
    /// the platform does not tell that its window has no field, as when a search ran out of time.
    pub(super) fn keep_app_screen(&mut self, desktop: &dyn Desktop) {
        let (Some(text), Some(read_at)) = (self.screen_reads.text(), desktop.now()) else {
            return;
        };
        let surroundings = read_surroundings(desktop);
        let Some(app_id) = surroundings.app_id.clone() else {
            return;
        };
        let is_hidden_place = desktop.field() == Field::Excluded
            || surroundings.is_window_without_field
            || self.drawn_terminal_cursor().is_some()
            || place::is_excluded_field(&surroundings)
            || private_window::is_private_window(&surroundings);
        if is_hidden_place || !self.gives_previous_screen(&app_id) {
            return;
        }
        let lines = lines_near_field(text, LineScope::of(&surroundings));
        self.app_screens.keep(AppScreen {
            app_id,
            screen: PreviousScreen {
                app_name: surroundings.app_name,
                lines,
            },
            read_at,
            is_outdated: false,
        });
    }

    /// Notes the focused app of `desktop`, for the read of its window from the next app.
    pub(crate) fn note_focused_app(&mut self, desktop: &dyn Desktop) {
        let surroundings = desktop.surroundings();
        let (Some(app_id), Some(now)) = (surroundings.app_id.clone(), desktop.now()) else {
            return;
        };
        self.app_screens.note_focus(FocusedApp {
            app_id,
            since: now,
            is_private_window: private_window::is_private_window(&surroundings),
            app_name: surroundings.app_name,
            domain: surroundings.domain,
            has_secret: false,
            is_read_asked: false,
        });
    }

    /// Notes that a read of the focused app waits. When the user leaves the app before that read, a
    /// session in the next app reads the window of the app.
    pub(crate) fn note_waiting_read(&mut self) {
        let screens = &mut self.app_screens;
        let Some(focused) = &screens.focused else {
            return;
        };
        for screen in [&mut screens.newest, &mut screens.before].into_iter().flatten() {
            screen.is_outdated |= screen.app_id == focused.app_id;
        }
    }

    /// Forgets the screen of the focused app of `desktop`, for when the user types a secret there,
    /// as in a sign-in window. Until the focus leaves the app and comes back, a session in the
    /// next app reads no window of it.
    pub(crate) fn forget_app_screen(&mut self, desktop: &dyn Desktop) {
        self.note_focused_app(desktop);
        if let Some(app_id) = desktop.surroundings().app_id {
            self.app_screens.forget_app(&app_id);
        }
    }

    /// Starts a read of the window of the app that the user left for the focused app of `desktop`,
    /// for the session that starts there, and returns its id and its window. It starts one for
    /// each move to another app, and only when the user left that app at most
    /// [`MAX_PREVIOUS_SCREEN_AGE`] ago, both apps share their earlier writing with all apps, the
    /// screen text of the previous app is on there, its window was not private, its last web page is not on a website where suggestions are off, the user
    /// typed no secret there, and no read of it came after the focus came to it. The read can use
    /// `ocr` after the read of the tree ([`AppWindow::ocr_after`]).
    pub(crate) fn start_app_window_read(
        &mut self,
        desktop: &dyn Desktop,
        ocr: Option<OcrRead>,
    ) -> Option<(ScreenReadId, AppWindow)> {
        let now = desktop.now()?;
        let app_id = desktop.surroundings().app_id?;
        let screens = &self.app_screens;
        let focused = screens
            .focused
            .as_ref()
            .filter(|focused| focused.app_id == app_id)?;
        let age = Duration::from_secs(now.0.saturating_sub(focused.since.0));
        let left = screens.left.as_ref()?;
        let is_off_site = left
            .domain
            .as_deref()
            .is_some_and(|domain| !self.suggestion_places.allows(None, Some(domain)));
        let is_readable = !left.is_read_asked
            && !left.has_secret
            && !left.is_private_window
            && !is_off_site
            && age <= MAX_PREVIOUS_SCREEN_AGE
            && self.gives_previous_screen(&left.app_id)
            && self.shares_with_all_apps(&app_id)
            && !screens.has_read_since_focus(left);
        if !is_readable {
            return None;
        }
        let screens = &mut self.app_screens;
        let left = screens.left.as_mut()?;
        left.is_read_asked = true;
        let read = self.screen_reads.next_id();
        screens.window_read = Some(AppWindowWait {
            id: read,
            app_id: left.app_id.clone(),
            app_name: left.app_name.clone(),
        });
        Some((
            read,
            AppWindow {
                app_id: left.app_id.clone(),
                ocr,
            },
        ))
    }

    /// Whether `read` is the read of the window of another app that waits for its answer.
    pub(crate) fn is_app_window_read(&self, read: ScreenReadId) -> bool {
        self.waiting_app_window_read() == Some(read)
    }

    /// The id of the read of the window of another app that waits for its answer.
    pub(crate) fn waiting_app_window_read(&self) -> Option<ScreenReadId> {
        self.app_screens.window_read.as_ref().map(|wait| wait.id)
    }

    /// Keeps the lines of the answer `read` to the read of the window of another app, at the time
    /// of `desktop`, while the screen text of the previous app is still on there. Returns whether
    /// `read` answers that read.
    pub(crate) fn on_app_window_read(&mut self, read: ScreenRead, desktop: &dyn Desktop) -> bool {
        let Some(wait) = self.app_screens.window_read.take_if(|wait| wait.id == read.id) else {
            return false;
        };
        let (Some(text), Some(read_at)) = (read.text, desktop.now()) else {
            return true;
        };
        if self.gives_previous_screen(&wait.app_id) {
            self.app_screens.keep(AppScreen {
                app_id: wait.app_id,
                screen: PreviousScreen {
                    app_name: wait.app_name,
                    lines: lines_near_field(&text, LineScope::Window),
                },
                read_at,
                is_outdated: false,
            });
        }
        true
    }

    /// Returns the screen of the app that the user used just before the app of `surroundings`, for
    /// a session that starts at `now`: the newest read of another app, at most
    /// [`MAX_PREVIOUS_SCREEN_AGE`] old, while that app gives its screen to other apps and the app of
    /// `surroundings` shares its earlier writing with all apps. A session keeps the screen that it
    /// got at its start.
    pub(super) fn previous_screen(
        &self,
        surroundings: &Surroundings,
        now: Option<Timestamp>,
    ) -> Option<PreviousScreen> {
        if let Some(session) = &self.session {
            return session.preface.previous_screen.clone();
        }
        let app_id = surroundings.app_id.as_deref()?;
        let previous = self.app_screens.of_other_app(app_id)?;
        let age = Duration::from_secs(now?.0.saturating_sub(previous.read_at.0));
        let is_usable = age <= MAX_PREVIOUS_SCREEN_AGE
            && self.gives_previous_screen(&previous.app_id)
            && self.shares_with_all_apps(app_id)
            && !previous.screen.lines.trim().is_empty();
        is_usable.then(|| previous.screen.clone())
    }

    /// Whether the screen text of the app with `app_id` can go into a session of another app: the
    /// screen text of the previous app is on there, and the app shares its earlier writing with
    /// all apps.
    fn gives_previous_screen(&self, app_id: &str) -> bool {
        self.screen_text.allows_previous_app(app_id) && self.shares_with_all_apps(app_id)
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
