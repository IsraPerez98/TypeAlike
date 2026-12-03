//! What has keyboard focus: whether TypeAlike may suggest there, the text around the caret of a
//! classic edit control, and which app and window it is in.

mod edit_control;

use typealike_core::controller::FocusChange;
use typealike_core::desktop::{Field, Surroundings};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GUITHREADINFO, GWL_EXSTYLE, GetClassNameW, GetClientRect, GetForegroundWindow,
    GetGUIThreadInfo, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SMTO_ABORTIFHUNG, SendMessageTimeoutW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, Owned, PWSTR, Result};

pub(crate) use self::edit_control::edit_field_text;
use self::edit_control::is_password_focused;
use crate::window::WindowId;
use crate::{display, struct_size};

const REPLY_TIMEOUT_MS: u32 = 50;
const MAX_WINDOW_TITLE_UNITS: usize = 256;
/// The longest window class name that Windows allows, in UTF-16 units.
const MAX_CLASS_NAME_UNITS: usize = 256;
/// The class of the top-level windows of Chromium: the windows of Chrome, Edge, Brave, Opera,
/// Vivaldi and the apps of Electron.
const CHROMIUM_WINDOW_CLASS: &str = "Chrome_WidgetWin_1";
const MAX_PATH_UNITS: usize = 1024;
/// The programs whose windows give no caret and no text through UIA, by their file name. Herdr
/// draws its whole window itself (gpui with AccessKit), and its focused element is the window
/// without children, text or caret.
const NO_CARET_PROGRAMS: [&str; 1] = ["herdr-app.exe"];
/// The program in a record of the log when TypeAlike knows no program for the window.
pub(crate) const NO_PROGRAM: &str = "<none>";

/// Follows the foreground window and classifies whether TypeAlike may observe and type into it.
#[derive(Debug)]
pub(crate) struct FocusTracker {
    foreground: HWND,
    foreground_app: AppIdentity,
    is_foreground_eligible: bool,
    is_self_elevated: bool,
}

impl FocusTracker {
    pub(crate) fn new() -> Self {
        // SAFETY: plain call returning a pseudo handle that needs no closing.
        let is_self_elevated = is_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false);
        Self {
            foreground: HWND::default(),
            foreground_app: AppIdentity::default(),
            is_foreground_eligible: false,
            is_self_elevated,
        }
    }

    /// Observes the foreground window; returns whether it changed since the last call.
    pub(crate) fn refresh(&mut self) -> FocusChange {
        let foreground = foreground_hwnd();
        if foreground == self.foreground {
            return FocusChange::Unchanged;
        }
        self.foreground = foreground;
        let process_id = process_id(foreground);
        self.is_foreground_eligible = self.is_eligible_process(process_id);
        self.foreground_app = AppIdentity::of_program(process_image_path(process_id).ok());
        FocusChange::Changed
    }

    /// Classifies the focused control right now: excluded for passwords and ineligible windows.
    pub(crate) fn field(&self) -> Field {
        if self.is_foreground_eligible && !is_password_focused() {
            Field::Open
        } else {
            Field::Excluded
        }
    }

    /// The foreground window when [`refresh`](Self::refresh) looked last.
    pub(crate) fn foreground(&self) -> WindowId {
        self.foreground.into()
    }

    /// Reads the app and the title of the foreground window. The focused field is for the caller
    /// to read.
    pub(crate) fn surroundings(&self) -> Surroundings {
        Surroundings {
            app_name: self.foreground_app.name.clone(),
            app_id: self.foreground_app.id.clone(),
            app_path: self.foreground_app.path.clone(),
            window_title: window_title(self.foreground),
            ..Surroundings::default()
        }
    }

    fn is_eligible_process(&self, process_id: u32) -> bool {
        is_eligible_process(process_id, self.is_self_elevated)
    }
}

/// Whether TypeAlike may observe the windows of the process `process_id`: a process that is not
/// TypeAlike, and not elevated unless TypeAlike is elevated too (`is_self_elevated`).
fn is_eligible_process(process_id: u32, is_self_elevated: bool) -> bool {
    // SAFETY: the call takes no argument and has no precondition.
    let is_own_process = process_id == unsafe { GetCurrentProcessId() };
    let has_owner = process_id != 0;
    if !has_owner || is_own_process {
        return false;
    }
    is_self_elevated || !is_process_elevated(process_id).unwrap_or(true)
}

/// What the search of the front window of an app needs to know of a top-level window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WindowState {
    /// Whether the window is visible and not minimized.
    is_visible: bool,
    /// Whether the window is on another virtual desktop, or hidden as a suspended app.
    is_cloaked: bool,
    is_tool_window: bool,
}

impl WindowState {
    fn of(window: HWND) -> Self {
        let mut cloaked = 0_u32;
        // SAFETY: `cloaked` is a local of the size that the call writes, and a window that closed
        // only makes the call fail.
        let is_cloaked = unsafe {
            DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                struct_size::<u32>(),
            )
        }
        .is_ok_and(|()| cloaked != 0);
        // SAFETY: plain calls with the handle of a window. A window that closed gives false and 0.
        let (is_visible, is_minimized, extended_style) = unsafe {
            (
                IsWindowVisible(window).as_bool(),
                IsIconic(window).as_bool(),
                GetWindowLongPtrW(window, GWL_EXSTYLE),
            )
        };
        let tool_window_bit = isize::try_from(WS_EX_TOOLWINDOW.0).unwrap_or_default();
        Self {
            is_visible: is_visible && !is_minimized,
            is_cloaked,
            is_tool_window: extended_style & tool_window_bit != 0,
        }
    }

    /// Whether the user can see a window in this state as a window of its app: it shows, on this
    /// virtual desktop, and it is not a tool window such as a floating toolbar.
    fn is_shown_app_window(self) -> bool {
        self.is_visible && !self.is_cloaked && !self.is_tool_window
    }
}

/// The front window of the app with `app_id`, the file name of its program: the first window of
/// that program in the Z order of the top-level windows that shows ([`WindowState`]). `None` when
/// the app has no such window, or TypeAlike may not observe it, as an elevated program.
pub(crate) fn front_window_of_app(app_id: &str) -> Option<HWND> {
    // SAFETY: plain call that returns a pseudo handle that needs no closing.
    let is_self_elevated = is_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false);
    top_level_windows()
        .into_iter()
        .filter(|&window| WindowState::of(window).is_shown_app_window())
        .find(|&window| {
            let process_id = process_id(window);
            let is_of_app = process_image_path(process_id)
                .ok()
                .as_deref()
                .and_then(program_file_name)
                .is_some_and(|program| program.eq_ignore_ascii_case(app_id));
            is_of_app && is_eligible_process(process_id, is_self_elevated)
        })
}

/// The top-level windows, in the Z order from the top.
fn top_level_windows() -> Vec<HWND> {
    let mut windows: Vec<HWND> = Vec::new();
    let windows_pointer = LPARAM(std::ptr::from_mut(&mut windows).expose_provenance().cast_signed());
    // SAFETY: the callback gets the pointer to `windows`, which lives during the call.
    if let Err(error) = unsafe { EnumWindows(Some(collect_window), windows_pointer) } {
        tracing::debug!(%error, "failed to list the top-level windows");
    }
    windows
}

/// Adds `window` to the list of [`top_level_windows`], which `windows` points to.
unsafe extern "system" fn collect_window(window: HWND, windows: LPARAM) -> BOOL {
    // SAFETY: `top_level_windows` gives the pointer to its vector, which lives during the
    // enumeration, and nothing else uses the vector then.
    let windows =
        unsafe { &mut *std::ptr::with_exposed_provenance_mut::<Vec<HWND>>(windows.0.cast_unsigned()) };
    windows.push(window);
    BOOL::from(true)
}

/// The name, the id and the program path of an app, or `None` for each that TypeAlike cannot read.
#[derive(Debug, Default)]
struct AppIdentity {
    name: Option<String>,
    id: Option<String>,
    path: Option<String>,
}

impl AppIdentity {
    /// The app whose program file is at `image_path`.
    fn of_program(image_path: Option<String>) -> Self {
        Self {
            name: image_path.as_deref().and_then(app_name),
            id: image_path
                .as_deref()
                .and_then(program_file_name)
                .map(str::to_owned),
            path: image_path,
        }
    }
}

/// The window in the foreground now.
pub(crate) fn foreground_window() -> WindowId {
    foreground_hwnd().into()
}

/// The window in the foreground now, or a null window when no window is in the foreground.
pub(crate) fn foreground_hwnd() -> HWND {
    // SAFETY: the call takes no argument and has no precondition.
    unsafe { GetForegroundWindow() }
}

/// Reads the frame of the window in the foreground now without its invisible borders, in physical
/// screen pixels. `None` when no window is in the foreground.
pub(crate) fn foreground_window_bounds() -> Option<RECT> {
    let window = foreground_hwnd();
    if window.is_invalid() {
        return None;
    }
    let mut bounds = RECT::default();
    // SAFETY: `bounds` is a local of the size that the call writes, and a window that closed only
    // makes the call fail.
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut bounds).cast(),
            struct_size::<RECT>(),
        )
    }
    .ok()?;
    Some(bounds)
}

/// The thread of the window in the foreground now, or thread 0 when no window is in the
/// foreground.
pub(crate) fn foreground_thread() -> u32 {
    // SAFETY: the call takes no output pointer, and a null window gives thread 0.
    unsafe { GetWindowThreadProcessId(foreground_hwnd(), None) }
}

/// Why TypeAlike knows no program for a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MissingProgram {
    /// The window does not exist, as when no window is in the foreground.
    NoWindow,
    /// Windows does not give the path of the program of the window.
    NoPath,
}

/// The full path of the program of `window`.
///
/// # Errors
///
/// [`MissingProgram::NoWindow`] when `window` does not exist, and [`MissingProgram::NoPath`] when
/// Windows does not give the path of its program.
pub(crate) fn program_of(window: HWND) -> std::result::Result<String, MissingProgram> {
    let process_id = process_id(window);
    if process_id == 0 {
        return Err(MissingProgram::NoWindow);
    }
    process_image_path(process_id).map_err(|_denied| MissingProgram::NoPath)
}

/// The file name of the program of `window` for a record of the log, or [`NO_PROGRAM`] when
/// TypeAlike knows no program for it. It holds no user text.
pub(crate) fn program_file_name_of(window: HWND) -> String {
    program_of(window)
        .ok()
        .as_deref()
        .and_then(program_file_name)
        .unwrap_or(NO_PROGRAM)
        .to_owned()
}

/// The process of `window`, or process 0 when the window does not exist.
pub(crate) fn process_id(window: HWND) -> u32 {
    let mut process_id = 0;
    // SAFETY: the output pointer refers to a local.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process_id)) };
    process_id
}

/// Whether `window` is a top-level window of Chromium.
pub(crate) fn is_chromium_window(window: HWND) -> bool {
    window_class(window).is_some_and(|class| class == CHROMIUM_WINDOW_CLASS)
}

/// Reads the class name of the focused window of the foreground thread, else of the foreground
/// window. The program of the window gave the class its name, so it holds no user text. `None`
/// when no window is in the foreground.
pub(crate) fn focused_window_class() -> Option<String> {
    let focused = foreground_thread_state()
        .map(|thread_state| thread_state.hwndFocus)
        .filter(|window| !window.is_invalid());
    window_class(focused.unwrap_or_else(foreground_hwnd))
}

/// Reads the class name of `window`, which the program that made the class gave it. `None` when
/// the window does not exist.
fn window_class(window: HWND) -> Option<String> {
    let mut units = [0_u16; MAX_CLASS_NAME_UNITS];
    // SAFETY: the buffer is valid for the call, and a window that closed only makes it fail.
    let written = unsafe { GetClassNameW(window, &mut units) };
    let length = usize::try_from(written).ok().filter(|&length| length > 0)?;
    Some(String::from_utf16_lossy(units.get(..length)?))
}

/// Whether the app with `app_id`, the file name of its program, gives no caret and no text through
/// UIA ([`NO_CARET_PROGRAMS`]). It matches by its program, never by the shape of its UIA tree,
/// because a game can also give only its window.
pub(crate) fn gives_no_caret(app_id: &str) -> bool {
    NO_CARET_PROGRAMS
        .iter()
        .any(|program| program.eq_ignore_ascii_case(app_id))
}

/// Reads the title of `window`. For a window of another process, the system reads the title
/// itself and sends no message to that process.
pub(crate) fn window_title(window: HWND) -> Option<String> {
    let mut units = [0_u16; MAX_WINDOW_TITLE_UNITS];
    // SAFETY: the buffer is valid for the call.
    let written = unsafe { GetWindowTextW(window, &mut units) };
    let title = units.get(..usize::try_from(written).ok()?)?;
    (!title.is_empty()).then(|| String::from_utf16_lossy(title))
}

fn process_image_path(process_id: u32) -> Result<String> {
    // SAFETY: plain call. The handle is owned right after.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }?;
    // SAFETY: OpenProcess returned a valid handle that nothing else owns.
    let process = unsafe { Owned::new(process) };
    let mut units = [0_u16; MAX_PATH_UNITS];
    let mut length = u32::try_from(units.len()).expect("the path buffer size fits in u32");
    // SAFETY: the buffer and its length are locals of the length passed.
    unsafe {
        QueryFullProcessImageNameW(
            *process,
            PROCESS_NAME_WIN32,
            PWSTR(units.as_mut_ptr()),
            &raw mut length,
        )
    }?;
    let path = units
        .get(..usize::try_from(length).unwrap_or_default())
        .unwrap_or_default();
    Ok(String::from_utf16_lossy(path))
}

/// Names an app by the file name of its program, without the extension.
fn app_name(image_path: &str) -> Option<String> {
    let file_name = program_file_name(image_path)?;
    let name = file_name.rsplit_once('.').map_or(file_name, |(stem, _)| stem);
    (!name.is_empty()).then(|| name.to_owned())
}

fn program_file_name(image_path: &str) -> Option<&str> {
    image_path
        .rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
}

/// Sends `message` to `window`, with `lparam` as its only parameter. Returns the reply when the
/// window answers in time.
pub(crate) fn ask(window: HWND, message: u32, lparam: LPARAM) -> Option<usize> {
    let mut reply = 0;
    // SAFETY: the message carries no pointer, and the result pointer refers to a local.
    let replied = unsafe {
        SendMessageTimeoutW(
            window,
            message,
            WPARAM(0),
            lparam,
            SMTO_ABORTIFHUNG,
            REPLY_TIMEOUT_MS,
            Some(&raw mut reply),
        )
    };
    (replied.0 != 0).then_some(reply)
}

/// Reads the state of the GUI thread of the foreground window, such as its focused window and its
/// caret.
pub(crate) fn foreground_thread_state() -> Option<GUITHREADINFO> {
    let thread = foreground_thread();
    let mut thread_state = GUITHREADINFO {
        cbSize: struct_size::<GUITHREADINFO>(),
        ..GUITHREADINFO::default()
    };
    // SAFETY: `thread_state` is a local with its size set, and thread 0 reads the foreground thread.
    unsafe { GetGUIThreadInfo(thread, &raw mut thread_state) }.ok()?;
    Some(thread_state)
}

/// Reads the client area of the focused window of the foreground thread, in physical screen
/// pixels: the part of the window inside its borders and scroll bars, where it shows its content.
/// `None` when no window has the focus.
pub(crate) fn focused_client_area() -> Option<RECT> {
    let window = foreground_thread_state()?.hwndFocus;
    if window.is_invalid() {
        return None;
    }
    let mut client_area = RECT::default();
    // SAFETY: the output is a local, and a window that closed only makes the call fail.
    unsafe { GetClientRect(window, &raw mut client_area) }.ok()?;
    let mut top_left = POINT {
        x: client_area.left,
        y: client_area.top,
    };
    let mut bottom_right = POINT {
        x: client_area.right,
        y: client_area.bottom,
    };
    // SAFETY: the points are locals, and a window that closed only makes the calls fail.
    let is_mapped = unsafe {
        ClientToScreen(window, &raw mut top_left).as_bool()
            && ClientToScreen(window, &raw mut bottom_right).as_bool()
    };
    is_mapped.then(|| display::rect_between(top_left, bottom_right))
}

fn is_process_elevated(process_id: u32) -> Result<bool> {
    // SAFETY: plain call; the handle is owned right after.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }?;
    // SAFETY: OpenProcess returned a valid handle that nothing else owns.
    let process = unsafe { Owned::new(process) };
    is_elevated(*process)
}

fn is_elevated(process: HANDLE) -> Result<bool> {
    let mut token = HANDLE::default();
    // SAFETY: `process` is valid for the call and the output is a local.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }?;
    // SAFETY: OpenProcessToken returned a valid handle that nothing else owns.
    let token = unsafe { Owned::new(token) };
    let mut elevation = TOKEN_ELEVATION::default();
    let mut written = 0;
    // SAFETY: the output buffer is a local of exactly the size passed.
    unsafe {
        GetTokenInformation(
            *token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            struct_size::<TOKEN_ELEVATION>(),
            &raw mut written,
        )
    }?;
    Ok(elevation.TokenIsElevated != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_is_named_by_its_program_file() {
        let cases = [
            (r"C:\Program Files\Slack\slack.exe", Some("slack")),
            (r"C:\Windows\notepad.EXE", Some("notepad")),
            ("WINWORD", Some("WINWORD")),
            (r"C:\Apps\", None),
        ];

        let names = cases.map(|(path, _)| app_name(path));

        assert_eq!(names, cases.map(|(_, name)| name.map(str::to_owned)));
    }

    #[test]
    fn app_id_is_the_file_name_of_its_program() {
        let cases = [
            (
                r"C:\Program Files\Microsoft Office\root\Office16\OUTLOOK.EXE",
                Some("OUTLOOK.EXE"),
            ),
            ("slack.exe", Some("slack.exe")),
            (r"C:\Apps\", None),
        ];

        let ids = cases.map(|(path, _)| program_file_name(path));

        assert_eq!(ids, cases.map(|(_, id)| id));
    }

    const SHOWN: WindowState = WindowState {
        is_visible: true,
        is_cloaked: false,
        is_tool_window: false,
    };

    #[test]
    fn visible_window_on_this_desktop_is_a_shown_app_window() {
        assert!(SHOWN.is_shown_app_window());
    }

    #[test]
    fn hidden_cloaked_or_tool_window_is_not_a_shown_app_window() {
        let states = [
            WindowState {
                is_visible: false,
                ..SHOWN
            },
            WindowState {
                is_cloaked: true,
                ..SHOWN
            },
            WindowState {
                is_tool_window: true,
                ..SHOWN
            },
        ];

        let answers = states.map(WindowState::is_shown_app_window);

        assert_eq!(answers, [false; 3]);
    }

    #[test]
    fn herdr_gives_no_caret() {
        let app_ids = ["herdr-app.exe", "Herdr-App.EXE"];

        let answers = app_ids.map(gives_no_caret);

        assert_eq!(answers, [true; 2]);
    }

    #[test]
    fn other_programs_give_their_caret() {
        let app_ids = ["WindowsTerminal.exe", "Code.exe", "Zed.exe", "herdr-core.exe"];

        let answers = app_ids.map(gives_no_caret);

        assert_eq!(answers, [false; 4]);
    }
}
