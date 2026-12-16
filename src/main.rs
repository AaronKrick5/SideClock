//! SideClock: a clock overlay for Windows 11.
//!
//! Build M6: update check (weekly, tray balloon), Remove SideClock, release.
//! The settings window is a separate process, started with `--settings`.

// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]
// All `unsafe` code must be in the `win` module.
#![deny(unsafe_op_in_unsafe_fn)]
// On other systems only the tests use this code.
#![cfg_attr(not(windows), allow(dead_code))]

mod buildinfo;
mod config;
mod fullscreen;
mod geometry;
mod icon;
mod instance;
mod logging;
mod monitors;
mod render;
mod settings_ui;
mod timefmt;
mod update;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod settings_app;
#[cfg(windows)]
mod win;

/// Command-line argument that starts the settings window, not the clock.
pub const SETTINGS_ARGUMENT: &str = "--settings";

/// Command-line argument of the self-restart after an internal error.
pub const RESTARTED_ARGUMENT: &str = "--restarted";

/// Command-line argument of the start after an update (build M6).
pub const UPDATED_ARGUMENT: &str = "--updated";

fn main() {
    #[cfg(windows)]
    {
        if std::env::args().skip(1).any(|a| a == SETTINGS_ARGUMENT) {
            settings_app::run();
        } else {
            let has = |name: &str| std::env::args().skip(1).any(|a| a == name);
            app::run(has(RESTARTED_ARGUMENT), has(UPDATED_ARGUMENT));
        }
    }

    #[cfg(not(windows))]
    println!(
        "{}\nThis program only operates on Windows 11.",
        buildinfo::summary()
    );
}
