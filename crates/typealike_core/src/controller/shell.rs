//! The seam to the platform: what the controller reads from it and asks it to do.

use std::time::Duration;

use super::{Delivery, Ghost, GhostView};
use crate::app::{BadgeView, TrayView};
use crate::desktop::{
    AfterCaret, AppWindow, Desktop, Permission, ScreenPixels, ScreenReadId, ScreenRect, ScreenSource,
    ScreenText,
};
use crate::engine::{HidingRule, InputLineOutcome, NoGhostReason};
use crate::key::Key;
use crate::log_facts::LogFact;
use crate::settings::ClipboardAccess;
use crate::settings_window::view::SettingsView;
use crate::setup::SetupView;

/// A timer that the shell runs for the controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Timer {
    /// Waits until the host app moved its caret, so that the ghost text and the badge show at it.
    CaretSettle,
    /// Waits for [`INPUT_SETTLE_DELAY`](crate::app::INPUT_SETTLE_DELAY) without keys and clicks,
    /// and then for [`BROWSING_SETTLE_DELAY`](crate::app::BROWSING_SETTLE_DELAY) before the read of
    /// the screen of a user who clicks around.
    InputSettle,
    /// Ends the hold of a quick Tab after the last part of a suggestion that showed. After it, a
    /// Tab reaches the app again while no ghost text shows.
    TabHold,
    /// Waits for the idle timeout of the Energy saving pane without keys and clicks.
    Idle,
    /// Waits for the delay of a game or an app in full screen before the suggestion model unloads
    /// ([`UnloadWait`](crate::app::UnloadWait)).
    StopUnload,
    /// Ends the pause of the suggestions in the field after Escape rejected the suggestion that
    /// showed.
    FieldPause,
    /// Waits until a scroll stopped, so that a chat or an email app reads the screen that the
    /// scroll showed.
    ScrollSettle,
    /// Waits until the next check for a new version of TypeAlike.
    UpdateCheck,
    /// Runs out after the key that the controller handles now reaches the app, so that the
    /// controller draws the ghost text again after the key, and not while the shell waits for the
    /// decision about the key.
    AfterKey,
    /// Ends the read of the screen and the look at the cursor that got no answer in time after the
    /// start of the newest read.
    ScreenReadDeadline,
}

/// The event that ended a suggestion, for the reason [`NoGhostReason::SuggestionEnded`] and for the
/// facts of the suggestion log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionEnd {
    /// A key, such as Enter, Escape or a key that ends the session. A key that types a character
    /// has a mask in place of its character, because the key can be a part of a password.
    Key(Key),
    /// Another window or app has the focus, as the shell found at a key, at the settle of the
    /// input, or at a move of the focus.
    FocusChange,
    /// A click, a change of the space, or another event that moved the caret somewhere unknown
    /// ([`Controller::on_context_lost`](super::Controller::on_context_lost)).
    ContextLost,
    /// A timer that ran out, such as the idle timeout.
    Timer(Timer),
    /// An event of the completion of the suggestion itself, which asked again or took its text
    /// back.
    Completion,
    /// The answer of a read of the screen, which changed the prompt.
    ScreenText,
}

impl SuggestionEnd {
    /// The event of `delivery`, when it can end a suggestion.
    pub(super) fn of_delivery(delivery: &Delivery) -> Option<Self> {
        match delivery {
            Delivery::Suggestion(_) => Some(Self::Completion),
            Delivery::Screen(_) | Delivery::CursorLook { .. } => Some(Self::ScreenText),
            Delivery::Hub(_)
            | Delivery::Dictionary(_)
            | Delivery::SuggestionModel(_)
            | Delivery::Recommendation(_)
            | Delivery::OcrWarmUpEnded
            | Delivery::Release(_)
            | Delivery::ReleaseDownload(_)
            | Delivery::History(_)
            | Delivery::GuessTurn => None,
        }
    }
}

/// Whether another window or app has the focus since the shell looked last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusChange {
    /// The same window or app has the focus.
    Unchanged,
    /// Another window or app has the focus.
    Changed,
}

/// Whether a ghost text showed when a key came, before the controller handled the key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GhostAtKey {
    /// A ghost text showed.
    Shown,
    /// No ghost text showed.
    Hidden,
}

impl GhostAtKey {
    /// Whether the ghost text of `shell` shows now.
    pub(super) fn of(shell: &dyn Shell) -> Self {
        if shell.is_ghost_shown() {
            Self::Shown
        } else {
            Self::Hidden
        }
    }
}

/// One look of the platform at the caret of the focused field.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CaretRead {
    /// The caret, or `None` when the platform finds no caret.
    pub caret: Option<ScreenRect>,
    /// The frame of the focused field, or `None` when the platform cannot read it. When the
    /// platform can tell, the frame leaves out the part of the field that its window does not show.
    pub field: Option<ScreenRect>,
    /// What the platform sees after the caret at this look.
    pub after: AfterCaret,
    /// The pixels of the screen after the caret, in the area of
    /// [`ScreenPixels::area_after_caret`], in a field where `after` cannot tell what follows the
    /// caret. `None` in other fields, or when the platform cannot capture them.
    pub pixels: Option<ScreenPixels>,
}

/// How a shell looks at the caret before the controller shows something at the caret. With each
/// look, the controller keeps the ghost text off a caret that did not move after a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaretLook {
    /// The shell starts the read of the caret now and gives the read later to
    /// [`Controller::on_caret_read`](super::Controller::on_caret_read). The controller then shows
    /// the ghost text and the badge.
    Later,
    /// The shell read the caret at once. The controller shows the ghost text and the badge now.
    Now(CaretRead),
}

/// How a shell reads the window of an app that does not have the focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppWindowRead {
    /// The shell starts the read now and gives the answer later to
    /// [`Controller::on_delivery`](super::Controller::on_delivery) as a
    /// [`Delivery::Screen`](super::Delivery::Screen).
    Later,
    /// The shell answered at once: the text of the window, or `None` when the shell cannot read
    /// it.
    Now(Option<ScreenText>),
}

/// The platform as the controller drives it: the desktop that it reads, and what it shows and
/// does.
pub trait Shell: Desktop {
    /// Looks at the focused window again, and tells whether another window or app has the focus
    /// since the last look.
    fn refresh_focus(&mut self) -> FocusChange;

    /// Starts a look at the caret before the controller shows the ghost text and the badge, and
    /// tells how the shell looks.
    fn read_caret(&mut self) -> CaretLook;

    /// Returns the width of `ghost` after the caret, as the shell draws it right after the caret
    /// of the read that it gave last to the controller, in the units of [`ScreenRect`]. A line
    /// that the ghost text wraps onto has the width of its text as a [`Ghost::Text`]. Returns 0
    /// when the shell cannot measure it, so that the ghost text stays whole.
    fn ghost_width(&self, ghost: &Ghost) -> i32;

    /// Returns the side of the square badge at `caret`, in the units of [`ScreenRect`], for a
    /// shell that shows the badge in the frame that the controller gives
    /// ([`BadgeView::frame`]). The controller then puts the badge at the end of the line of the
    /// caret, and the ghost text ends before it. `None` for a shell that puts the badge at the
    /// caret by itself.
    fn badge_side(&self, _caret: ScreenRect) -> Option<i32> {
        None
    }

    /// Shows the `ghost` text at its placement at the caret of the focused field, with its wrapped
    /// lines below the line of the caret, and the `badge` in its frame, or at the caret when it
    /// has no frame. The caret is the caret of the read that the shell gave last to the
    /// controller. Hides the ghost text for no `ghost` and the badge for no `badge`. When the caret
    /// is not known, it can show the badge at the start of the focused field and the mirror of
    /// `ghost` next to the field, else it hides them.
    fn render_at_caret(&mut self, ghost: Option<&GhostView>, badge: Option<BadgeView>);

    /// Shows `ghost`, a view after the caret, in place of the ghost text that shows, at the caret
    /// where that ghost text shows. The [`taken_part`](GhostView::taken_part) of `ghost` is clear,
    /// so that the rest of the ghost text stays where it showed. The badge stays as it is.
    fn redraw_ghost(&mut self, ghost: &GhostView);

    /// Hides the ghost text at once.
    fn hide_ghost(&mut self);

    /// Notes the `rule` that hid the suggestion of the newest completion, so that a missing ghost
    /// text has a known cause. The default does nothing, for a shell without a suggestion log.
    fn record_hidden_suggestion(&mut self, _rule: HidingRule) {}

    /// Notes the `reason` why the answer of a completion with text shows no ghost text, when no
    /// rule hid its suggestion, so that a missing ghost text has a known cause. With
    /// [`NoGhostReason::SuggestionEnded`], `ended_by` is the event that ended the suggestion, when
    /// the controller knows it. The default does nothing, for a shell without a suggestion log.
    fn record_no_ghost(&mut self, _reason: NoGhostReason, _ended_by: Option<SuggestionEnd>) {}

    /// Notes what the newest read of the screen gave the session from the input line of a field that
    /// shows its text only on the screen, so that a prompt without the text before the cursor has a
    /// known cause. The default does nothing, for a shell without a suggestion log.
    fn record_input_line(&mut self, _outcome: InputLineOutcome) {}

    /// Notes a Tab that went to the app, with the `ghost` text that showed when the Tab came, so
    /// that a Tab that took no suggestion has a known state. The default does nothing, for a shell
    /// without a suggestion log.
    fn record_passed_tab(&mut self, _ghost: GhostAtKey) {}

    /// Notes that Tab types `text` in place of the `deleted` characters before the caret. `text` is
    /// as a record of the suggestion log holds it ([`LoggedText`](crate::LoggedText)). The default
    /// does nothing, for a shell without a suggestion log.
    fn record_tab(&mut self, _deleted: usize, _text: &str) {}

    /// Notes a `fact` that only the suggestion log needs. `event` is what the controller handled
    /// when the fact came, or `None` for another event, such as a change of a setting. The
    /// controller collects the facts only with [`Startup::suggestion_log`](super::Startup). The
    /// default does nothing, for a shell without a suggestion log.
    fn record_fact(&mut self, _fact: &LogFact, _event: Option<SuggestionEnd>) {}

    /// Notes that a read of the screen from `source` got no answer in time, so that the controller
    /// ended it. The default does nothing, for a shell without a log.
    fn record_unanswered_screen_read(&mut self, _source: ScreenSource) {}

    /// Hides the badge at once.
    fn hide_badge(&mut self);

    /// Deletes the `deleted` characters before the caret of the focused app and types `text`
    /// there, after the event that the controller handles now.
    fn replace_before_caret(&mut self, deleted: usize, text: String);

    /// Starts `timer`, or starts it again when it runs. After `delay`, the shell gives the timer
    /// one time to [`Controller::on_timer`](super::Controller::on_timer).
    fn start_timer(&mut self, timer: Timer, delay: Duration);

    /// Stops `timer` when it runs.
    fn stop_timer(&mut self, timer: Timer);

    /// Shows `view` in the tray icon and its menu.
    fn render_tray(&mut self, view: &TrayView);

    /// Shows `view` in the settings window, when the window exists.
    fn render_settings(&mut self, view: &SettingsView);

    /// Shows the settings window with `view` and brings it to the front. Makes the window the
    /// first time. With a `page`, the window selects the page of that index in `view`, else it
    /// keeps the page that it shows.
    fn show_settings(&mut self, view: &SettingsView, page: Option<usize>);

    /// Shows the setup window with `view` and brings it to the front. Makes the window when it is
    /// closed. When the user closes the window, the shell tells
    /// [`Controller::on_setup_closed`](super::Controller::on_setup_closed).
    fn show_setup(&mut self, view: &SetupView);

    /// Shows `view` in the setup window, when the window exists.
    fn render_setup(&mut self, view: &SetupView);

    /// Closes the setup window, when it exists, without a call to
    /// [`Controller::on_setup_closed`](super::Controller::on_setup_closed).
    fn close_setup(&mut self);

    /// Keeps the text that the user copies while `access` allows it, and forgets it when not.
    fn use_clipboard_access(&mut self, access: ClipboardAccess);

    /// Reads the text near the focused field on the screen, off the thread of the keys, without
    /// password fields. Gives the answer with the id `read` to
    /// [`Controller::on_delivery`](super::Controller::on_delivery) as a
    /// [`Delivery::Screen`](super::Delivery::Screen).
    fn read_screen(&mut self, read: ScreenReadId, source: ScreenSource);

    /// Reads the text of `window`, the front window of an app that does not have the focus, off
    /// the thread of the keys, without password fields, and tells how it reads. The answer has the
    /// id `read`, and the field of its text is the field that had the focus in that window.
    fn read_app_window(&mut self, read: ScreenReadId, window: &AppWindow) -> AppWindowRead;

    /// Loads the model of the OCR before its first read, and gives the end of the warm-up, also a
    /// failed one, to [`Controller::on_delivery`](super::Controller::on_delivery) as
    /// [`Delivery::OcrWarmUpEnded`](super::Delivery::OcrWarmUpEnded). The controller calls it at
    /// the first answer after which an OCR is due, on a platform with
    /// [`OcrStart::AfterWarmUp`](crate::desktop::OcrStart::AfterWarmUp). A later call does
    /// nothing. The default does nothing, for an OCR that reads at once.
    fn warm_up_ocr(&mut self) {}

    /// Frees the memory of the OCR. The controller calls it when a stop unloads the suggestion
    /// model, also when the OCR is not in memory. The next read that needs the OCR loads it again.
    /// The default does nothing, for an OCR that keeps no model in memory.
    fn unload_ocr(&mut self) {}

    /// Reads the tree of the focused window, so that an app that builds the text of its fields only
    /// for an assistive app that reads the tree, as Word on macOS does, builds it. The controller
    /// calls it when the input settles in a field without text. The default does nothing, for an OS
    /// whose apps give their text without it.
    fn wake_field_text(&mut self) {}

    /// Asks the user for `permission`: shows the prompt of the system, or the place in the system
    /// settings where the user gives it. When the OS keeps an old grant that it refuses, the shell
    /// removes that grant first, so that the user can give the permission again.
    fn ask_for_permission(&mut self, permission: Permission);

    /// Opens `url`, an HTTPS address, in the web browser of the user.
    fn open_web_page(&mut self, url: &str);

    /// Ends TypeAlike after the event that the controller handles now.
    fn quit(&mut self);
}
