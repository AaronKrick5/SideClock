//! Safe wrappers for Windows calls.
//!
//! This is the only module that is permitted to contain `unsafe` code.
//! Only documented Windows interfaces are used. No code is injected into
//! other programs and the taskbar is not changed.

use crate::config::{BackgroundStyle, ClockSettings, OUTLINE_WIDTH};
use crate::fullscreen::WindowInfo;
use crate::geometry::{self, Rect};
use crate::icon;
use crate::monitors::{DisplayTarget, RawMonitor};
use crate::render;
use core::ffi::c_void;
use std::cell::Cell;
use std::mem::size_of;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_MODE_INFO, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{
    COLORREF, ERROR_SUCCESS, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, SYSTEMTIME,
    WPARAM,
};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::Globalization::{
    DATE_SHORTDATE, ENUM_DATE_FORMATS_FLAGS, GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx,
    LOCALE_IFIRSTDAYOFWEEK, LOCALE_IFIRSTWEEKOFYEAR, TIME_FORMAT_FLAGS, TIME_NOSECONDS,
};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, CreateBitmap, CreateCompatibleDC, CreateDIBSection,
    CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors,
    EnumFontFamiliesExW, FW_NORMAL, GdiFlush, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, HDC,
    HGDIOBJ, HMONITOR, LOGFONTW, MONITORINFO, MONITORINFOEXW, OUT_DEFAULT_PRECIS, ReleaseDC,
    SelectObject, SetBkMode, SetTextColor, TEXTMETRICW, TRANSPARENT, TextOutW,
};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    CreateMutexW, GR_GDIOBJECTS, GR_USEROBJECTS, GetCurrentProcess, GetGuiResources,
    GetProcessHandleCount, WaitForSingleObject,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_LBUTTON, VK_RBUTTON,
};
use windows::Win32::UI::Shell::{ABM_GETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EnumWindows, FindWindowExW,
    FindWindowW, GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindow, GetWindowLongW, GetWindowRect,
    HICON, HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOP, HWND_TOPMOST, ICONINFO, IDC_ARROW, IDYES,
    IsIconic, IsWindowVisible, KillTimer, LoadCursorW, MA_NOACTIVATE, MB_ICONINFORMATION,
    MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MONITORINFOF_PRIMARY, MSG, MessageBoxW, PBT_APMRESUMEAUTOMATIC,
    PBT_APMRESUMESUSPEND, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SM_CXSMICON, SW_HIDE, SW_RESTORE, SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, ULW_ALPHA,
    UpdateLayeredWindow, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CONTEXTMENU,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_NULL,
    WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMECHANGE, WM_TIMER, WNDCLASSEXW,
    WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowTextW, WM_CLOSE};
use windows::Win32::UI::WindowsAndMessaging::{
    HTCLIENT, IDC_SIZEALL, SM_SWAPBUTTON, SWP_NOZORDER, SetCursor, SetWindowLongW, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_SETCURSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_DEFBUTTON2, MB_ICONWARNING};
use windows::core::{BOOL, HSTRING, PCWSTR, w};

// ---------------------------------------------------------------------------
// Events for the application
// ---------------------------------------------------------------------------

/// What the application must do. The window procedures translate Windows
/// messages into these events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// The displayed time can be out of date. Draw again and set the next timer.
    Tick,
    /// Monitors or settings of Windows changed. Read the monitor list again.
    Rebuild,
    /// The user did a right-click on a clock.
    Menu,
    /// The user started the program a second time. Ask for the monitor selection.
    Select,
    /// Time to check for full-screen applications below the clocks.
    FullscreenCheck,
    /// Time to check that each clock is still in front of the "always on
    /// top" full-screen window that it must stay in front of.
    KeepFrontCheck,
    /// The settings window saved changed settings. Read the settings file again.
    SettingsChanged,
    /// A different window is now in the foreground (for example after a
    /// click on the desktop). Desktop-only clocks check their place.
    Foreground,
    /// The program was started a second time: open the settings window.
    OpenSettings,
    /// Time for the hourly health line in the log (also the hourly check
    /// whether an update check is due).
    Health,
    /// Time for the first update check after start.
    UpdateCheckTime,
    /// A background update check or download has a result.
    UpdateResult,
    /// The user clicked the update balloon of the tray icon.
    BalloonClick,
    /// The user moved the clock window with this handle with the mouse and
    /// released the button (build P1). Save its new position.
    DragEnd(isize),
}

type Handler = fn(Event);

static HANDLER: OnceLock<Handler> = OnceLock::new();
static CONTROLLER: AtomicIsize = AtomicIsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

const CONTROLLER_CLASS: PCWSTR = w!("SideClock.Controller");
const CLOCK_CLASS: PCWSTR = w!("SideClock.Clock");

const TIMER_TICK: usize = 1;
const TIMER_REBUILD: usize = 2;
const TIMER_RETRY: usize = 3;
const TIMER_FULLSCREEN: usize = 4;
const TIMER_KEEP_FRONT: usize = 5;
const TIMER_HEALTH: usize = 6;
const TIMER_UPDATE_START: usize = 7;
/// One health line in the log each hour (user decision 2026-12-16).
const HEALTH_MS: u32 = 3_600_000;
/// Time between the small checks that keep a clock in front of an "always on
/// top" full-screen window. Short, because some programs (PotPlayer at play
/// and pause) move their window in front again.
const KEEP_FRONT_CHECK_MS: u32 = 100;
/// Time between checks for full-screen applications.
const FULLSCREEN_CHECK_MS: u32 = 1000;
/// Time between checks when Windows has no hardware data for a monitor.
const RETRY_DELAY_MS: u32 = 1000;
/// Display changes come in groups. Wait this long, then read the monitor list one time.
const REBUILD_DELAY_MS: u32 = 300;

const WM_APP_MENU: u32 = WM_APP + 1;
const WM_APP_SELECT: u32 = WM_APP + 2;
const WM_APP_REBUILD: u32 = WM_APP + 3;
const WM_APP_TRAY: u32 = WM_APP + 4;
const WM_APP_SETTINGS_CHANGED: u32 = WM_APP + 5;
const WM_APP_OPEN_SETTINGS: u32 = WM_APP + 6;
const WM_APP_UPDATE_RESULT: u32 = WM_APP + 7;
const WM_APP_DRAG_END: u32 = WM_APP + 8;

/// Identifier of the tray icon of this program.
const TRAY_ICON_ID: u32 = 1;
static TRAY_ICON: AtomicIsize = AtomicIsize::new(0);
static TRAY_TIP: OnceLock<String> = OnceLock::new();

fn hwnd_from(value: isize) -> HWND {
    HWND(value as *mut c_void)
}

fn controller() -> Option<HWND> {
    let v = CONTROLLER.load(Ordering::Relaxed);
    if v == 0 { None } else { Some(hwnd_from(v)) }
}

fn dispatch(event: Event) {
    if let Some(handler) = HANDLER.get() {
        handler(event);
    }
}

// ---------------------------------------------------------------------------
// Start, message loop, stop
// ---------------------------------------------------------------------------

/// Names of the installed fonts, sorted, without the vertical fonts
/// (names that start with `@`).
pub fn font_names() -> Vec<String> {
    unsafe extern "system" fn add_font(
        font: *const LOGFONTW,
        _metric: *const TEXTMETRICW,
        _kind: u32,
        list: LPARAM,
    ) -> i32 {
        // SAFETY: Windows gives a valid LOGFONTW for each font. `list` is the
        // pointer to the vector below, which lives until EnumFontFamiliesExW returns.
        let (font, list) = unsafe { (&*font, &mut *(list.0 as *mut Vec<String>)) };
        let len = font.lfFaceName.iter().position(|&c| c == 0).unwrap_or(32);
        let name = String::from_utf16_lossy(&font.lfFaceName[..len]);
        if !name.is_empty() && !name.starts_with('@') {
            list.push(name);
        }
        1
    }

    let mut list: Vec<String> = Vec::new();
    let filter = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    // SAFETY: the screen drawing context is released below. The callback only
    // uses `list` while this function runs.
    unsafe {
        let dc = GetDC(None);
        if !dc.0.is_null() {
            EnumFontFamiliesExW(
                dc,
                &filter,
                Some(add_font),
                LPARAM(&mut list as *mut Vec<String> as isize),
                0,
            );
            ReleaseDC(None, dc);
        }
    }
    list.sort_by_key(|n| n.to_lowercase());
    list.dedup();
    list
}

/// Tell the running clock program that the settings file changed.
/// Returns false if no clock program runs.
pub fn notify_settings_changed() -> bool {
    // SAFETY: the class name is a valid static string. The window name is null.
    let found = unsafe { FindWindowW(CONTROLLER_CLASS, PCWSTR::null()) };
    match found {
        Ok(hwnd) if !hwnd.0.is_null() => {
            // SAFETY: posting a message with no pointers to a window handle is safe.
            unsafe { PostMessageW(Some(hwnd), WM_APP_SETTINGS_CHANGED, WPARAM(0), LPARAM(0)) }
                .is_ok()
        }
        _ => false,
    }
}

/// Title of the settings window. Also used to find an open settings window.
pub const SETTINGS_TITLE: &str = "SideClock settings";

/// If the settings window is open, bring it to the front. Returns true if
/// it was found.
pub fn focus_settings_window() -> bool {
    let title = HSTRING::from(SETTINGS_TITLE);
    // SAFETY: the window name is a valid string that lives until the call returns.
    let found = unsafe { FindWindowW(PCWSTR::null(), &title) };
    match found {
        Ok(hwnd) if !hwnd.0.is_null() => {
            // SAFETY: valid window handle. The calls have no pointer arguments.
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            true
        }
        _ => false,
    }
}

/// Ask every open settings window to close (used by "Exit" and after an
/// update, user decision 2026-12-17). The settings window saves a pending
/// change when it closes. Message boxes of the settings program have the
/// same title, so dialog windows (class `#32770`) are skipped. Returns the
/// number of windows asked.
pub fn close_settings_windows() -> usize {
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only uses the vector pointer during this call.
    unsafe {
        let _ = EnumWindows(
            Some(collect_window),
            LPARAM(&mut handles as *mut Vec<HWND> as isize),
        );
    }
    let mut asked = 0;
    for hwnd in handles {
        let mut buffer = [0u16; 128];
        // SAFETY: valid buffer. A closed window gives 0 characters.
        let length = unsafe { GetWindowTextW(hwnd, &mut buffer) }.max(0) as usize;
        if wide_to_string(&buffer[..length]) != SETTINGS_TITLE || class_name(hwnd) == "#32770" {
            continue;
        }
        // SAFETY: posting a message with no pointers is safe.
        if unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok() {
            asked += 1;
        }
    }
    asked
}

/// Open the settings window: bring an open one to the front, or start this
/// program again with the settings argument.
pub fn open_settings(argument: &str) -> Result<(), String> {
    if focus_settings_window() {
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| format!("cannot find program file: {e}"))?;
    std::process::Command::new(exe)
        .arg(argument)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("cannot start settings window: {e}"))
}

/// Prepare the process and create the hidden controller window.
pub fn init(handler: Handler) -> Result<(), String> {
    let _ = HANDLER.set(handler);

    // SAFETY: all calls below receive valid arguments. Pointers are to local
    // structures that live until each call returns.
    unsafe {
        // Each monitor has its own scaling value. Without this call Windows
        // would scale the window and the text would not be sharp.
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        TASKBAR_CREATED.store(
            RegisterWindowMessageW(w!("TaskbarCreated")),
            Ordering::Relaxed,
        );

        let module = GetModuleHandleW(PCWSTR::null()).map_err(|e| e.to_string())?;
        let instance: HINSTANCE = module.into();
        let cursor = LoadCursorW(None, IDC_ARROW).map_err(|e| e.to_string())?;

        let controller_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(controller_proc),
            hInstance: instance,
            lpszClassName: CONTROLLER_CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&controller_class) == 0 {
            return Err("cannot register controller window class".into());
        }

        let clock_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(clock_proc),
            hInstance: instance,
            hCursor: cursor,
            lpszClassName: CLOCK_CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&clock_class) == 0 {
            return Err("cannot register clock window class".into());
        }

        // A hidden top-level window. It receives the Windows notifications
        // for display, time, and power changes. It is never shown.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CONTROLLER_CLASS,
            // The title tells a second start which version and program file
            // run (build M5).
            &HSTRING::from(crate::instance::controller_title(
                crate::buildinfo::VERSION,
                &exe_text(),
            )),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
        .map_err(|e| e.to_string())?;
        CONTROLLER.store(hwnd.0 as isize, Ordering::Relaxed);

        // Notification when another window comes to the foreground, so that
        // a desktop-only clock goes back in front of the desktop at once
        // (FR-11a). Out of context: no code goes into other programs. If
        // this fails, the check each second still does the work.
        let _ = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_hook),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
    }
    Ok(())
}

/// Called by Windows on this thread (in the message loop) when the
/// foreground window changes.
unsafe extern "system" fn foreground_hook(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    dispatch(Event::Foreground);
}

/// Process Windows messages until the program stops.
pub fn run_loop() {
    let mut msg = MSG::default();
    // SAFETY: `msg` is a valid structure for the full loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Stop the program.
pub fn quit() {
    tray_remove();
    if let Some(hwnd) = controller() {
        // SAFETY: the handle is the controller window of this thread.
        let _ = unsafe { DestroyWindow(hwnd) };
    }
}

/// Ask for an `Event::Tick` after the given time.
pub fn set_tick_timer(milliseconds: u32) {
    if let Some(hwnd) = controller() {
        // SAFETY: valid window handle, no callback function.
        unsafe { SetTimer(Some(hwnd), TIMER_TICK, milliseconds.max(10), None) };
    }
}

/// Ask for an `Event::Rebuild` after a short delay. Many calls give one event.
pub fn schedule_rebuild() {
    if let Some(hwnd) = controller() {
        // SAFETY: valid window handle, no callback function.
        unsafe { SetTimer(Some(hwnd), TIMER_REBUILD, REBUILD_DELAY_MS, None) };
    }
}

/// Ask for an `Event::Rebuild` after one second. Used to check again when
/// Windows had no hardware data for a monitor.
pub fn schedule_retry() {
    if let Some(hwnd) = controller() {
        // SAFETY: valid window handle, no callback function.
        unsafe { SetTimer(Some(hwnd), TIMER_RETRY, RETRY_DELAY_MS, None) };
    }
}

/// Start or stop the regular `Event::FullscreenCheck`.
pub fn set_fullscreen_timer(active: bool) {
    if let Some(hwnd) = controller() {
        // SAFETY: valid window handle and timer identifier, no callback function.
        unsafe {
            if active {
                SetTimer(Some(hwnd), TIMER_FULLSCREEN, FULLSCREEN_CHECK_MS, None);
            } else {
                let _ = KillTimer(Some(hwnd), TIMER_FULLSCREEN);
            }
        }
    }
}

/// Start or stop the regular `Event::KeepFrontCheck`.
pub fn set_keep_front_timer(active: bool) {
    if let Some(hwnd) = controller() {
        // SAFETY: valid window handle and timer identifier, no callback function.
        unsafe {
            if active {
                SetTimer(Some(hwnd), TIMER_KEEP_FRONT, KEEP_FRONT_CHECK_MS, None);
            } else {
                let _ = KillTimer(Some(hwnd), TIMER_KEEP_FRONT);
            }
        }
    }
}

/// Ask for an `Event::Select` from the message loop.
pub fn post_select_request() {
    if let Some(hwnd) = controller() {
        // SAFETY: posting a message with no pointers is safe.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_SELECT, WPARAM(0), LPARAM(0)) };
    }
}

unsafe extern "system" fn controller_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TIMER if wparam.0 == TIMER_TICK => {
            dispatch(Event::Tick);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_REBUILD || wparam.0 == TIMER_RETRY => {
            // SAFETY: valid window handle and timer identifier.
            let _ = unsafe { KillTimer(Some(hwnd), wparam.0) };
            dispatch(Event::Rebuild);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_APP_REBUILD => {
            schedule_rebuild();
            LRESULT(0)
        }
        WM_TIMECHANGE => {
            dispatch(Event::Tick);
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let kind = wparam.0 as u32;
            if kind == PBT_APMRESUMEAUTOMATIC || kind == PBT_APMRESUMESUSPEND {
                schedule_rebuild();
                dispatch(Event::Tick);
            }
            LRESULT(1)
        }
        WM_APP_MENU => {
            dispatch(Event::Menu);
            LRESULT(0)
        }
        WM_APP_SELECT => {
            dispatch(Event::Select);
            LRESULT(0)
        }
        WM_APP_OPEN_SETTINGS => {
            dispatch(Event::OpenSettings);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_HEALTH => {
            dispatch(Event::Health);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_UPDATE_START => {
            // One time only.
            // SAFETY: valid window handle and timer identifier.
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_UPDATE_START) };
            dispatch(Event::UpdateCheckTime);
            LRESULT(0)
        }
        WM_APP_UPDATE_RESULT => {
            dispatch(Event::UpdateResult);
            LRESULT(0)
        }
        WM_APP_SETTINGS_CHANGED => {
            dispatch(Event::SettingsChanged);
            LRESULT(0)
        }
        WM_APP_DRAG_END => {
            dispatch(Event::DragEnd(wparam.0 as isize));
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_KEEP_FRONT => {
            dispatch(Event::KeepFrontCheck);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_FULLSCREEN => {
            dispatch(Event::FullscreenCheck);
            LRESULT(0)
        }
        WM_APP_TRAY => {
            // The low part of `lparam` is the mouse or keyboard message on the icon.
            let action = (lparam.0 as u32) & 0xFFFF;
            if action == WM_RBUTTONUP || action == WM_LBUTTONUP || action == WM_CONTEXTMENU {
                dispatch(Event::Menu);
            } else if action == NIN_BALLOONUSERCLICK {
                dispatch(Event::BalloonClick);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            tray_remove();
            CONTROLLER.store(0, Ordering::Relaxed);
            // SAFETY: always safe to call on the thread of the message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            let taskbar_created = TASKBAR_CREATED.load(Ordering::Relaxed);
            if taskbar_created != 0 && msg == taskbar_created {
                // Windows Explorer started again. The tray icon is gone: add it again.
                tray_show();
                schedule_rebuild();
                return LRESULT(0);
            }
            // SAFETY: the arguments are the unchanged arguments of this call.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

/// Window procedure of the clock windows. It keeps no state.
unsafe extern "system" fn clock_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        // A click must not give the keyboard focus to the clock.
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // Position unlocked: a move cursor over the clock, and the left
        // button moves it (build P1). Locked: a left click does nothing (FR-24).
        WM_SETCURSOR
            if DRAG_ALLOWED.load(Ordering::Relaxed) && (lparam.0 as u32 & 0xFFFF) == HTCLIENT =>
        {
            // SAFETY: a system cursor; no handle is released.
            unsafe {
                if let Ok(cursor) = LoadCursorW(None, IDC_SIZEALL) {
                    SetCursor(Some(cursor));
                }
            }
            LRESULT(1)
        }
        WM_LBUTTONDOWN => {
            drag_start(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            drag_step(hwnd);
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            drag_step(hwnd);
            drag_end(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == TIMER_DRAG => {
            // The timer follows the mouse also when Windows sends no mouse
            // messages to the clock (it is never the foreground window), and
            // ends the move when the button is up.
            drag_step(hwnd);
            if !primary_button_down() {
                drag_end(hwnd);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Some(ctl) = controller() {
                // SAFETY: posting a message with no pointers is safe.
                let _ = unsafe { PostMessageW(Some(ctl), WM_APP_MENU, WPARAM(0), LPARAM(0)) };
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            // The monitor arrangement changed. Windows can move this window to
            // a different monitor. Hide it immediately. The rebuild shows it
            // again only if its monitor is selected and available.
            // SAFETY: valid window handle.
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            schedule_rebuild();
            LRESULT(0)
        }
        WM_DPICHANGED => {
            schedule_rebuild();
            LRESULT(0)
        }
        // SAFETY: the arguments are the unchanged arguments of this call.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

// ---------------------------------------------------------------------------
// Moving a clock with the mouse (build P1)
// ---------------------------------------------------------------------------

/// Timer of a clock window while it is moved with the mouse.
const TIMER_DRAG: usize = 20;
/// Time between position updates while a clock is moved.
const DRAG_STEP_MS: u32 = 15;

/// True while the position is unlocked: the left button moves a clock.
static DRAG_ALLOWED: AtomicBool = AtomicBool::new(false);
/// Clock window that is being moved, or 0. A draw does not change the
/// position of this window.
static DRAG_HWND: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy)]
struct DragState {
    hwnd: isize,
    /// Cursor position inside the window when the button went down.
    grab: (i32, i32),
    /// Monitor of the clock. The clock cannot leave it (FR-2, FR-5).
    monitor: Rect,
    moved: bool,
}

thread_local! {
    static DRAG: Cell<Option<DragState>> = const { Cell::new(None) };
}

/// Allow or stop moving the clocks with the mouse (position unlocked or locked).
pub fn set_drag_allowed(allowed: bool) {
    DRAG_ALLOWED.store(allowed, Ordering::Relaxed);
}

fn cursor_position() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: pointer to a local structure.
    unsafe { GetCursorPos(&mut p) }.ok()?;
    Some((p.x, p.y))
}

fn window_rect(hwnd: HWND) -> Option<Rect> {
    let mut r = RECT::default();
    // SAFETY: pointer to a local structure. A closed window gives an error.
    unsafe { GetWindowRect(hwnd, &mut r) }.ok()?;
    Some(Rect {
        left: r.left,
        top: r.top,
        right: r.right,
        bottom: r.bottom,
    })
}

/// Rectangle of the monitor that has the window (or is nearest to it).
fn monitor_rect_of(hwnd: HWND) -> Option<Rect> {
    // SAFETY: valid window handle; `info` has the correct size field.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let r = info.rcMonitor;
        Some(Rect {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        })
    }
}

/// True while the primary mouse button is down (the right button if the
/// buttons are swapped in the Windows settings).
fn primary_button_down() -> bool {
    // SAFETY: no pointers.
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
            VK_RBUTTON
        } else {
            VK_LBUTTON
        };
        (GetAsyncKeyState(i32::from(key.0)) as u16) & 0x8000 != 0
    }
}

fn drag_start(hwnd: HWND) {
    if !DRAG_ALLOWED.load(Ordering::Relaxed) || DRAG.get().is_some() {
        return;
    }
    let (Some(cursor), Some(rect), Some(monitor)) =
        (cursor_position(), window_rect(hwnd), monitor_rect_of(hwnd))
    else {
        return;
    };
    DRAG.set(Some(DragState {
        hwnd: hwnd.0 as isize,
        grab: (cursor.0 - rect.left, cursor.1 - rect.top),
        monitor,
        moved: false,
    }));
    DRAG_HWND.store(hwnd.0 as isize, Ordering::Relaxed);
    // SAFETY: valid window handle of this thread, no callback function.
    unsafe {
        SetCapture(hwnd);
        SetTimer(Some(hwnd), TIMER_DRAG, DRAG_STEP_MS, None);
    }
}

/// Put the clock under the cursor, inside its monitor.
fn drag_step(hwnd: HWND) {
    let Some(mut drag) = DRAG.get() else { return };
    if drag.hwnd != hwnd.0 as isize {
        return;
    }
    let (Some(cursor), Some(rect)) = (cursor_position(), window_rect(hwnd)) else {
        return;
    };
    let m = drag.monitor;
    let x = (cursor.0 - drag.grab.0)
        .min(m.right - rect.width())
        .max(m.left);
    let y = (cursor.1 - drag.grab.1)
        .min(m.bottom - rect.height())
        .max(m.top);
    if (x, y) == (rect.left, rect.top) {
        return;
    }
    // SAFETY: valid window handle. Size and window order do not change.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    drag.moved = true;
    DRAG.set(Some(drag));
}

/// End the move. If the clock moved, the application saves the position.
fn drag_end(hwnd: HWND) {
    let Some(drag) = DRAG.get() else { return };
    if drag.hwnd != hwnd.0 as isize {
        return;
    }
    // Clear the state first: ReleaseCapture sends a message to this window.
    DRAG.set(None);
    DRAG_HWND.store(0, Ordering::Relaxed);
    // SAFETY: valid window handle of this thread.
    unsafe {
        let _ = KillTimer(Some(hwnd), TIMER_DRAG);
        if GetCapture() == hwnd {
            let _ = ReleaseCapture();
        }
    }
    if drag.moved
        && let Some(ctl) = controller()
    {
        // SAFETY: posting a message with no pointers is safe.
        let _ = unsafe {
            PostMessageW(
                Some(ctl),
                WM_APP_DRAG_END,
                WPARAM(drag.hwnd as usize),
                LPARAM(0),
            )
        };
    }
}

// ---------------------------------------------------------------------------
// Taskbar state (build P1)
// ---------------------------------------------------------------------------

/// True if the Windows taskbar is set to hide automatically. Windows 11 uses
/// one setting for the taskbars of all monitors. False if Windows Explorer
/// does not answer.
pub fn taskbar_auto_hide() -> bool {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        ..Default::default()
    };
    // SAFETY: `data` is a complete structure with the correct size field.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) };
    (state as u32) & ABS_AUTOHIDE != 0
}

// ---------------------------------------------------------------------------
// Tray icon (Windows notification area)
// ---------------------------------------------------------------------------

/// Make the program icon from calculated pixels. No icon file is necessary.
fn create_program_icon() -> Option<HICON> {
    // SAFETY: the bitmaps are valid until they are deleted at the end. The
    // pixel copy has the exact size of the bitmap memory.
    unsafe {
        let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
        let pixels = icon::clock_icon(size as usize);

        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ::from(color));
            return None;
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u32, pixels.len());

        // A mask bitmap is necessary, but the transparency comes from the
        // color bitmap. One bit for each pixel, rows have an even byte count.
        let mask_row_bytes = (size as usize).div_ceil(16) * 2;
        let mask_bits = vec![0u8; mask_row_bytes * size as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(mask_bits.as_ptr() as *const c_void));

        let icon_info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&icon_info).ok();
        let _ = DeleteObject(HGDIOBJ::from(color));
        let _ = DeleteObject(HGDIOBJ::from(mask));
        icon
    }
}

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        ..Default::default()
    };
    let icon = TRAY_ICON.load(Ordering::Relaxed);
    if icon != 0 {
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.hIcon = HICON(icon as *mut c_void);
    } else {
        data.uFlags = NIF_MESSAGE | NIF_TIP;
    }
    data.uCallbackMessage = WM_APP_TRAY;
    if let Some(tip) = TRAY_TIP.get() {
        // The text field has a fixed size. Keep one place for the end mark.
        for (target, source) in data.szTip.iter_mut().take(127).zip(tip.encode_utf16()) {
            *target = source;
        }
    }
    data
}

/// Show the tray icon. Returns false if Windows did not accept it (for
/// example when Windows Explorer does not run at this moment).
fn tray_show() -> bool {
    let Some(hwnd) = controller() else {
        return false;
    };
    if TRAY_ICON.load(Ordering::Relaxed) == 0
        && let Some(icon) = create_program_icon()
    {
        TRAY_ICON.store(icon.0 as isize, Ordering::Relaxed);
    }
    let data = tray_data(hwnd);
    // SAFETY: `data` is a complete structure with the correct size field.
    unsafe { Shell_NotifyIconW(NIM_ADD, &data) }.as_bool()
}

/// Add the tray icon with the given text. A click on the icon gives an
/// `Event::Menu`. The icon is added again automatically after a Windows
/// Explorer restart.
pub fn tray_add(tip: &str) -> bool {
    let _ = TRAY_TIP.set(tip.to_string());
    tray_show()
}

/// Remove the tray icon.
pub fn tray_remove() {
    if let Some(hwnd) = controller() {
        let data = tray_data(hwnd);
        // SAFETY: `data` is a complete structure with the correct size field.
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    }
}

// ---------------------------------------------------------------------------
// Other windows (for the full-screen check)
// ---------------------------------------------------------------------------

unsafe extern "system" fn collect_window(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the pointer to the vector that `visible_windows`
    // passes. The vector lives until `EnumWindows` returns.
    let list = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
    list.push(hwnd);
    // A limit, so that an unexpected window list cannot use much memory.
    BOOL::from(list.len() < 4000)
}

/// Data of one top-level window, before any filter.
struct RawWindow {
    hwnd: isize,
    rect: Rect,
    visible: bool,
    iconic: bool,
    /// DWM cloak value. 0: not cloaked. None: unknown.
    cloaked: Option<u32>,
    style: u32,
    ex_style: u32,
    class_name: String,
}

/// All top-level windows in window order from top to bottom.
/// Only position, state, style, and class name are read.
fn all_windows() -> Vec<RawWindow> {
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only uses the vector pointer during this call.
    unsafe {
        let _ = EnumWindows(
            Some(collect_window),
            LPARAM(&mut handles as *mut Vec<HWND> as isize),
        );
    }

    handles.into_iter().filter_map(raw_window).collect()
}

/// Read the data of one top-level window. None if the window is gone or has
/// no area.
fn raw_window(hwnd: HWND) -> Option<RawWindow> {
    // SAFETY: all calls only read data of a window handle. If the window
    // was closed in the meantime, the calls fail and the window is skipped.
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_err() || r.right <= r.left || r.bottom <= r.top {
            return None;
        }
        let mut cloaked = 0u32;
        let cloak_known = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut c_void,
            size_of::<u32>() as u32,
        )
        .is_ok();
        let mut class_buffer = [0u16; 128];
        let length = GetClassNameW(hwnd, &mut class_buffer).max(0) as usize;
        Some(RawWindow {
            hwnd: hwnd.0 as isize,
            rect: Rect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
            visible: IsWindowVisible(hwnd).as_bool(),
            iconic: IsIconic(hwnd).as_bool(),
            cloaked: cloak_known.then_some(cloaked),
            style: GetWindowLongW(hwnd, GWL_STYLE) as u32,
            ex_style: GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
            class_name: String::from_utf16_lossy(&class_buffer[..length.min(128)]),
        })
    }
}

/// Diagnostic text (build M2d): the window that has the keyboard focus, with
/// its rectangle and state.
pub fn foreground_report() -> String {
    // SAFETY: no arguments. The result can be a null handle.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return "foreground: none".to_string();
    }
    match raw_window(hwnd) {
        None => "foreground: (no area)".to_string(),
        Some(w) => format!(
            "foreground: [{} ({},{})-({},{}) visible={} minimized={} cloak={:?} style={:08X} exstyle={:08X}]",
            w.class_name,
            w.rect.left,
            w.rect.top,
            w.rect.right,
            w.rect.bottom,
            w.visible,
            w.iconic,
            w.cloaked,
            w.style,
            w.ex_style
        ),
    }
}

/// Reason why a window is not used by the full-screen check, or None if it is used.
fn skip_reason(w: &RawWindow) -> Option<&'static str> {
    if !w.visible {
        Some("not visible")
    } else if w.iconic {
        Some("minimized")
    } else if w.ex_style & WS_EX_TRANSPARENT.0 != 0 {
        // Click-through overlay windows are not applications.
        Some("click-through")
    } else if w.cloaked.is_some_and(|c| c != 0) {
        // "Cloaked" windows exist but Windows does not show them.
        Some("cloaked")
    } else if w.class_name.starts_with("SideClock.") {
        Some("own window")
    } else {
        None
    }
}

/// Visible top-level windows of other programs, in window order from top to
/// bottom. Only position, style, and class name are read.
pub fn visible_windows() -> Vec<WindowInfo> {
    all_windows()
        .into_iter()
        .filter(|w| skip_reason(w).is_none())
        .map(|w| WindowInfo {
            rect: w.rect,
            has_caption: w.style & WS_CAPTION.0 == WS_CAPTION.0,
            class_name: w.class_name,
            style: w.style,
            ex_style: w.ex_style,
            hwnd: w.hwnd,
        })
        .collect()
}

/// Diagnostic text (build M2c): the windows that the full-screen check does
/// not use, from the top of the window order down to the first used window
/// that contains the point. Hidden windows are listed by class name only.
pub fn skipped_windows_report(point: (i32, i32)) -> String {
    let mut shown = Vec::new();
    let mut hidden = Vec::new();
    for w in all_windows() {
        let inside = point.0 >= w.rect.left
            && point.0 < w.rect.right
            && point.1 >= w.rect.top
            && point.1 < w.rect.bottom;
        if !inside {
            continue;
        }
        match skip_reason(&w) {
            None => break,
            Some("not visible") => {
                if hidden.len() < 12 && !hidden.contains(&w.class_name) {
                    hidden.push(w.class_name);
                }
            }
            Some(reason) if shown.len() < 6 => shown.push(format!(
                "[{} ({},{})-({},{}) {} cloak={:?} style={:08X} exstyle={:08X}]",
                w.class_name,
                w.rect.left,
                w.rect.top,
                w.rect.right,
                w.rect.bottom,
                reason,
                w.cloaked,
                w.style,
                w.ex_style
            )),
            Some(_) => {}
        }
    }
    format!(
        "skipped: {}; not visible: {}",
        if shown.is_empty() {
            "none".to_string()
        } else {
            shown.join(" ")
        },
        if hidden.is_empty() {
            "none".to_string()
        } else {
            hidden.join(", ")
        }
    )
}

// ---------------------------------------------------------------------------
// Simple dialogs
// ---------------------------------------------------------------------------

/// Show an information window and wait until the user closes it.
pub fn message_box(title: &str, text: &str) {
    let title = HSTRING::from(title);
    let text = HSTRING::from(text);
    // SAFETY: both strings are valid, null-terminated UTF-16 strings that
    // live until the call returns. No owner window is given.
    unsafe {
        let _ = MessageBoxW(
            None,
            &text,
            &title,
            MB_OK | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

/// Ask a yes/no question. Returns true for yes.
pub fn ask_yes_no(title: &str, text: &str) -> bool {
    let title = HSTRING::from(title);
    let text = HSTRING::from(text);
    // SAFETY: see `message_box`.
    let answer = unsafe {
        MessageBoxW(
            None,
            &text,
            &title,
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    answer == IDYES
}

/// Yes/No question with a warning sign. "No" is the default button.
pub fn ask_warning(title: &str, text: &str) -> bool {
    let title = HSTRING::from(title);
    let text = HSTRING::from(text);
    // SAFETY: see `message_box`.
    let answer = unsafe {
        MessageBoxW(
            None,
            &text,
            &title,
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST,
        )
    };
    answer == IDYES
}

/// One line of the right-click menu.
pub struct MenuItem {
    /// Identifier that `show_menu` returns. Must not be 0.
    pub id: usize,
    pub label: String,
    pub checked: bool,
    pub enabled: bool,
    pub separator: bool,
}

/// Show the menu at the pointer position. Returns the selected identifier.
pub fn show_menu(items: &[MenuItem]) -> Option<usize> {
    let owner = controller()?;
    // SAFETY: the menu handle is valid from creation to `DestroyMenu`. All
    // strings live until the call that uses them returns.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for item in items {
            if item.separator {
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                continue;
            }
            let mut flags = MF_STRING;
            if item.checked {
                flags |= MF_CHECKED;
            }
            if !item.enabled {
                flags |= MF_GRAYED;
            }
            let label = HSTRING::from(item.label.as_str());
            let _ = AppendMenuW(menu, flags, item.id, &label);
        }
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // Necessary so that the menu closes when the user clicks outside it.
        let _ = SetForegroundWindow(owner);
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
            point.x,
            point.y,
            None,
            owner,
            None,
        );
        let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        if choice.0 > 0 {
            Some(choice.0 as usize)
        } else {
            None
        }
    }
}

// ---------------------------------------------------------------------------
// Time
// ---------------------------------------------------------------------------

/// The local time at one moment. Time and date text are made from the same
/// moment, so the two lines always agree (also at midnight).
pub struct LocalTime(SYSTEMTIME);

impl LocalTime {
    pub fn second(&self) -> u16 {
        self.0.wSecond
    }
    pub fn millisecond(&self) -> u16 {
        self.0.wMilliseconds
    }
    pub fn year(&self) -> i32 {
        i32::from(self.0.wYear)
    }
    pub fn month(&self) -> u32 {
        u32::from(self.0.wMonth)
    }
    pub fn day(&self) -> u32 {
        u32::from(self.0.wDay)
    }
}

/// The current local time.
pub fn local_now() -> LocalTime {
    // SAFETY: no arguments.
    LocalTime(unsafe { GetLocalTime() })
}

fn wide_pattern(pattern: &str) -> Vec<u16> {
    pattern.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Time text. `pattern` None: the Windows regional format, with or without
/// seconds. `pattern` Some: a custom Windows pattern (seconds come from the
/// pattern). None if Windows cannot use the pattern.
pub fn format_time(now: &LocalTime, pattern: Option<&str>, seconds: bool) -> Option<String> {
    let mut buffer = [0u16; 256];
    let wide = pattern.map(wide_pattern);
    let format = wide.as_ref().map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
    let flags = if pattern.is_none() && !seconds {
        TIME_NOSECONDS
    } else {
        TIME_FORMAT_FLAGS(0)
    };
    // SAFETY: null locale = user default. `format` is null or points to a
    // null-terminated string that lives until the call returns.
    let count = unsafe {
        GetTimeFormatEx(
            PCWSTR::null(),
            flags,
            Some(&now.0 as *const SYSTEMTIME),
            format,
            Some(&mut buffer),
        )
    };
    (count > 1).then(|| String::from_utf16_lossy(&buffer[..(count as usize - 1)]))
}

/// Date text. `pattern` None: the Windows short date format. `pattern` Some:
/// a custom Windows pattern. None if Windows cannot use the pattern.
pub fn format_date(now: &LocalTime, pattern: Option<&str>) -> Option<String> {
    let mut buffer = [0u16; 256];
    let wide = pattern.map(wide_pattern);
    let format = wide.as_ref().map_or(PCWSTR::null(), |w| PCWSTR(w.as_ptr()));
    // A flag and a custom pattern cannot be given together.
    let flags = if pattern.is_none() {
        DATE_SHORTDATE
    } else {
        ENUM_DATE_FORMATS_FLAGS(0)
    };
    // SAFETY: null locale = user default, null calendar = default calendar.
    // `format` is null or points to a null-terminated string that lives
    // until the call returns.
    let count = unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            flags,
            Some(&now.0 as *const SYSTEMTIME),
            format,
            Some(&mut buffer),
            PCWSTR::null(),
        )
    };
    (count > 1).then(|| String::from_utf16_lossy(&buffer[..(count as usize - 1)]))
}

/// One number value of the user's regional settings, or None.
fn locale_number(kind: u32) -> Option<u32> {
    let mut buffer = [0u16; 8];
    // SAFETY: null locale name = user default locale (with the user's own
    // changes in Settings). The buffer is a valid slice.
    let count = unsafe { GetLocaleInfoEx(PCWSTR::null(), kind, Some(&mut buffer)) };
    if count < 2 {
        return None;
    }
    String::from_utf16_lossy(&buffer[..(count as usize - 1)])
        .trim()
        .parse()
        .ok()
}

/// The week rule of the Windows regional settings: first day of the week
/// and which week is week 1. Read at each use, so a change in Settings is
/// used at the next tick.
pub fn week_rule() -> crate::timefmt::WeekRule {
    crate::timefmt::WeekRule::from_locale(
        locale_number(LOCALE_IFIRSTDAYOFWEEK).unwrap_or(6),
        locale_number(LOCALE_IFIRSTWEEKOFYEAR).unwrap_or(0),
    )
}

/// Local date and time for the log file.
pub fn timestamp() -> String {
    // SAFETY: no arguments.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

// ---------------------------------------------------------------------------
// Monitors
// ---------------------------------------------------------------------------

fn wide_to_string(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    // SAFETY: `data` is the pointer to the vector that `raw_monitors` passes.
    // The vector lives until `EnumDisplayMonitors` returns.
    let list = unsafe { &mut *(data.0 as *mut Vec<HMONITOR>) };
    list.push(monitor);
    BOOL(1)
}

/// Positions and scaling values of all monitors of the desktop.
pub fn raw_monitors() -> Vec<RawMonitor> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only uses the vector pointer during this call.
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&mut handles as *mut Vec<HMONITOR> as isize),
        );
    }

    let mut list = Vec::new();
    for handle in handles {
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: `info` is a MONITORINFOEXW and its size field says so.
        let ok = unsafe {
            GetMonitorInfoW(handle, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO)
        };
        if !ok.as_bool() {
            continue;
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        // SAFETY: valid monitor handle and pointers to local values.
        let _ = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        let r = info.monitorInfo.rcMonitor;
        list.push(RawMonitor {
            gdi_name: wide_to_string(&info.szDevice),
            rect: Rect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
            dpi: dpi_x,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        });
    }
    list
}

/// Hardware data of all active display outputs.
pub fn display_targets() -> Vec<DisplayTarget> {
    let mut result = Vec::new();
    // The configuration can change between the two calls. Try a few times.
    for _ in 0..3 {
        let mut path_count = 0u32;
        let mut mode_count = 0u32;
        // SAFETY: pointers to local values.
        let status = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if status != ERROR_SUCCESS {
            return result;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        // SAFETY: the buffers have the sizes given in the count values.
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if status != ERROR_SUCCESS {
            continue;
        }
        paths.truncate(path_count as usize);

        for path in &paths {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = path.sourceInfo.adapterId;
            source.header.id = path.sourceInfo.id;
            // SAFETY: the header gives the correct type and size of the structure.
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
                continue;
            }

            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME;
            target.header.size = size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32;
            target.header.adapterId = path.targetInfo.adapterId;
            target.header.id = path.targetInfo.id;
            // SAFETY: the header gives the correct type and size of the structure.
            if unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0 {
                continue;
            }

            result.push(DisplayTarget {
                gdi_name: wide_to_string(&source.viewGdiDeviceName),
                device_path: wide_to_string(&target.monitorDevicePath),
                friendly_name: wide_to_string(&target.monitorFriendlyDeviceName),
            });
        }
        return result;
    }
    result
}

// ---------------------------------------------------------------------------
// Clock windows
// ---------------------------------------------------------------------------

/// Space between the text and the edge of the clock window, in units of 1/96 inch.
const PADDING_X: i32 = 10;
const PADDING_Y: i32 = 4;

/// A point that is always inside the clock window of the given monitor.
/// Used to find the window that is below the clock.
pub fn clock_point(monitor: Rect, dpi: u32, settings: &ClockSettings) -> (i32, i32) {
    geometry::anchor_point(
        monitor,
        settings.vertical,
        settings.horizontal,
        geometry::scale(settings.offset_x, dpi),
        geometry::scale(settings.offset_y, dpi),
        geometry::scale(PADDING_Y, dpi),
    )
}

/// One clock window. The window is destroyed when this value is dropped.
pub struct ClockWindow {
    hwnd: isize,
    /// Desktop-only clock: not "always on top", kept directly above the
    /// desktop in the window order, so that all windows cover it (FR-11a).
    desktop_only: bool,
}

impl ClockWindow {
    /// Create a hidden clock window. It shows after the first `draw`.
    pub fn create(desktop_only: bool) -> Result<ClockWindow, String> {
        // Layered: transparent pixels. Topmost: above normal windows (not for
        // a desktop-only clock). Tool window: no taskbar button and not in
        // Alt+Tab. No activate: never takes the keyboard focus.
        let mut ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if !desktop_only {
            ex_style |= WS_EX_TOPMOST;
        }
        // SAFETY: valid class name and styles. No parent window.
        let hwnd = unsafe {
            let module = GetModuleHandleW(PCWSTR::null()).map_err(|e| e.to_string())?;
            let instance: HINSTANCE = module.into();
            CreateWindowExW(
                ex_style,
                CLOCK_CLASS,
                w!("SideClock clock"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
            .map_err(|e| e.to_string())?
        };
        Ok(ClockWindow {
            hwnd: hwnd.0 as isize,
            desktop_only,
        })
    }

    /// Put a desktop-only clock directly in front of the desktop in the
    /// window order: behind all other windows. Nothing changes if the clock
    /// is already in that place. Called after each draw and at each
    /// full-screen check (one time each second), so that the clock returns
    /// after "Show desktop" (Win+D) or a click on the desktop.
    /// Returns a short text for the log if the clock had to be moved.
    pub fn place_above_desktop(&self) -> Option<String> {
        if self.desktop_only {
            place_above_desktop(hwnd_from(self.hwnd))
        } else {
            None
        }
    }

    /// Put the clock directly in front of the given "always on top" window,
    /// so that the window does not cover the clock. Windows that are already
    /// in front of that window (for example a taskbar in view) stay in front
    /// of the clock. Nothing changes if the clock is already in that place.
    /// Only for "always on top" target windows: the clock must stay an
    /// "always on top" window.
    pub fn place_above(&self, target: isize) {
        let clock = hwnd_from(self.hwnd);
        // SAFETY: only reads the window order. A closed window gives an error.
        let previous = unsafe { GetWindow(hwnd_from(target), GW_HWNDPREV) };
        let insert_after = match previous {
            Ok(h) if h == clock => return,
            Ok(h) if !h.0.is_null() => h,
            // No window in front of the target: put the clock at the top.
            _ => HWND_TOPMOST,
        };
        // SAFETY: valid window handles. Position and size do not change.
        let _ = unsafe {
            SetWindowPos(
                clock,
                Some(insert_after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }

    /// Window handle, to find the clock after a move with the mouse.
    pub fn handle(&self) -> isize {
        self.hwnd
    }

    /// Current window rectangle on the screen.
    pub fn rect(&self) -> Option<Rect> {
        window_rect(hwnd_from(self.hwnd))
    }

    /// Let mouse clicks go through the clock to the window below it, or not
    /// (build P1). Nothing changes if the window already has that state.
    pub fn set_click_through(&self, on: bool) {
        let hwnd = hwnd_from(self.hwnd);
        // SAFETY: valid window handle; only the extended style changes.
        unsafe {
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let new = if on {
                style | WS_EX_TRANSPARENT.0
            } else {
                style & !WS_EX_TRANSPARENT.0
            };
            if new != style {
                SetWindowLongW(hwnd, GWL_EXSTYLE, new as i32);
            }
        }
    }

    /// Hide the window.
    pub fn hide(&self) {
        // SAFETY: valid window handle.
        let _ = unsafe { ShowWindow(hwnd_from(self.hwnd), SW_HIDE) };
    }

    /// Draw the text and put the window at the selected position on the
    /// given monitor rectangle. Returns the window rectangle.
    pub fn draw(
        &self,
        text: &str,
        monitor: Rect,
        dpi: u32,
        settings: &ClockSettings,
    ) -> Result<Rect, String> {
        let hwnd = hwnd_from(self.hwnd);
        // One line of text for each line of the clock (time, then date).
        // Each line is split into digits and other text, so that each digit
        // can get a cell of the same width.
        let lines: Vec<Vec<(geometry::Piece, Vec<u16>)>> = text
            .lines()
            .filter(|line| !line.is_empty())
            .map(|line| {
                geometry::split_digits(line)
                    .into_iter()
                    .map(|piece| {
                        let wide = match &piece {
                            geometry::Piece::Digit(c) => c.to_string().encode_utf16().collect(),
                            geometry::Piece::Text(t) => t.encode_utf16().collect(),
                        };
                        (piece, wide)
                    })
                    .collect()
            })
            .collect();
        if lines.is_empty() {
            return Err("empty text".into());
        }
        let font_height = -geometry::points_to_pixels(settings.font_size, dpi);
        let face = HSTRING::from(settings.font.as_str());
        let pad_x = geometry::scale(PADDING_X, dpi);
        let pad_y = geometry::scale(PADDING_Y, dpi);
        let offset_x = geometry::scale(settings.offset_x, dpi);
        let offset_y = geometry::scale(settings.offset_y, dpi);

        // SAFETY: every GDI object that is created here is released before
        // the block ends. The pixel slice is only used while the bitmap exists.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.0.is_null() {
                return Err("cannot create drawing context".into());
            }
            let font = CreateFontW(
                font_height,
                0,
                0,
                0,
                // The weight is part of the font name (for example "Segoe UI Semibold").
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                // Grayscale smoothing. Colored (ClearType) smoothing is not
                // correct on a transparent window.
                ANTIALIASED_QUALITY,
                0,
                &face,
            );
            let old_font = SelectObject(dc, HGDIOBJ::from(font));

            let measure = |wide: &[u16]| {
                let mut size = SIZE::default();
                let _ = GetTextExtentPoint32W(dc, wide, &mut size);
                (size.cx, size.cy)
            };
            // Width of the widest digit of this font: the cell of each digit.
            let digit_cell = ('0'..='9')
                .map(|c| measure(&c.to_string().encode_utf16().collect::<Vec<u16>>()).0)
                .max()
                .unwrap_or(0);
            // For each line: (width, height) and the x position of each piece.
            let mut sizes: Vec<(i32, i32)> = Vec::with_capacity(lines.len());
            let mut piece_x: Vec<Vec<i32>> = Vec::with_capacity(lines.len());
            for line in &lines {
                let measured: Vec<(i32, i32)> =
                    line.iter().map(|(_, wide)| measure(wide)).collect();
                let pieces: Vec<geometry::Piece> = line.iter().map(|(p, _)| p.clone()).collect();
                let widths: Vec<i32> = measured.iter().map(|m| m.0).collect();
                let (line_width, xs) = geometry::piece_layout(&pieces, &widths, digit_cell);
                let line_height = measured.iter().map(|m| m.1).max().unwrap_or(0);
                sizes.push((line_width, line_height));
                piece_x.push(xs);
            }
            let (width, height, positions) =
                geometry::layout_lines(&sizes, pad_x, pad_y, settings.text_align);

            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    // Negative height: the first pixel row is the top row.
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);

            let result = match bitmap {
                Ok(bitmap) if !bits.is_null() => {
                    let old_bitmap = SelectObject(dc, HGDIOBJ::from(bitmap));

                    // White text on the black (all zero) bitmap.
                    SetBkMode(dc, TRANSPARENT);
                    SetTextColor(dc, COLORREF(0x00FF_FFFF));
                    for ((line, xs), &(line_x, line_y)) in
                        lines.iter().zip(&piece_x).zip(&positions)
                    {
                        for ((_, wide), x) in line.iter().zip(xs) {
                            let _ = TextOutW(dc, line_x + x, line_y, wide);
                        }
                    }
                    let _ = GdiFlush();

                    let pixels = std::slice::from_raw_parts_mut(
                        bits as *mut u32,
                        (width as usize) * (height as usize),
                    );
                    let text = settings.text_color;
                    let text = (text.0, text.1, text.2);
                    let background = settings.background_color;
                    let background = (background.0, background.1, background.2);
                    match settings.background_style {
                        BackgroundStyle::Box => render::compose_text(
                            pixels,
                            text,
                            background,
                            settings.background_alpha(),
                        ),
                        // The outline fits in the padding (3 px is less than
                        // PADDING_Y at each scaling).
                        BackgroundStyle::Outline => render::compose_outline(
                            pixels,
                            width as usize,
                            text,
                            background,
                            settings.background_alpha(),
                            geometry::scale(OUTLINE_WIDTH, dpi).max(1) as u32,
                        ),
                        BackgroundStyle::None => render::compose_text(pixels, text, background, 0),
                    }

                    let (x, y) = geometry::place(
                        monitor,
                        width,
                        height,
                        settings.vertical,
                        settings.horizontal,
                        offset_x,
                        offset_y,
                    );
                    // While the user moves this clock with the mouse, the
                    // draw keeps the current position.
                    let dragged = DRAG_HWND.load(Ordering::Relaxed) == self.hwnd;
                    let (x, y) = if dragged {
                        window_rect(hwnd).map_or((x, y), |r| (r.left, r.top))
                    } else {
                        (x, y)
                    };
                    let position = POINT { x, y };
                    let window_size = SIZE {
                        cx: width,
                        cy: height,
                    };
                    let source = POINT { x: 0, y: 0 };
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    let updated = UpdateLayeredWindow(
                        hwnd,
                        None,
                        (!dragged).then_some(&position as *const POINT),
                        Some(&window_size),
                        Some(dc),
                        Some(&source),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    );

                    SelectObject(dc, old_bitmap);
                    let _ = DeleteObject(HGDIOBJ::from(bitmap));

                    match updated {
                        Ok(()) => {
                            if !IsWindowVisible(hwnd).as_bool() {
                                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                            }
                            // The clock is never raised to the top here. A
                            // raise would put it above the taskbar.
                            if self.desktop_only {
                                let _ = place_above_desktop(hwnd);
                            } else {
                                place_below_taskbar(hwnd, monitor);
                            }
                            Ok(Rect {
                                left: x,
                                top: y,
                                right: x + width,
                                bottom: y + height,
                            })
                        }
                        Err(e) => Err(format!("cannot update window: {e}")),
                    }
                }
                Ok(bitmap) => {
                    let _ = DeleteObject(HGDIOBJ::from(bitmap));
                    Err("bitmap has no pixel memory".into())
                }
                Err(e) => Err(format!("cannot create bitmap: {e}")),
            };

            SelectObject(dc, old_font);
            let _ = DeleteObject(HGDIOBJ::from(font));
            let _ = DeleteDC(dc);
            result
        }
    }
}

/// Window class names of the Windows taskbar: main monitor and other monitors.
/// These names are the same in all Windows 10 and Windows 11 versions. The
/// program only reads the position of these windows. If the names change in
/// a future Windows version, no taskbar is found and the window order of the
/// clock is not changed.
const TASKBAR_CLASSES: [PCWSTR; 2] = [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")];

/// Find the taskbar window on the given monitor.
fn taskbar_on_monitor(monitor: Rect) -> Option<HWND> {
    for class in TASKBAR_CLASSES {
        let mut previous: Option<HWND> = None;
        // A limit, so that an unexpected window list cannot cause an endless loop.
        for _ in 0..32 {
            // SAFETY: valid class name. `previous` is a window from this same search.
            let found = unsafe { FindWindowExW(None, previous, class, PCWSTR::null()) };
            let Ok(hwnd) = found else { break };
            if hwnd.0.is_null() {
                break;
            }
            let mut r = RECT::default();
            // SAFETY: valid window handle and pointer to a local structure.
            if unsafe { GetWindowRect(hwnd, &mut r) }.is_ok() {
                // A taskbar at the bottom edge has the full monitor width. Its
                // top edge is inside the monitor, also when it is hidden
                // (then only a thin line of it is on the monitor).
                let same_width = r.left == monitor.left && r.right == monitor.right;
                let top_inside = r.top >= monitor.top && r.top < monitor.bottom;
                if same_width && top_inside {
                    return Some(hwnd);
                }
            }
            previous = Some(hwnd);
        }
    }
    None
}

/// Put the clock directly below the taskbar of its monitor in the window
/// order. The taskbar then covers the clock when the taskbar is in view.
fn place_below_taskbar(clock: HWND, monitor: Rect) {
    if let Some(taskbar) = taskbar_on_monitor(monitor) {
        // SAFETY: both handles are valid windows. Position and size do not change.
        let _ = unsafe {
            SetWindowPos(
                clock,
                Some(taskbar),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
    }
}

/// Window class names of the desktop. The desktop icons are in a
/// `SHELLDLL_DefView` window inside `Progman` or inside a `WorkerW` window
/// (this changes with the Windows version and the wallpaper slideshow).
const DESKTOP_CLASS: PCWSTR = w!("Progman");
const DESKTOP_WORKER_CLASS: PCWSTR = w!("WorkerW");
const DESKTOP_ICONS_CLASS: PCWSTR = w!("SHELLDLL_DefView");

/// The top-level window that holds the desktop icons. None if Windows
/// Explorer does not run.
fn desktop_window() -> Option<HWND> {
    let has_icons = |hwnd: HWND| {
        // SAFETY: valid class name; `hwnd` is a window from a search.
        unsafe { FindWindowExW(Some(hwnd), None, DESKTOP_ICONS_CLASS, PCWSTR::null()) }
            .is_ok_and(|h| !h.0.is_null())
    };
    // SAFETY: valid class name.
    let progman = unsafe { FindWindowW(DESKTOP_CLASS, PCWSTR::null()) }
        .ok()
        .filter(|h| !h.0.is_null());
    if let Some(p) = progman
        && has_icons(p)
    {
        return Some(p);
    }
    let mut previous: Option<HWND> = None;
    // A limit, so that an unexpected window list cannot cause an endless loop.
    for _ in 0..64 {
        // SAFETY: valid class name. `previous` is a window from this same search.
        let found = unsafe { FindWindowExW(None, previous, DESKTOP_WORKER_CLASS, PCWSTR::null()) };
        let Ok(hwnd) = found else { break };
        if hwnd.0.is_null() {
            break;
        }
        if has_icons(hwnd) {
            return Some(hwnd);
        }
        previous = Some(hwnd);
    }
    progman
}

fn is_topmost(hwnd: HWND) -> bool {
    // SAFETY: only reads a window style. A closed window gives 0.
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    ex_style & WS_EX_TOPMOST.0 != 0
}

fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 64];
    // SAFETY: valid buffer. A closed window gives 0 characters.
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
    wide_to_string(&buffer[..length])
}

/// True for the windows of the desktop layer: `Progman` and `WorkerW`.
fn is_desktop_layer(hwnd: HWND) -> bool {
    matches!(class_name(hwnd).as_str(), "Progman" | "WorkerW")
}

/// Put the clock directly in front of the desktop layer in the window
/// order (method A, FR-11a). The desktop layer is the window with the
/// desktop icons and the visible `Progman` / `WorkerW` windows directly in
/// front of it (for example a wallpaper window that Windows puts in front
/// after a click on the desktop). The clock never becomes "always on top".
/// Returns a short text for the log if the clock had to be moved.
fn place_above_desktop(clock: HWND) -> Option<String> {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    let Some(desktop) = desktop_window() else {
        // No desktop window (Explorer does not run): behind all windows.
        // SAFETY: valid window handle.
        let _ = unsafe { SetWindowPos(clock, Some(HWND_BOTTOM), 0, 0, 0, 0, flags) };
        return None;
    };
    // Walk from the desktop window to the front. `anchor` is the front-most
    // visible window of the desktop layer. Invisible windows are passed.
    let mut anchor = desktop;
    let mut current = desktop;
    let mut in_front: Option<HWND> = None;
    // A limit, so that an unexpected window list cannot cause an endless loop.
    for _ in 0..64 {
        // SAFETY: only reads the window order.
        let Ok(h) = (unsafe { GetWindow(current, GW_HWNDPREV) }) else {
            break;
        };
        if h.0.is_null() {
            break;
        }
        if h == clock {
            // The clock is in front of the desktop layer, with only
            // invisible windows between. Nothing to do.
            return None;
        }
        // SAFETY: valid window handle.
        let visible = unsafe { IsWindowVisible(h) }.as_bool();
        if visible && is_desktop_layer(h) {
            anchor = h;
        } else if visible {
            in_front = Some(h);
            break;
        }
        current = h;
    }
    // The clock goes behind the window directly in front of the anchor, so
    // directly in front of the anchor. Never after an "always on top"
    // window: the clock would become "always on top" too. Then the desktop
    // layer is in front of all normal windows (for example after "Show
    // desktop"), and the clock goes to the front of the normal windows.
    // SAFETY: only reads the window order.
    let insert_after = match unsafe { GetWindow(anchor, GW_HWNDPREV) } {
        Ok(h) if !h.0.is_null() && h != clock && !is_topmost(h) => h,
        _ => HWND_TOP,
    };
    // SAFETY: valid window handles. Position and size do not change.
    let _ = unsafe { SetWindowPos(clock, Some(insert_after), 0, 0, 0, 0, flags) };
    if is_topmost(clock) {
        // Safety net: a desktop-only clock must not stay "always on top".
        // SAFETY: valid window handle.
        let _ = unsafe { SetWindowPos(clock, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags) };
    }
    let layer = if anchor == desktop {
        String::new()
    } else {
        format!(" (in front of {})", class_name(desktop))
    };
    Some(format!(
        "put in front of {}{layer}; first visible window in front was {}",
        class_name(anchor),
        in_front.map_or_else(|| "none".to_string(), class_name)
    ))
}

/// Open a web address in the default browser (links in the settings
/// window). Only `https://` addresses are opened.
pub fn open_url(url: &str) {
    if !url.starts_with("https://") {
        return;
    }
    // SAFETY: valid strings that live until the call returns. No window.
    let _ = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(url),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
}

impl Drop for ClockWindow {
    fn drop(&mut self) {
        // SAFETY: the handle was created by `create` on this thread.
        let _ = unsafe { DestroyWindow(hwnd_from(self.hwnd)) };
    }
}

// ---------------------------------------------------------------------------
// One running program, start at sign-in, health (build M5)
// ---------------------------------------------------------------------------

/// Name of the lock that only one clock program of this user can hold.
const INSTANCE_MUTEX: PCWSTR = w!("Local\\SideClock.Running");

/// Handle of the lock. Held until the program ends; Windows then releases it.
static INSTANCE: AtomicIsize = AtomicIsize::new(0);

/// Result of `acquire_instance`.
pub enum InstanceLock {
    /// This program is the one running clock program.
    Acquired {
        /// The program that held the lock before ended without "Exit"
        /// (error or restart).
        previous_ended_without_exit: bool,
    },
    /// Another clock program holds the lock.
    Busy,
}

/// Take the lock of the one running clock program. Waits up to `wait_ms`
/// (after a self-restart the old program can still be ending).
pub fn acquire_instance(wait_ms: u32) -> Result<InstanceLock, String> {
    let mut handle = INSTANCE.load(Ordering::Relaxed);
    if handle == 0 {
        // SAFETY: valid name; no security attributes. The handle is kept.
        let created = unsafe { CreateMutexW(None, false, INSTANCE_MUTEX) }
            .map_err(|e| format!("cannot create the program lock: {e}"))?;
        handle = created.0 as isize;
        INSTANCE.store(handle, Ordering::Relaxed);
    }
    // SAFETY: valid handle from CreateMutexW.
    let result = unsafe { WaitForSingleObject(HANDLE(handle as *mut c_void), wait_ms) };
    Ok(if result == WAIT_OBJECT_0 {
        InstanceLock::Acquired {
            previous_ended_without_exit: false,
        }
    } else if result == WAIT_ABANDONED {
        InstanceLock::Acquired {
            previous_ended_without_exit: true,
        }
    } else {
        InstanceLock::Busy
    })
}

/// Full path of this program file.
pub fn exe_text() -> String {
    std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default()
}

fn running_controller() -> Option<HWND> {
    // SAFETY: valid class name, no window name.
    unsafe { FindWindowW(CONTROLLER_CLASS, PCWSTR::null()) }
        .ok()
        .filter(|h| !h.0.is_null())
}

/// Title of the controller window of the running clock program, if one runs.
pub fn running_controller_title() -> Option<String> {
    let hwnd = running_controller()?;
    let mut buffer = [0u16; 1024];
    // SAFETY: valid window handle and buffer.
    let length = unsafe { GetWindowTextW(hwnd, &mut buffer) }.max(0) as usize;
    Some(wide_to_string(&buffer[..length]))
}

/// Ask the running clock program to open its settings window.
pub fn open_settings_in_running() -> bool {
    running_controller().is_some_and(|hwnd| {
        // SAFETY: posting a message with no pointers is safe.
        unsafe { PostMessageW(Some(hwnd), WM_APP_OPEN_SETTINGS, WPARAM(0), LPARAM(0)) }.is_ok()
    })
}

/// Ask the running clock program to start the initial setup.
pub fn start_initial_setup_in_running() -> bool {
    running_controller().is_some_and(|hwnd| {
        // SAFETY: posting a message with no pointers is safe.
        unsafe { PostMessageW(Some(hwnd), WM_APP_SELECT, WPARAM(0), LPARAM(0)) }.is_ok()
    })
}

/// Ask the running clock program to end (same as "Exit"). Works also with
/// builds before M5. Returns true when it ended within `wait_ms`.
pub fn close_running(wait_ms: u32) -> bool {
    let Some(hwnd) = running_controller() else {
        return true;
    };
    // SAFETY: posting a message with no pointers is safe.
    let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    let steps = wait_ms / 100;
    for _ in 0..steps {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if running_controller().is_none() {
            return true;
        }
    }
    false
}

/// Wait up to `wait_ms` for the controller window of a program that is
/// still starting. Returns its title.
pub fn wait_running_controller_title(wait_ms: u32) -> Option<String> {
    for _ in 0..wait_ms / 100 {
        if let Some(title) = running_controller_title() {
            return Some(title);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    running_controller_title()
}

/// Start the hourly `Event::Health`.
pub fn start_health_timer() {
    if let Some(hwnd) = controller() {
        // SAFETY: valid window handle, no callback function.
        unsafe { SetTimer(Some(hwnd), TIMER_HEALTH, HEALTH_MS, None) };
    }
}

/// Memory and handle counts of this program.
pub fn health() -> crate::instance::Health {
    // SAFETY: the pseudo handle of this process; pointers to local values.
    unsafe {
        let process = GetCurrentProcess();
        let mut memory = PROCESS_MEMORY_COUNTERS {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
            ..Default::default()
        };
        let size = memory.cb;
        let _ = GetProcessMemoryInfo(process, &mut memory, size);
        let mut handles = 0u32;
        let _ = GetProcessHandleCount(process, &mut handles);
        crate::instance::Health {
            working_set: memory.WorkingSetSize as u64,
            private: memory.PagefileUsage as u64,
            gdi_objects: GetGuiResources(process, GR_GDIOBJECTS),
            user_objects: GetGuiResources(process, GR_USEROBJECTS),
            handles,
        }
    }
}

/// Registry key of the programs that start at sign-in (this user only).
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Task Manager "Startup apps" on/off values.
const APPROVED_KEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const RUN_VALUE: PCWSTR = w!("SideClock");

/// Text of the "Run" entry of SideClock, if it exists.
fn run_value() -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: valid key and value names; buffer and size are local values.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_VALUE,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr() as *mut c_void),
            Some(&mut bytes as *mut u32),
        )
    };
    (result == ERROR_SUCCESS).then(|| {
        let chars = (bytes as usize / 2).min(buffer.len());
        wide_to_string(&buffer[..chars])
            .trim_end_matches('\0')
            .to_string()
    })
}

fn turned_off_in_task_manager() -> bool {
    let mut data = [0u8; 16];
    let mut bytes = data.len() as u32;
    // SAFETY: valid key and value names; buffer and size are local values.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED_KEY,
            RUN_VALUE,
            RRF_RT_REG_BINARY,
            None,
            Some(data.as_mut_ptr() as *mut c_void),
            Some(&mut bytes as *mut u32),
        )
    };
    result == ERROR_SUCCESS
        && crate::instance::turned_off_in_task_manager(&data[..(bytes as usize).min(data.len())])
}

/// Current state of the start at sign-in (FR-28).
pub fn start_at_sign_in() -> crate::instance::StartAtSignIn {
    use crate::instance::StartAtSignIn;
    if run_value().is_none() {
        StartAtSignIn::Off
    } else if turned_off_in_task_manager() {
        StartAtSignIn::OffInTaskManager
    } else {
        StartAtSignIn::On
    }
}

fn write_run_value() -> Result<(), String> {
    let command = crate::instance::run_command(&exe_text());
    let wide: Vec<u16> = command.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: valid key and value names; the data lives until the call returns.
    let result = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            RUN_VALUE,
            REG_SZ.0,
            Some(wide.as_ptr() as *const c_void),
            (wide.len() * 2) as u32,
        )
    };
    if result == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!(
            "cannot write the sign-in entry (error {})",
            result.0
        ))
    }
}

/// Turn the start at sign-in on or off. On also clears a Task Manager "off",
/// because the user asked for it here.
pub fn set_start_at_sign_in(on: bool) -> Result<(), String> {
    if on {
        write_run_value()?;
        // SAFETY: valid key and value names. A missing value is no problem.
        let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED_KEY, RUN_VALUE) };
        Ok(())
    } else {
        // SAFETY: valid key and value names.
        let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) };
        if result == ERROR_SUCCESS || result == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!(
                "cannot remove the sign-in entry (error {})",
                result.0
            ))
        }
    }
}

/// If the start at sign-in is set up for a different program file (the
/// file was moved), point it to this file. Returns the old entry text if it
/// changed. The Task Manager on/off value stays as it is.
pub fn update_start_at_sign_in_path() -> Option<String> {
    let old = run_value()?;
    let wanted = crate::instance::run_command(&exe_text());
    if old.eq_ignore_ascii_case(&wanted) {
        return None;
    }
    write_run_value().ok().map(|()| old)
}

// ---------------------------------------------------------------------------
// Updates and removal (build M6)
// ---------------------------------------------------------------------------

/// Ask for an `Event::UpdateCheckTime` after `milliseconds`.
pub fn schedule_update_check(milliseconds: u32) {
    if let Some(hwnd) = controller() {
        // SAFETY: valid window handle, no callback function.
        unsafe { SetTimer(Some(hwnd), TIMER_UPDATE_START, milliseconds, None) };
    }
}

/// Tell the message loop that a background update task has a result. Can
/// be called from any thread.
pub fn post_update_result() {
    if let Some(hwnd) = controller() {
        // SAFETY: posting a message with no pointers is safe.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_APP_UPDATE_RESULT, WPARAM(0), LPARAM(0)) };
    }
}

/// Show a balloon notification at the tray icon (user decision 2026-12-16).
/// A click on it gives `Event::BalloonClick`.
pub fn tray_balloon(title: &str, text: &str) -> bool {
    let Some(hwnd) = controller() else {
        return false;
    };
    let mut data = tray_data(hwnd);
    data.uFlags |= NIF_INFO;
    data.dwInfoFlags = NIIF_INFO;
    for (target, source) in data
        .szInfoTitle
        .iter_mut()
        .take(63)
        .zip(title.encode_utf16())
    {
        *target = source;
    }
    for (target, source) in data.szInfo.iter_mut().take(255).zip(text.encode_utf16()) {
        *target = source;
    }
    // SAFETY: valid structure for this call.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool()
}

/// Closes a WinHTTP handle when dropped.
struct Internet(*mut c_void);

impl Drop for Internet {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a handle from WinHttpOpen, WinHttpConnect, or WinHttpOpenRequest.
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

/// Read a file over HTTPS (Windows WinHTTP: system TLS and proxy settings).
/// Redirects are followed. At most `max_bytes` are read. Blocks: call it
/// from a background thread.
pub fn https_get(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let (host, path) =
        crate::update::split_https(url).ok_or_else(|| format!("not an https address: {url}"))?;
    let agent = HSTRING::from(format!("SideClock/{}", crate::buildinfo::VERSION));
    // SAFETY: valid strings that live until each call returns; handles are
    // closed by `Internet`; buffers are local values.
    unsafe {
        let session = Internet(WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err("network: cannot start".into());
        }
        let _ = WinHttpSetTimeouts(session.0, 15_000, 15_000, 15_000, 30_000);
        let connection = Internet(WinHttpConnect(
            session.0,
            &HSTRING::from(host.as_str()),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if connection.0.is_null() {
            return Err(format!("network: cannot connect to {host}"));
        }
        let request = Internet(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &HSTRING::from(path.as_str()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err("network: cannot make the request".into());
        }
        let headers: Vec<u16> = "Accept: application/vnd.github+json, application/octet-stream\r\n"
            .encode_utf16()
            .collect();
        WinHttpSendRequest(request.0, Some(headers.as_slice()), None, 0, 0, 0)
            .map_err(|e| format!("network: request failed: {e}"))?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|e| format!("network: no answer: {e}"))?;
        let mut status = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut c_void),
            &mut size,
            std::ptr::null_mut(),
        )
        .map_err(|e| format!("network: no status: {e}"))?;
        if status != 200 {
            return Err(format!("network: answer {status} for {url}"));
        }
        let mut data = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available)
                .map_err(|e| format!("network: read failed: {e}"))?;
            if available == 0 {
                break;
            }
            if data.len() + available as usize > max_bytes {
                return Err(format!("network: file larger than {max_bytes} bytes"));
            }
            let start = data.len();
            data.resize(start + available as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                data[start..].as_mut_ptr() as *mut c_void,
                available,
                &mut read,
            )
            .map_err(|e| format!("network: read failed: {e}"))?;
            data.truncate(start + read as usize);
        }
        Ok(data)
    }
}

/// Open the folder of a file in Explorer, with the file selected.
pub fn show_in_explorer(path: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}
