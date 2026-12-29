//! The AppKit run loop, and the one place macOS callbacks reach TypeAlike's state.

mod target;

use std::cell::{OnceCell, RefCell};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSMenu, NSWorkspace};
use objc2_core_foundation::CGRect;
use objc2_core_graphics::{CGEvent, CGEventType, CGKeyCode};
use objc2_foundation::{NSPoint, NSString, NSTimeInterval, NSTimer, NSURL};
use typealike_core::app::{BadgeMenu, BadgeView, TrayView};
use typealike_core::controller::{
    AppWindowRead, BackendChoice, CaretLook, CaretRead, Controller, Delivery, DeliverySink, FocusChange,
    Ghost, GhostPlacement, GhostView, Services, Shell, Startup, Timer,
};
use typealike_core::desktop::{
    AppWindow, CopiedText, Desktop, EnergySaver, Field, OcrAvailability, OcrStart, Permission,
    PermissionState, ScreenReadId, ScreenSource, Surroundings, Timestamp,
};
use typealike_core::diagnostics::Operation;
use typealike_core::inference::Backend;
use typealike_core::key::{BadgeClickFilter, Disposition, Key, ReleaseFilter};
use typealike_core::settings::{ClipboardAccess, Settings};
use typealike_core::settings_window::languages::LanguageChoice;
use typealike_core::settings_window::view::{SettingsInput, SettingsView};
use typealike_core::setup::SetupView;
use typealike_core::setup::TrayPlace;

use crate::RunError;
use crate::accessibility;
use crate::badge::Badge;
use crate::badge_menu;
use crate::clipboard::ClipboardWatch;
use crate::energy_saver::{self, EnergySaverObserver};
use crate::event_tap::EventTap;
use crate::focus::{self, FocusTracker, TextStyle};
use crate::full_screen;
use crate::game;
use crate::geometry::{Caret, frame_of, screen_rect, whole_points_up};
use crate::injection::{self, Replacement};
use crate::keyboard_layout::DeadKeyState;
use crate::keys;
use crate::language::ui_language;
use crate::main_menu;
use crate::menu_bar::{self, MenuBarItem};
use crate::mirror::Mirror;
use crate::ocr;
use crate::operation_clock::OperationClock;
use crate::overlay::{self, Overlay};
use crate::permissions;
use crate::runtime::target::{RuntimeTarget, observe_workspace};
use crate::screen_text::ScreenTextReader;
use crate::settings::{ActionTarget, SettingsWindow, SetupActions, SetupWindow};

const NEXT_RUN_LOOP_PASS: NSTimeInterval = 0.0;
const ACCESSIBILITY_CHECK_INTERVAL: NSTimeInterval = 1.0;

thread_local! {
    static RUNTIME: RefCell<Option<Runtime>> = const { RefCell::new(None) };
}

/// Shows the menu bar extra and offers suggestions from the runner of `services` until the user
/// quits. TypeAlike starts with the saved `settings`.
pub(crate) fn run(settings: Settings, services: Services) -> Result<(), RunError> {
    let main_thread = MainThreadMarker::new().ok_or(RunError::NotMainThread)?;
    let application = NSApplication::sharedApplication(main_thread);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let tap = EventTap::install(on_tap_event);
    let target = RuntimeTarget::new(main_thread);
    let deliver: DeliverySink = Arc::new(deliver_on_main_thread);
    #[cfg(feature = "suggestion-log")]
    let (operations, clock) = crate::operation_clock::OperationTotals::start();
    #[cfg(not(feature = "suggestion-log"))]
    let clock = OperationClock::default();
    #[cfg(feature = "suggestion-log")]
    let services = crate::operation_clock::timed_services(services, &clock);
    let energy_saver_observer = EnergySaverObserver::start(on_energy_saver_change);
    let startup = Startup {
        backend_choice: BackendChoice::Platform(Backend::Metal),
        language_choice: LanguageChoice::Os,
        energy_saver: energy_saver::read(),
        game: game::read(),
        full_screen: full_screen::read(main_thread),
        ui_language: ui_language(),
        tray: TrayPlace::MenuBar,
        suggestion_log: typealike_core::SuggestionLog::of_run(),
    };
    tracing::info!(energy_saver = ?startup.energy_saver, "read Low Power Mode");
    tracing::info!(game = ?startup.game, full_screen = ?startup.full_screen, "read the app in front at the start");
    let controller = Controller::new(settings, services, startup, &deliver);
    let menu_bar = MenuBarItem::add(
        &controller.tray_view(),
        Retained::into_super(target.clone()),
        sel!(pickMenuItem:),
        main_thread,
    );
    observe_workspace(&target);
    main_menu::install(main_thread);
    RUNTIME.set(Some(Runtime {
        controller,
        shell: AppKitShell {
            focus: FocusTracker::new(),
            screen_text: ScreenTextReader::new(Arc::clone(&deliver), clock.clone()),
            clipboard: ClipboardWatch::start(),
            menu_bar,
            overlay: Overlay::new(main_thread),
            mirror: Mirror::new(main_thread),
            badge: Badge::new(main_thread),
            caret: None,
            caret_text_style: OnceCell::new(),
            field_read: OnceCell::new(),
            field_class: OnceCell::new(),
            field_frame: None,
            target,
            caret_timer: None,
            settle_timer: None,
            tab_hold_timer: None,
            idle_timer: None,
            stop_unload_timer: None,
            field_pause_timer: None,
            scroll_timer: None,
            update_check_timer: None,
            after_key_timer: None,
            screen_read_timer: None,
            pending_injections: VecDeque::new(),
            settings: None,
            setup: None,
            clock,
            #[cfg(feature = "suggestion-log")]
            records: crate::suggestion_log::ShellRecords::default(),
        },
        tap,
        dead_key: DeadKeyState::default(),
        release_filter: ReleaseFilter::default(),
        badge_click: BadgeClickFilter::default(),
        badge_menu: None,
        #[cfg(feature = "suggestion-log")]
        resources: crate::resource_usage::ResourceLog::start(),
        #[cfg(feature = "suggestion-log")]
        operations,
    }));
    #[cfg(feature = "suggestion-log")]
    schedule_usage_records();
    with_runtime(Runtime::read_game);
    with_runtime(Runtime::read_full_screen);
    with_runtime(|runtime| runtime.shell.schedule(NEXT_RUN_LOOP_PASS, sel!(finishLaunch:)));
    tracing::info!("running in the menu bar");
    application.run();
    drop(energy_saver_observer);
    RUNTIME.take();
    Ok(())
}

/// Gives the new state of Low Power Mode to the runtime, on the main thread.
fn on_energy_saver_change(energy_saver: EnergySaver) {
    with_runtime(|runtime| runtime.on_energy_saver(energy_saver));
}

/// Gives `delivery` to the runtime on the main thread, from any thread.
fn deliver_on_main_thread(delivery: Delivery) {
    let sent = Instant::now();
    #[cfg(feature = "suggestion-log")]
    let span = tracing::Span::current();
    DispatchQueue::main().exec_async(move || {
        if let Delivery::Screen(read) = &delivery {
            tracing::debug!(read = ?read.id, trip = ?sent.elapsed(), "screen read reached the main thread");
        }
        with_runtime(|runtime| {
            #[cfg(feature = "suggestion-log")]
            let is_model_load = typealike_core::diagnostics::is_model_load(&delivery);
            #[cfg(feature = "suggestion-log")]
            runtime.shell.records.note_delivery(&delivery, span);
            runtime.on_delivery(delivery);
            #[cfg(feature = "suggestion-log")]
            if is_model_load {
                runtime.write_resource_usage();
            }
        });
    });
}

/// Writes a `resource usage` record now, and then the `resource usage` and the `operation times`
/// records once each [`RECORD_INTERVAL`], while the suggestion log is on.
///
/// [`RECORD_INTERVAL`]: crate::resource_usage::RECORD_INTERVAL
#[cfg(feature = "suggestion-log")]
fn schedule_usage_records() {
    if !typealike_core::SuggestionLog::of_run().is_on() {
        return;
    }
    with_runtime(Runtime::write_resource_usage);
    let write = block2::RcBlock::new(|_timer: std::ptr::NonNull<NSTimer>| {
        with_runtime(Runtime::write_usage_records);
    });
    // SAFETY: the block holds nothing, and the timer runs it on the run loop of the main thread.
    unsafe {
        NSTimer::scheduledTimerWithTimeInterval_repeats_block(
            crate::resource_usage::RECORD_INTERVAL.as_secs_f64(),
            true,
            &write,
        );
    }
}

/// Runs `action`, the handling of one event, on the runtime. The event reads the focused field
/// again, because the user can type or move the focus between events.
fn with_runtime<Output>(action: impl FnOnce(&mut Runtime) -> Output) -> Option<Output> {
    RUNTIME.with(|cell| {
        cell.try_borrow_mut().ok()?.as_mut().map(|runtime| {
            runtime.shell.forget_field_reads();
            action(runtime)
        })
    })
}

struct Runtime {
    controller: Controller,
    shell: AppKitShell,
    /// The event tap, which macOS refuses until the user gives the Accessibility permission.
    tap: Option<EventTap>,
    /// The dead key that waits for the next key press of the user.
    dead_key: DeadKeyState,
    release_filter: ReleaseFilter<CGKeyCode>,
    badge_click: BadgeClickFilter,
    /// The badge menu that shows now, whose entries a pick names by their index.
    badge_menu: Option<BadgeMenu>,
    #[cfg(feature = "suggestion-log")]
    resources: crate::resource_usage::ResourceLog,
    /// The sums of the times of the operations, while the suggestion log is on.
    #[cfg(feature = "suggestion-log")]
    operations: Option<crate::operation_clock::OperationTotals>,
}

impl Runtime {
    fn on_event(&mut self, kind: CGEventType, event: &CGEvent) -> Disposition {
        if injection::is_injected(event) {
            return Disposition::Pass;
        }
        if kind == CGEventType::ScrollWheel {
            self.controller.on_scroll(&mut self.shell);
            return Disposition::Pass;
        }
        self.shell.clipboard.on_input();
        self.controller.on_input(&mut self.shell);
        match kind {
            CGEventType::KeyDown => self.on_key_down(event),
            CGEventType::KeyUp => {
                keys::key_code(event).map_or(Disposition::Pass, |key| self.release_filter.on_release(key))
            }
            CGEventType::LeftMouseDown if self.shell.badge.contains(CGEvent::location(Some(event))) => {
                let disposition = self.badge_click.on_badge_press();
                self.shell.schedule(NEXT_RUN_LOOP_PASS, sel!(showBadgeMenu:));
                disposition
            }
            CGEventType::LeftMouseUp => self.badge_click.on_release(),
            CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => {
                self.dead_key = DeadKeyState::default();
                self.controller.on_context_lost(&mut self.shell);
                Disposition::Pass
            }
            _ => Disposition::Pass,
        }
    }

    fn on_key_down(&mut self, event: &CGEvent) -> Disposition {
        #[cfg(feature = "suggestion-log")]
        self.shell.records.note_key_down();
        let code = keys::key_code(event);
        let chord = keys::chord_from_flags(CGEvent::flags(Some(event)));
        let key = code.map(|code| {
            let typed = keys::typed(event, code, &mut self.dead_key);
            Key::from_press(keys::kind_of(code), chord, typed)
        });
        let disposition = self
            .controller
            .on_key_down(key, keys::press(event), &mut self.shell);
        if let Some(code) = code {
            self.release_filter.on_press(code, disposition);
        }
        disposition
    }

    fn on_caret_settled(&mut self) {
        self.shell.caret_timer = None;
        self.controller.on_timer(Timer::CaretSettle, &mut self.shell);
    }

    fn on_input_settled(&mut self) {
        self.shell.settle_timer = None;
        self.controller.on_timer(Timer::InputSettle, &mut self.shell);
    }

    fn on_tab_hold_ended(&mut self) {
        self.shell.tab_hold_timer = None;
        self.controller.on_timer(Timer::TabHold, &mut self.shell);
    }

    fn on_idle_timeout(&mut self) {
        self.shell.idle_timer = None;
        self.controller.on_timer(Timer::Idle, &mut self.shell);
    }

    fn on_stop_unload_delay_ended(&mut self) {
        self.shell.stop_unload_timer = None;
        self.controller.on_timer(Timer::StopUnload, &mut self.shell);
    }

    fn on_field_pause_ended(&mut self) {
        self.shell.field_pause_timer = None;
        self.controller.on_timer(Timer::FieldPause, &mut self.shell);
    }

    fn on_scroll_settled(&mut self) {
        self.shell.scroll_timer = None;
        self.controller.on_timer(Timer::ScrollSettle, &mut self.shell);
    }

    fn on_update_check_time(&mut self) {
        self.shell.update_check_timer = None;
        self.controller.on_timer(Timer::UpdateCheck, &mut self.shell);
    }

    fn on_key_finished(&mut self) {
        self.shell.after_key_timer = None;
        self.controller.on_timer(Timer::AfterKey, &mut self.shell);
    }

    fn on_screen_read_deadline(&mut self) {
        self.shell.screen_read_timer = None;
        self.controller
            .on_timer(Timer::ScreenReadDeadline, &mut self.shell);
    }

    fn on_energy_saver(&mut self, energy_saver: EnergySaver) {
        tracing::info!(?energy_saver, "Low Power Mode changed");
        self.controller.on_energy_saver(energy_saver, &mut self.shell);
    }

    fn on_space_change(&mut self) {
        self.read_full_screen();
        self.controller.on_context_lost(&mut self.shell);
        self.controller.on_input(&mut self.shell);
    }

    /// Reads the app in front and the permissions again. When the user removed the Accessibility
    /// permission while TypeAlike runs, it removes the event tap and waits for the permission.
    fn on_app_activation(&mut self) {
        self.read_game();
        self.read_full_screen();
        self.controller.on_input(&mut self.shell);
        if NSApplication::sharedApplication(self.shell.target.mtm()).isActive() {
            self.controller.on_permission_change(&mut self.shell);
        }
        if self.tap.is_some() && !accessibility::is_trusted() {
            tracing::warn!("accessibility access removed, so the keyboard is not watched");
            self.tap = None;
            self.wait_for_accessibility();
        }
    }

    /// Shows the setup while the user did not finish it. Then, when macOS refused the event tap,
    /// waits for the Accessibility permission. It runs in the first pass of the run loop, where
    /// AppKit can show windows.
    fn on_launch(&mut self) {
        self.controller.on_launch(&mut self.shell);
        if self.tap.is_none() {
            tracing::warn!("no accessibility access, so the keyboard is not watched yet");
            self.wait_for_accessibility();
        }
    }

    /// Opens the setup, or only its permission step after the setup, and looks for the
    /// Accessibility permission until the user gives it.
    fn wait_for_accessibility(&mut self) {
        self.controller.on_missing_permission(&mut self.shell);
        self.shell
            .schedule(ACCESSIBILITY_CHECK_INTERVAL, sel!(checkAccessibility:));
    }

    /// Starts the event tap when the user gave the Accessibility permission, else looks again later.
    fn on_accessibility_check(&mut self) {
        if accessibility::is_trusted() {
            self.tap = EventTap::install(on_tap_event);
        }
        if self.tap.is_none() {
            self.shell
                .schedule(ACCESSIBILITY_CHECK_INTERVAL, sel!(checkAccessibility:));
            return;
        }
        tracing::info!("accessibility access given, watching the keyboard");
        self.controller.on_permission_change(&mut self.shell);
    }

    /// Gives the controller whether the app in front is a game.
    fn read_game(&mut self) {
        let game = game::read();
        tracing::debug!(?game, "read the game in front");
        self.controller.on_game(game, &mut self.shell);
    }

    /// Gives the controller whether the app in front shows in full screen. A window goes into and
    /// out of full screen in a space of its own, so each change of the space reads it again.
    fn read_full_screen(&mut self) {
        let full_screen = full_screen::read(self.shell.target.mtm());
        tracing::debug!(?full_screen, "read the full screen in front");
        self.controller.on_full_screen(full_screen, &mut self.shell);
    }

    fn on_menu_item(&mut self, tag: isize) {
        if let Some(command) = menu_bar::command_for_tag(&self.controller.tray_view().items, tag) {
            self.controller.on_tray_command(command, &mut self.shell);
        }
    }

    /// Builds the menu of the badge, and keeps its view for the pick. Returns the menu and where
    /// it starts, or `None` while no badge shows.
    fn build_badge_menu(&mut self) -> Option<(Retained<NSMenu>, NSPoint)> {
        let anchor = self.shell.badge.menu_anchor()?;
        let view = self.controller.badge_menu()?;
        let target = &self.shell.target;
        let menu = badge_menu::build(&view, target, sel!(pickBadgeMenuItem:), target.mtm());
        self.badge_menu = Some(view);
        Some((menu, anchor))
    }

    fn on_badge_menu_item(&mut self, tag: isize) {
        let command = usize::try_from(tag)
            .ok()
            .and_then(|index| self.badge_menu.as_ref()?.command(index).cloned());
        if let Some(command) = command {
            self.controller.on_badge_command(command, &mut self.shell);
        }
    }

    #[cfg(feature = "suggestion-log")]
    fn write_resource_usage(&mut self) {
        self.resources.write(self.controller.kept_items());
    }

    #[cfg(feature = "suggestion-log")]
    fn write_usage_records(&mut self) {
        self.write_resource_usage();
        if let Some(operations) = &mut self.operations {
            operations.write();
        }
    }

    fn on_delivery(&mut self, delivery: Delivery) {
        self.controller.on_delivery(delivery, &mut self.shell);
    }

    /// Handles the input that `read` reads from the settings window, if any.
    fn on_settings_control(&mut self, read: impl FnOnce(&SettingsWindow) -> Option<SettingsInput>) {
        if let Some(input) = self.shell.settings.as_ref().and_then(read) {
            self.controller.on_settings_input(&input, &mut self.shell);
        }
    }

    /// Handles the input that `read` reads from the setup window, if any.
    fn on_setup_control(&mut self, read: impl FnOnce(&SetupWindow) -> Option<SettingsInput>) {
        if let Some(input) = self.shell.setup.as_ref().and_then(read) {
            self.controller.on_settings_input(&input, &mut self.shell);
        }
    }

    /// Handles a close of the setup window by the user.
    fn on_setup_closed(&mut self) {
        if let Some(setup) = &mut self.shell.setup {
            setup.on_closed();
        }
        self.controller.on_setup_closed();
    }

    fn advance_setup_practice(&mut self) {
        if let Some(setup) = &mut self.shell.setup {
            setup.advance_practice();
        }
    }

    fn on_setup_practice_idle(&mut self) {
        if let Some(setup) = &mut self.shell.setup {
            setup.on_practice_idle();
        }
    }
}

/// What the controller reads and does through Accessibility and AppKit.
struct AppKitShell {
    focus: FocusTracker,
    screen_text: ScreenTextReader,
    clipboard: ClipboardWatch,
    menu_bar: MenuBarItem,
    overlay: Overlay,
    mirror: Mirror,
    badge: Badge,
    /// The caret at the last look, or `None` when the focused field gave no caret.
    caret: Option<Caret>,
    /// The color and the font face of the text before the caret of the last look. The shell reads
    /// them at their first use after the look, so that a look that shows no ghost text after the
    /// caret adds no Accessibility read.
    caret_text_style: OnceCell<TextStyle>,
    /// The read of the focused field in the event that runs now. Core asks for it several times in
    /// one event, and each read costs many Accessibility queries.
    field_read: OnceCell<Surroundings>,
    /// The class of the focused field in the event that runs now, for the same reason. A focused
    /// element without text adds a search of the tree below it.
    field_class: OnceCell<Field>,
    /// The frame of the focused field at the last look, when the field holds text.
    field_frame: Option<CGRect>,
    target: Retained<RuntimeTarget>,
    caret_timer: Option<Retained<NSTimer>>,
    settle_timer: Option<Retained<NSTimer>>,
    tab_hold_timer: Option<Retained<NSTimer>>,
    idle_timer: Option<Retained<NSTimer>>,
    stop_unload_timer: Option<Retained<NSTimer>>,
    field_pause_timer: Option<Retained<NSTimer>>,
    scroll_timer: Option<Retained<NSTimer>>,
    update_check_timer: Option<Retained<NSTimer>>,
    after_key_timer: Option<Retained<NSTimer>>,
    screen_read_timer: Option<Retained<NSTimer>>,
    /// The replacements that Tab accepted, oldest first. Each scheduled inject pass types one.
    pending_injections: VecDeque<Replacement>,
    settings: Option<SettingsWindow>,
    setup: Option<SetupWindow>,
    clock: OperationClock,
    #[cfg(feature = "suggestion-log")]
    records: crate::suggestion_log::ShellRecords,
}

impl AppKitShell {
    /// Drops the reads of the focused field, so that the next use reads the field again.
    fn forget_field_reads(&mut self) {
        self.field_read = OnceCell::new();
        self.field_class = OnceCell::new();
        self.focus.forget_focused_element();
    }

    fn show_at_caret(&mut self, view: &GhostView, caret: Caret) {
        if view.placement == GhostPlacement::BelowCaret {
            self.overlay.hide();
            self.mirror.show_below_caret(view, caret);
            return;
        }
        self.mirror.hide();
        let style = self.caret_text_style();
        let wrapped = view.wrapped.as_ref();
        match &view.ghost {
            Ghost::Text(text) => self.overlay.show(text, &view.taken_part, wrapped, caret, style),
            Ghost::Fix(fix) => self.overlay.show_fix(fix, wrapped, caret, style),
        }
    }

    /// The color and the font face of the text before the caret of the last look, so that the
    /// overlay measures and draws in the same font.
    fn caret_text_style(&self) -> &TextStyle {
        self.caret_text_style.get_or_init(|| self.focus.text_style())
    }

    /// Shows `view` in the mirror for the focused field, which gives no caret: at the anchor that
    /// core gives, else next to the field. Hides it when the focused control holds no text.
    fn show_mirror(&self, view: &GhostView) {
        self.overlay.hide();
        match view
            .mirror_anchor
            .map(|anchor| frame_of(anchor.frame))
            .or(self.field_frame)
        {
            Some(anchor) => self.mirror.show(view, anchor),
            None => self.mirror.hide(),
        }
    }

    /// Shows the `badge` at the caret of the last look, and the `ghost` text at that caret, else in
    /// the mirror. Hides each that is `None`.
    fn draw_at_caret(&mut self, ghost: Option<&GhostView>, badge: Option<BadgeView>) {
        let caret = self.caret;
        let badge_caret = caret.or_else(|| self.field_frame.and_then(Caret::at_start_of));
        match (badge, badge_caret) {
            (Some(badge), Some(badge_caret)) => self.badge.show(&badge, badge_caret),
            _ => self.badge.hide(),
        }
        match (ghost, caret) {
            (Some(view), Some(caret)) => self.show_at_caret(view, caret),
            (Some(view), None) => self.show_mirror(view),
            (None, _) => self.hide_ghost(),
        }
    }

    fn schedule(&self, delay: NSTimeInterval, action: Sel) -> Retained<NSTimer> {
        // SAFETY: every action passed here is a method of the target that takes the timer.
        unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                delay,
                &self.target,
                action,
                None,
                false,
            )
        }
    }

    fn timer_slot(&mut self, timer: Timer) -> &mut Option<Retained<NSTimer>> {
        match timer {
            Timer::CaretSettle => &mut self.caret_timer,
            Timer::InputSettle => &mut self.settle_timer,
            Timer::TabHold => &mut self.tab_hold_timer,
            Timer::Idle => &mut self.idle_timer,
            Timer::StopUnload => &mut self.stop_unload_timer,
            Timer::FieldPause => &mut self.field_pause_timer,
            Timer::ScrollSettle => &mut self.scroll_timer,
            Timer::UpdateCheck => &mut self.update_check_timer,
            Timer::AfterKey => &mut self.after_key_timer,
            Timer::ScreenReadDeadline => &mut self.screen_read_timer,
        }
    }
}

impl Desktop for AppKitShell {
    fn field(&self) -> Field {
        *self.field_class.get_or_init(|| self.focus.field())
    }

    fn surroundings(&self) -> Surroundings {
        self.field_read
            .get_or_init(|| {
                self.clock
                    .time(Operation::FieldRead, || self.focus.surroundings())
            })
            .clone()
    }

    fn copied_text(&self) -> Option<CopiedText> {
        self.clock
            .time(Operation::ClipboardRead, || self.clipboard.copied_text())
    }

    fn ocr_availability(&self) -> OcrAvailability {
        ocr::availability()
    }

    fn permissions(&self) -> Vec<(Permission, PermissionState)> {
        permissions::states()
    }

    /// Vision loads the model of the Accurate level at the first recognition of a process.
    fn ocr_start(&self) -> OcrStart {
        OcrStart::AfterWarmUp
    }

    fn now(&self) -> Option<Timestamp> {
        let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        Some(Timestamp(since_epoch.as_secs()))
    }

    /// The ghost text shows at the caret, else in the mirror next to a field without a caret.
    fn is_ghost_shown(&self) -> bool {
        self.overlay.is_shown() || self.mirror.is_shown()
    }
}

impl Shell for AppKitShell {
    fn refresh_focus(&mut self) -> FocusChange {
        self.forget_field_reads();
        self.focus.refresh()
    }

    fn wake_field_text(&mut self) {
        self.clock
            .time(Operation::WindowWalk, || self.focus.wake_field_text());
        self.forget_field_reads();
    }

    /// Reads the caret and the frame of the focused field through Accessibility, and keeps them
    /// for the draw. The style of the text before the caret waits for its first use.
    fn read_caret(&mut self) -> CaretLook {
        let look = self.clock.time(Operation::CaretRead, || self.focus.look());
        self.caret = look.caret;
        self.field_frame = look.field_frame;
        self.caret_text_style = OnceCell::new();
        CaretLook::Now(CaretRead {
            caret: self.caret.map(Caret::to_screen_rect),
            field: self.field_frame.map(screen_rect),
            ..CaretRead::default()
        })
    }

    /// Measures `ghost` in the font of the overlay at the caret of the last look.
    fn ghost_width(&self, ghost: &Ghost) -> i32 {
        self.caret.map_or(0, |caret| {
            let face = self.caret_text_style().face.as_ref();
            whole_points_up(overlay::inline_width(ghost, caret, face))
        })
    }

    fn render_at_caret(&mut self, ghost: Option<&GhostView>, badge: Option<BadgeView>) {
        let clock = self.clock.clone();
        clock.time(Operation::GhostDraw, || self.draw_at_caret(ghost, badge));
        #[cfg(feature = "suggestion-log")]
        {
            let drawn = crate::suggestion_log::Drawn::of(&self.overlay, &self.mirror);
            self.records.note_drawn(drawn);
            if let Some(view) = ghost {
                self.records.ghost(view, drawn);
            }
        }
    }

    /// Draws `ghost` at the caret of the last look, where the ghost text shows: the looks at the
    /// caret come at once, so that look is also the look of the shown ghost text.
    fn redraw_ghost(&mut self, ghost: &GhostView) {
        let Some(caret) = self.caret else {
            return;
        };
        let clock = self.clock.clone();
        clock.time(Operation::GhostDraw, || self.show_at_caret(ghost, caret));
        #[cfg(feature = "suggestion-log")]
        {
            let drawn = crate::suggestion_log::Drawn::of(&self.overlay, &self.mirror);
            self.records.note_drawn(drawn);
            self.records.redrawn_ghost(ghost, drawn);
        }
    }

    fn hide_ghost(&mut self) {
        self.overlay.hide();
        self.mirror.hide();
        #[cfg(feature = "suggestion-log")]
        self.records.note_drawn(crate::suggestion_log::Drawn::Nothing);
    }

    #[cfg(feature = "suggestion-log")]
    fn record_hidden_suggestion(&mut self, rule: typealike_core::engine::HidingRule) {
        self.records.hidden_suggestion(rule);
    }

    #[cfg(feature = "suggestion-log")]
    fn record_no_ghost(
        &mut self,
        reason: typealike_core::engine::NoGhostReason,
        ended_by: Option<typealike_core::controller::SuggestionEnd>,
    ) {
        self.records.no_ghost(reason, ended_by);
    }

    #[cfg(feature = "suggestion-log")]
    fn record_input_line(&mut self, outcome: typealike_core::engine::InputLineOutcome) {
        self.records.input_line(outcome);
    }

    #[cfg(feature = "suggestion-log")]
    fn record_passed_tab(&mut self, ghost: typealike_core::controller::GhostAtKey) {
        self.records.passed_tab(ghost);
    }

    #[cfg(feature = "suggestion-log")]
    fn record_tab(&mut self, deleted: usize, text: &str) {
        self.records.tab(deleted, text);
    }

    #[cfg(feature = "suggestion-log")]
    fn record_fact(
        &mut self,
        fact: &typealike_core::log_facts::LogFact,
        event: Option<typealike_core::controller::SuggestionEnd>,
    ) {
        self.records.fact(fact, event);
    }

    fn record_unanswered_screen_read(&mut self, source: ScreenSource) {
        tracing::warn!(?source, "a screen read got no answer in time");
        #[cfg(feature = "suggestion-log")]
        tracing::info!(
            target: typealike_core::SUGGESTION_LOG_TARGET,
            ?source,
            "screen read got no answer"
        );
    }

    fn hide_badge(&mut self) {
        self.badge.hide();
    }

    fn replace_before_caret(&mut self, deleted: usize, text: String) {
        self.pending_injections.push_back(Replacement { deleted, text });
        self.schedule(NEXT_RUN_LOOP_PASS, sel!(injectPendingText:));
    }

    fn start_timer(&mut self, timer: Timer, delay: Duration) {
        self.stop_timer(timer);
        let action = match timer {
            Timer::CaretSettle => sel!(caretDidSettle:),
            Timer::InputSettle => sel!(inputDidSettle:),
            Timer::TabHold => sel!(tabHoldDidEnd:),
            Timer::Idle => sel!(idleTimeoutDidEnd:),
            Timer::StopUnload => sel!(stopUnloadDelayDidEnd:),
            Timer::FieldPause => sel!(fieldPauseDidEnd:),
            Timer::ScrollSettle => sel!(scrollDidSettle:),
            Timer::UpdateCheck => sel!(updateCheckDidCome:),
            Timer::AfterKey => sel!(keyDidFinish:),
            Timer::ScreenReadDeadline => sel!(screenReadDeadlineDidCome:),
        };
        let scheduled = self.schedule(delay.as_secs_f64(), action);
        *self.timer_slot(timer) = Some(scheduled);
    }

    fn stop_timer(&mut self, timer: Timer) {
        if let Some(scheduled) = self.timer_slot(timer).take() {
            scheduled.invalidate();
        }
    }

    fn render_tray(&mut self, view: &TrayView) {
        self.menu_bar.update(view);
    }

    fn render_settings(&mut self, view: &SettingsView) {
        if let Some(settings) = &mut self.settings {
            settings.render(view);
        }
    }

    fn show_setup(&mut self, view: &SetupView) {
        let target = &self.target;
        let setup = self.setup.get_or_insert_with(|| {
            let action_target = ActionTarget {
                target: Retained::into_super(target.clone()),
                submit_action: sel!(submitSetupControl:),
                toggle_action: sel!(toggleSetupControl:),
                pick_action: sel!(pickSetupControl:),
                press_action: sel!(pressSetupControl:),
                edit_action: sel!(editSetupControl:),
            };
            let actions = SetupActions {
                close: sel!(setupWindowWillClose:),
                practice_key: sel!(pressSetupPracticeKey:),
                practice_frame: sel!(advanceSetupPractice:),
                practice_idle: sel!(setupPracticeIdle:),
            };
            SetupWindow::new(action_target, actions, target.mtm())
        });
        setup.render(view);
        setup.show();
    }

    fn render_setup(&mut self, view: &SetupView) {
        if let Some(setup) = &mut self.setup {
            setup.render(view);
        }
    }

    /// Hides the setup window, which stays for the next setup.
    fn close_setup(&mut self) {
        if let Some(setup) = &mut self.setup {
            setup.close();
        }
    }

    fn show_settings(&mut self, view: &SettingsView, page: Option<usize>) {
        let target = &self.target;
        let settings = self.settings.get_or_insert_with(|| {
            let action_target = ActionTarget {
                target: Retained::into_super(target.clone()),
                submit_action: sel!(submitSetting:),
                toggle_action: sel!(toggleSetting:),
                pick_action: sel!(pickSetting:),
                press_action: sel!(pressSetting:),
                edit_action: sel!(editSetting:),
            };
            SettingsWindow::new(action_target, view, target.mtm())
        });
        settings.render(view);
        settings.show(page);
    }

    /// macOS reads the clipboard only when core asks for its text, so it keeps no copied text.
    fn use_clipboard_access(&mut self, _access: ClipboardAccess) {}

    fn read_screen(&mut self, read: ScreenReadId, source: ScreenSource) {
        self.screen_text
            .read(read, source, self.focus.frontmost_process());
    }

    /// An app that does not run, or TypeAlike itself, gives no text at once.
    fn read_app_window(&mut self, read: ScreenReadId, window: &AppWindow) -> AppWindowRead {
        let Some(process) = focus::process_of_app(&window.app_id) else {
            return AppWindowRead::Now(None);
        };
        self.screen_text.read_app_window(read, window.clone(), process);
        AppWindowRead::Later
    }

    fn warm_up_ocr(&mut self) {
        self.screen_text.warm_up_ocr();
    }

    fn unload_ocr(&mut self) {
        self.screen_text.unload_ocr();
    }

    fn ask_for_permission(&mut self, permission: Permission) {
        permissions::ask(permission);
    }

    fn open_web_page(&mut self, url: &str) {
        let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
            tracing::warn!("refused a malformed web address");
            return;
        };
        if !NSWorkspace::sharedWorkspace().openURL(&url) {
            tracing::warn!("failed to open a web page");
        }
    }

    /// Ends the app from a timer, outside the borrow of the runtime that the end of the app drops.
    fn quit(&mut self) {
        self.schedule(NEXT_RUN_LOOP_PASS, sel!(quitApplication:));
    }
}

fn on_tap_event(kind: CGEventType, event: &CGEvent) -> Disposition {
    with_runtime(|runtime| {
        let clock = runtime.shell.clock.clone();
        clock.time(input_operation(kind), || runtime.on_event(kind, event))
    })
    .unwrap_or(Disposition::Pass)
}

/// The operation of an event of `kind` in the event tap: a key down, a scroll, or another input.
fn input_operation(kind: CGEventType) -> Operation {
    match kind {
        CGEventType::KeyDown => Operation::KeyDown,
        CGEventType::ScrollWheel => Operation::Scroll,
        _ => Operation::OtherInput,
    }
}
