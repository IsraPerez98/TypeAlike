//! Keeps the newest screen text of the apps where the user was, so that a session in another app
//! can show the screen of the app that the user used just before.

use std::time::Duration;

use crate::desktop::{Desktop, Field, Surroundings, Timestamp};
use crate::inference::TokenCount;
use crate::place;
use crate::private_window;
use crate::prompt::PreviousScreen;
use crate::screen::{self, FieldContent, LineScope};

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
}

/// The newest screen read of the app where the user was last, and the newest one of the app before
/// it. A focus change in the same app, such as a click, keeps them.
#[derive(Default)]
pub(super) struct AppScreens {
    newest: Option<AppScreen>,
    before: Option<AppScreen>,
}

impl AppScreens {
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

    fn forget_app(&mut self, app_id: &str) {
        self.newest.take_if(|screen| screen.app_id == app_id);
        self.before.take_if(|screen| screen.app_id == app_id);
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
    /// in another app. It keeps none from an app where the screen text of the previous app is off,
    /// from a field that gets no suggestions or from a private window.
    pub(super) fn keep_app_screen(&mut self, desktop: &dyn Desktop) {
        let (Some(text), Some(read_at)) = (self.screen_reads.text(), desktop.now()) else {
            return;
        };
        let surroundings = read_surroundings(desktop);
        let Some(app_id) = surroundings.app_id.clone() else {
            return;
        };
        let is_hidden_place = desktop.field() == Field::Excluded
            || place::is_excluded_field(&surroundings)
            || private_window::is_private_window(&surroundings);
        if is_hidden_place || !self.screen_text.allows_previous_app(&app_id) {
            return;
        }
        let nearby = screen::nearby_lines(
            text,
            FieldContent::Hidden { typed: "" },
            PREVIOUS_SCREEN_TOKENS,
            LineScope::of(&surroundings),
        );
        let lines = nearby.above.into_iter().chain(nearby.below).collect::<Vec<_>>();
        self.app_screens.keep(AppScreen {
            app_id,
            screen: PreviousScreen {
                app_name: surroundings.app_name,
                lines: lines.join("\n"),
            },
            read_at,
        });
    }

    /// Forgets the screen of the focused app of `desktop`, for when the user types a secret there,
    /// as in a sign-in window.
    pub(crate) fn forget_app_screen(&mut self, desktop: &dyn Desktop) {
        if let Some(app_id) = desktop.surroundings().app_id {
            self.app_screens.forget_app(&app_id);
        }
    }

    /// Returns the screen of the app that the user used just before the app of `surroundings`, for
    /// a session that starts at `now`: the newest read of another app, at most
    /// [`MAX_PREVIOUS_SCREEN_AGE`] old, while the screen text of the previous app is on in that app.
    /// A session keeps the screen that it got at its start.
    pub(super) fn previous_screen(
        &self,
        surroundings: &Surroundings,
        now: Option<Timestamp>,
    ) -> Option<PreviousScreen> {
        if let Some(session) = &self.session {
            return session.preface.previous_screen.clone();
        }
        let previous = self.app_screens.of_other_app(surroundings.app_id.as_deref()?)?;
        let age = Duration::from_secs(now?.0.saturating_sub(previous.read_at.0));
        let is_usable = age <= MAX_PREVIOUS_SCREEN_AGE
            && self.screen_text.allows_previous_app(&previous.app_id)
            && !previous.screen.lines.trim().is_empty();
        is_usable.then(|| previous.screen.clone())
    }
}
