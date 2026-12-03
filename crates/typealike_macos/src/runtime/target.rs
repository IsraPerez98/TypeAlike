//! The Objective-C object that passes the events of AppKit to the runtime.
//!
//! It receives the actions of the controls, the timers and the notifications of the workspace.

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplication, NSButton, NSControl, NSMenuItem, NSPopUpButton, NSSwitch, NSWorkspace,
    NSWorkspaceActiveSpaceDidChangeNotification, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_foundation::{NSNotification, NSTimer};

use crate::injection;
use crate::runtime::{Runtime, with_runtime};
use crate::settings::SetupWindow;

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this class does not implement Drop.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "TypeAlikeRuntimeTarget"]
    pub(super) struct RuntimeTarget;

    impl RuntimeTarget {
        // SAFETY: matches the action signature, called with the picked menu item.
        #[unsafe(method(pickMenuItem:))]
        fn pick_menu_item(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            with_runtime(|runtime| runtime.on_menu_item(tag));
        }

        // SAFETY: matches the action signature, called with the picked item of the badge menu.
        #[unsafe(method(pickBadgeMenuItem:))]
        fn pick_badge_menu_item(&self, sender: &NSMenuItem) {
            let tag = sender.tag();
            with_runtime(|runtime| runtime.on_badge_menu_item(tag));
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(showBadgeMenu:))]
        fn show_badge_menu(&self, _timer: &NSTimer) {
            // The menu runs an event loop of its own, so it must run outside the borrow of the runtime.
            if let Some((menu, anchor)) = with_runtime(Runtime::build_badge_menu).flatten() {
                menu.popUpMenuPositioningItem_atLocation_inView(None, anchor, None);
            }
        }

        // SAFETY: matches the action signature, called with a switch of a settings page.
        #[unsafe(method(toggleSetting:))]
        fn toggle_setting(&self, sender: &NSSwitch) {
            with_runtime(|runtime| runtime.on_settings_control(|settings| settings.toggled(sender)));
        }

        // SAFETY: matches the action signature, called with a menu of a settings page.
        #[unsafe(method(pickSetting:))]
        fn pick_setting(&self, sender: &NSPopUpButton) {
            with_runtime(|runtime| runtime.on_settings_control(|settings| settings.picked(sender)));
        }

        // SAFETY: matches the action signature, called with a button of a settings page.
        #[unsafe(method(pressSetting:))]
        fn press_setting(&self, sender: &NSButton) {
            with_runtime(|runtime| runtime.on_settings_control(|settings| settings.pressed(sender)));
        }

        // SAFETY: matches the notification observer signature, called for each change of the text
        // of a text view.
        #[unsafe(method(editSetting:))]
        fn edit_setting(&self, notification: &NSNotification) {
            with_runtime(|runtime| runtime.on_settings_control(|settings| settings.edited(notification)));
        }

        // SAFETY: matches the action signature, called with a text field of a settings page or its
        // button.
        #[unsafe(method(submitSetting:))]
        fn submit_setting(&self, sender: &NSControl) {
            with_runtime(|runtime| runtime.on_settings_control(|settings| settings.submitted(sender)));
        }

        // SAFETY: matches the action signature, called with a switch of the setup window.
        #[unsafe(method(toggleSetupControl:))]
        fn toggle_setup_control(&self, sender: &NSSwitch) {
            with_runtime(|runtime| runtime.on_setup_control(|setup| setup.toggled(sender)));
        }

        // SAFETY: matches the action signature, called with a menu of the setup window.
        #[unsafe(method(pickSetupControl:))]
        fn pick_setup_control(&self, sender: &NSPopUpButton) {
            with_runtime(|runtime| runtime.on_setup_control(|setup| setup.picked(sender)));
        }

        // SAFETY: matches the action signature, called with a button of the setup window.
        #[unsafe(method(pressSetupControl:))]
        fn press_setup_control(&self, sender: &NSButton) {
            with_runtime(|runtime| runtime.on_setup_control(|setup| setup.pressed(sender)));
        }

        // SAFETY: matches the notification observer signature, called for each change of the text
        // of a text view.
        #[unsafe(method(editSetupControl:))]
        fn edit_setup_control(&self, notification: &NSNotification) {
            with_runtime(|runtime| runtime.on_setup_control(|setup| setup.edited(notification)));
        }

        // SAFETY: matches the action signature, called with a text field of the setup window or
        // its button.
        #[unsafe(method(submitSetupControl:))]
        fn submit_setup_control(&self, sender: &NSControl) {
            with_runtime(|runtime| runtime.on_setup_control(|setup| setup.submitted(sender)));
        }

        // SAFETY: matches the notification observer signature, called when the user closes the
        // setup window.
        #[unsafe(method(setupWindowWillClose:))]
        fn setup_window_will_close(&self, _notification: &NSNotification) {
            with_runtime(Runtime::on_setup_closed);
        }

        // SAFETY: matches the action signature, called with the practice field of the setup
        // window.
        #[unsafe(method(pressSetupPracticeKey:))]
        fn press_setup_practice_key(&self, _sender: &NSObject) {
            with_runtime(|runtime| runtime.on_setup_control(SetupWindow::key_pressed));
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(advanceSetupPractice:))]
        fn advance_setup_practice(&self, _timer: &NSTimer) {
            with_runtime(Runtime::advance_setup_practice);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(setupPracticeIdle:))]
        fn setup_practice_idle(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_setup_practice_idle);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(finishLaunch:))]
        fn finish_launch(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_launch);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(caretDidSettle:))]
        fn caret_did_settle(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_caret_settled);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(inputDidSettle:))]
        fn input_did_settle(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_input_settled);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(tabHoldDidEnd:))]
        fn tab_hold_did_end(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_tab_hold_ended);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(idleTimeoutDidEnd:))]
        fn idle_timeout_did_end(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_idle_timeout);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(stopUnloadDelayDidEnd:))]
        fn stop_unload_delay_did_end(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_stop_unload_delay_ended);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(fieldPauseDidEnd:))]
        fn field_pause_did_end(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_field_pause_ended);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(scrollDidSettle:))]
        fn scroll_did_settle(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_scroll_settled);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(updateCheckDidCome:))]
        fn update_check_did_come(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_update_check_time);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(keyDidFinish:))]
        fn key_did_finish(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_key_finished);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(screenReadDeadlineDidCome:))]
        fn screen_read_deadline_did_come(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_screen_read_deadline);
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(injectPendingText:))]
        fn inject_pending_text(&self, _timer: &NSTimer) {
            let replacement = with_runtime(|runtime| runtime.shell.pending_injections.pop_front()).flatten();
            if let Some(replacement) = replacement
                && let Err(error) = injection::replace_text(&replacement)
            {
                tracing::warn!(%error, "failed to type accepted text");
            }
        }

        // SAFETY: matches the timer action signature.
        #[unsafe(method(checkAccessibility:))]
        fn check_accessibility(&self, _timer: &NSTimer) {
            with_runtime(Runtime::on_accessibility_check);
        }
        // SAFETY: matches the timer action signature.
        #[unsafe(method(quitApplication:))]
        fn quit_application(&self, _timer: &NSTimer) {
            // `terminate` ends the process, so the event loop does not return to `main`.
            tracing::info!(
                process = std::process::id(),
                reason = "the event loop ends",
                "TypeAlike quits"
            );
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }

        // SAFETY: matches the notification observer signature.
        #[unsafe(method(activeSpaceDidChange:))]
        fn active_space_did_change(&self, _notification: &NSNotification) {
            with_runtime(Runtime::on_space_change);
        }

        // SAFETY: matches the notification observer signature.
        #[unsafe(method(applicationDidActivate:))]
        fn application_did_activate(&self, _notification: &NSNotification) {
            with_runtime(Runtime::on_app_activation);
        }
    }
);

impl RuntimeTarget {
    pub(super) fn new(main_thread: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(());
        // SAFETY: NSObject's init takes no arguments and returns an initialized object.
        unsafe { msg_send![super(this), init] }
    }
}

pub(super) fn observe_workspace(target: &RuntimeTarget) {
    let center = NSWorkspace::sharedWorkspace().notificationCenter();
    // SAFETY: the target implements each selector, and the center drops deallocated observers itself.
    unsafe {
        center.addObserver_selector_name_object(
            target,
            sel!(activeSpaceDidChange:),
            Some(NSWorkspaceActiveSpaceDidChangeNotification),
            None,
        );
        center.addObserver_selector_name_object(
            target,
            sel!(applicationDidActivate:),
            Some(NSWorkspaceDidActivateApplicationNotification),
            None,
        );
    }
}
