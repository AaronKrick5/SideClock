//! Decision: is a full-screen application showing below the clock?
//! No Windows calls. The `win` module supplies the window list.
//!
//! Rule:
//! - Look at the first window (from the top of the window order) that
//!   contains the position of the clock. Taskbars and tool windows
//!   (overlays) are not used: the program looks through them.
//!   - Taskbar: the clock is directly below the taskbar in the window order.
//!     An auto-hide taskbar that slides into view over a full-screen video
//!     must not show the clock again.
//!   - Tool windows (WS_EX_TOOLWINDOW): overlays such as PowerToys FancyZones
//!     or the NVIDIA overlay. They can have the full monitor size and no
//!     title bar, but they are not full-screen applications.
//! - That window is a full-screen window if its rectangle is exactly the
//!   monitor rectangle and it has no title bar, and it is not the desktop.
//! - A maximized window is not a full-screen window: it has a title bar, or
//!   its rectangle is larger than the monitor.

use crate::geometry::Rect;

/// One visible top-level window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub rect: Rect,
    /// True if the window has a standard title bar.
    pub has_caption: bool,
    /// Window class name. Used to exclude the desktop and for the log.
    pub class_name: String,
    /// Window style and extended style. The extended style finds tool
    /// windows. Both are also written to the diagnostic log.
    pub style: u32,
    pub ex_style: u32,
    /// Window handle as a number. Used to put the clock above a full-screen
    /// window when the hide option is off. 0 in tests.
    pub hwnd: isize,
}

/// Window class names of the Windows desktop background.
const DESKTOP_CLASSES: [&str; 2] = ["Progman", "WorkerW"];

/// Window class names of the Windows taskbar: main monitor and other monitors.
const TASKBAR_CLASSES: [&str; 2] = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"];

/// Extended window style of a tool window (WS_EX_TOOLWINDOW).
const EX_TOOLWINDOW: u32 = 0x0000_0080;

/// Extended window style of an "always on top" window (WS_EX_TOPMOST).
const EX_TOPMOST: u32 = 0x0000_0008;

/// True if the window is an "always on top" window. Such a full-screen
/// window can cover the clock, because the clock is also an "always on top"
/// window and the newest one is in front.
pub fn is_topmost(window: &WindowInfo) -> bool {
    window.ex_style & EX_TOPMOST != 0
}

/// True if the full-screen check looks through this window.
fn is_ignored(window: &WindowInfo) -> bool {
    window.ex_style & EX_TOOLWINDOW != 0
        || TASKBAR_CLASSES
            .iter()
            .any(|c| window.class_name.eq_ignore_ascii_case(c))
}

fn contains(rect: Rect, point: (i32, i32)) -> bool {
    point.0 >= rect.left && point.0 < rect.right && point.1 >= rect.top && point.1 < rect.bottom
}

/// True if this window is a full-screen application window on the monitor.
pub fn is_fullscreen_window(window: &WindowInfo, monitor: Rect) -> bool {
    window.rect == monitor
        && !window.has_caption
        && !DESKTOP_CLASSES
            .iter()
            .any(|c| window.class_name.eq_ignore_ascii_case(c))
}

/// Find the full-screen window below the clock, if there is one.
///
/// `windows` must be in window order from top to bottom, and must not
/// contain the clock windows.
pub fn fullscreen_below(
    windows: &[WindowInfo],
    monitor: Rect,
    clock_point: (i32, i32),
) -> Option<&WindowInfo> {
    let first = windows
        .iter()
        .find(|w| contains(w.rect, clock_point) && !is_ignored(w))?;
    if is_fullscreen_window(first, monitor) {
        Some(first)
    } else {
        None
    }
}

/// Diagnostic text: the first windows (from the top) that contain the
/// clock point, with rectangle, title bar flag, and styles.
pub fn describe_below(windows: &[WindowInfo], clock_point: (i32, i32), max: usize) -> String {
    let parts: Vec<String> = windows
        .iter()
        .filter(|w| contains(w.rect, clock_point))
        .take(max)
        .map(|w| {
            format!(
                "[{} ({},{})-({},{}) caption={} style={:08X} exstyle={:08X}]",
                w.class_name,
                w.rect.left,
                w.rect.top,
                w.rect.right,
                w.rect.bottom,
                w.has_caption,
                w.style,
                w.ex_style
            )
        })
        .collect();
    if parts.is_empty() {
        "no window".to_string()
    } else {
        parts.join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: Rect = Rect {
        left: -3440,
        top: 0,
        right: 0,
        bottom: 1440,
    };
    const POINT: (i32, i32) = (-20, 1420);

    fn window(rect: Rect, has_caption: bool, class_name: &str) -> WindowInfo {
        WindowInfo {
            rect,
            has_caption,
            class_name: class_name.into(),
            style: 0,
            ex_style: 0,
            hwnd: 0,
        }
    }

    #[test]
    fn potplayer_full_screen_window_is_topmost() {
        // Extended styles from the user's log: full screen, then normal window.
        let full = WindowInfo {
            ex_style: 0x0004_0018,
            ..window(MONITOR, false, "PotPlayer64")
        };
        let normal = WindowInfo {
            ex_style: 0x0004_0110,
            ..window(MONITOR, true, "PotPlayer64")
        };
        assert!(is_topmost(&full));
        assert!(!is_topmost(&normal));
    }

    fn tool_window(rect: Rect, class_name: &str) -> WindowInfo {
        WindowInfo {
            ex_style: EX_TOOLWINDOW,
            ..window(rect, false, class_name)
        }
    }

    // Values from the user's log (2026-12-15, build M2d).
    const TASKBAR_IN_VIEW: Rect = Rect {
        left: -3440,
        top: 1392,
        right: 0,
        bottom: 1440,
    };

    #[test]
    fn taskbar_over_a_full_screen_video_keeps_the_clock_hidden() {
        let list = [
            window(TASKBAR_IN_VIEW, false, "Shell_SecondaryTrayWnd"),
            window(MONITOR, false, "PotPlayer64"),
            window(MONITOR, false, "Progman"),
        ];
        let found = fullscreen_below(&list, MONITOR, POINT);
        assert_eq!(found.map(|w| w.class_name.as_str()), Some("PotPlayer64"));
    }

    #[test]
    fn taskbar_over_the_desktop_does_not_hide_the_clock() {
        let list = [
            window(TASKBAR_IN_VIEW, false, "Shell_SecondaryTrayWnd"),
            window(MONITOR, false, "Progman"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
    }

    #[test]
    fn overlay_tool_window_does_not_hide_the_clock() {
        let list = [
            tool_window(MONITOR, "FancyZones_ZonesOverlay"),
            window(MONITOR, false, "Progman"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
    }

    #[test]
    fn overlay_tool_window_over_a_full_screen_video_keeps_the_clock_hidden() {
        let list = [
            tool_window(MONITOR, "CEF-OSC-WIDGET"),
            window(MONITOR, false, "PotPlayer64"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_some());
    }

    #[test]
    fn window_of_the_video_program_after_full_screen_shows_the_clock() {
        // PotPlayer in a normal window, from the log.
        let normal = Rect {
            left: -2157,
            top: 10,
            right: -10,
            bottom: 1430,
        };
        let list = [
            window(normal, true, "PotPlayer64"),
            window(MONITOR, false, "Progman"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
    }

    #[test]
    fn description_lists_only_windows_below_the_clock() {
        let elsewhere = Rect {
            left: -3440,
            top: 0,
            right: -2000,
            bottom: 700,
        };
        let list = [
            window(elsewhere, true, "Notepad"),
            window(MONITOR, false, "GameWindow"),
            window(MONITOR, false, "Progman"),
        ];
        let text = describe_below(&list, POINT, 1);
        assert!(text.starts_with("[GameWindow (-3440,0)-(0,1440) caption=false"));
        assert!(!text.contains("Notepad") && !text.contains("Progman"));
        assert_eq!(describe_below(&[], POINT, 3), "no window");
    }

    #[test]
    fn video_in_full_screen_hides_the_clock() {
        let list = [
            window(MONITOR, false, "Chrome_WidgetWin_1"),
            window(MONITOR, false, "Progman"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_some());
    }

    #[test]
    fn desktop_does_not_hide_the_clock() {
        let list = [
            window(MONITOR, false, "WorkerW"),
            window(MONITOR, false, "Progman"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
    }

    #[test]
    fn maximized_window_does_not_hide_the_clock() {
        // A maximized window is 8 pixels larger than the monitor on each side.
        let maximized = Rect {
            left: MONITOR.left - 8,
            top: MONITOR.top - 8,
            right: MONITOR.right + 8,
            bottom: MONITOR.bottom + 8,
        };
        let list = [window(maximized, true, "Notepad")];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
        // Also a maximized window without a standard title bar.
        let list = [window(maximized, false, "Chrome_WidgetWin_1")];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
    }

    #[test]
    fn normal_window_above_a_full_screen_window_shows_the_clock() {
        let small = Rect {
            left: -500,
            top: 1000,
            right: 0,
            bottom: 1440,
        };
        let list = [
            window(small, true, "Notepad"),
            window(MONITOR, false, "Chrome_WidgetWin_1"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
    }

    #[test]
    fn full_screen_window_on_a_different_monitor_has_no_effect() {
        let other = Rect {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2160,
        };
        let list = [
            window(other, false, "GameWindow"),
            window(MONITOR, false, "Progman"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_none());
    }

    #[test]
    fn window_that_is_not_below_the_clock_is_ignored() {
        let elsewhere = Rect {
            left: -3440,
            top: 0,
            right: -2000,
            bottom: 700,
        };
        let list = [
            window(elsewhere, true, "Notepad"),
            window(MONITOR, false, "GameWindow"),
        ];
        assert!(fullscreen_below(&list, MONITOR, POINT).is_some());
    }
}
