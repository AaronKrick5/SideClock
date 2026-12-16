//! Settings window process (FR-26), build M4a.
//!
//! The clock program starts this program again with `--settings`. The
//! settings window is a separate process, so the clock program does not
//! load the window frame and stays small (NFR-1). The window:
//! - saves each change at once (about 150 ms after the last change),
//! - then tells the clock program to read the settings file again,
//! - reads the file again when the clock program changes it (clock menu).

use crate::config::{self, ClockSettings, Config};
use crate::icon;
use crate::logging;
use crate::monitors;
use crate::settings_ui::{self, FormatPreview, MonitorEntry, SettingsState};
use crate::win;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// Time from the last change to the save. Dragging a value saves once at the end.
const SAVE_DELAY: Duration = Duration::from_millis(150);
/// How often the window checks if the clock program changed the settings file.
const FILE_CHECK: Duration = Duration::from_secs(1);

/// Fonts that the window uses, in order. They come with Windows.
const FONT_FILES: [&str; 2] = ["segoeui.ttf", "arial.ttf"];
/// Second font for signs that the main font does not have (the favorite
/// stars). Comes with Windows. If it is missing, the stars show as boxes.
const SYMBOL_FONT_FILE: &str = "seguisym.ttf";

fn log(text: &str) {
    logging::log(&win::timestamp(), &format!("settings window: {text}"));
}

pub fn run() {
    logging::init_shared(config::data_dir().join("sideclock.log"));
    if win::focus_settings_window() {
        // A settings window is already open. It is now in front.
        return;
    }
    log(&format!("open, {}", crate::buildinfo::summary()));

    let Some(font) = load_font() else {
        log("no system font found");
        win::message_box(
            win::SETTINGS_TITLE,
            "The settings window cannot open: the Windows font Segoe UI is not found.",
        );
        return;
    };

    let path = config::settings_path();
    let config = read_config(&path);

    let size = 32;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(win::SETTINGS_TITLE)
            .with_inner_size(settings_ui::WINDOW_SIZE)
            .with_min_inner_size(settings_ui::MIN_WINDOW_SIZE)
            .with_icon(egui::IconData {
                rgba: icon::clock_icon_rgba(size),
                width: size as u32,
                height: size as u32,
            }),
        centered: true,
        ..Default::default()
    };

    let result = eframe::run_native(
        win::SETTINGS_TITLE,
        options,
        Box::new(move |cc| {
            set_font(&cc.egui_ctx, font);
            // The monitor list is read after the window frame started, so
            // that the sizes are in real pixels (per-monitor scaling is on).
            let monitors = monitor_entries();
            let modified = modified_time(&path);
            let mut state =
                SettingsState::new(config, monitors, win::font_names(), Box::new(preview));
            state.set_start_at_sign_in(win::start_at_sign_in());
            Ok(Box::new(SettingsApp {
                state,
                path,
                changed_at: None,
                file_time: modified,
                last_file_check: Instant::now(),
                frames: 0,
            }))
        }),
    );
    match result {
        Ok(()) => log("closed"),
        Err(error) => {
            log(&format!("cannot open: {error}"));
            win::message_box(
                win::SETTINGS_TITLE,
                &format!("The settings window cannot open.\n\n{error}"),
            );
        }
    }
}

/// Read the settings file. A missing or damaged file gives default settings
/// (the clock program renames a damaged file at its start).
fn read_config(path: &Path) -> Config {
    match Config::read(path) {
        Ok(config) => config,
        Err(error) => {
            log(&format!(
                "settings file not read, default settings shown: {error}"
            ));
            Config::default()
        }
    }
}

/// Preview in the Format tab: the same text as the clock makes.
fn preview(config: &ClockSettings) -> FormatPreview {
    let made = crate::app::make_clock_text(config);
    FormatPreview {
        text: made.text,
        time_problem: made.time_problem,
        date_problem: made.date_problem,
    }
}

fn modified_time(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn font_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from)
        .join("Fonts")
}

fn load_symbol_font() -> Option<Vec<u8>> {
    std::fs::read(font_dir().join(SYMBOL_FONT_FILE)).ok()
}

fn load_font() -> Option<Vec<u8>> {
    let dir = font_dir();
    FONT_FILES
        .iter()
        .find_map(|name| std::fs::read(dir.join(name)).ok())
}

fn set_font(ctx: &egui::Context, bytes: Vec<u8>) {
    let mut fonts = egui::FontDefinitions::empty();
    fonts
        .font_data
        .insert("system".into(), Arc::new(egui::FontData::from_owned(bytes)));
    let mut order = vec!["system".to_string()];
    if let Some(symbols) = load_symbol_font() {
        fonts.font_data.insert(
            "symbols".into(),
            Arc::new(egui::FontData::from_owned(symbols)),
        );
        order.push("symbols".into());
    }
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts.families.insert(family, order.clone());
    }
    ctx.set_fonts(fonts);
}

fn monitor_entries() -> Vec<MonitorEntry> {
    let list = monitors::combine(&win::raw_monitors(), &win::display_targets());
    list.iter()
        .map(|m| MonitorEntry {
            label: m.label(),
            model: m.model.clone(),
            instance: m.instance.clone(),
            name: m.name.clone(),
            same_model: monitors::count_model(&list, &m.model),
            stable: m.stable,
        })
        .collect()
}

struct SettingsApp {
    state: SettingsState,
    path: PathBuf,
    /// Time of the first change that is not saved yet.
    changed_at: Option<Instant>,
    /// Modification time of the settings file after the last read or save.
    file_time: Option<SystemTime>,
    last_file_check: Instant,
    /// Number of frames drawn, up to the start size check.
    frames: u32,
}

impl SettingsApp {
    fn save(&mut self) {
        self.changed_at = None;
        match self.state.config.save(&self.path) {
            Ok(()) => {
                self.file_time = modified_time(&self.path);
                if win::notify_settings_changed() {
                    log("saved, clock program told");
                } else {
                    log("saved; the clock program does not run");
                }
            }
            Err(error) => {
                log(&format!("cannot save: {error}"));
                win::message_box(
                    win::SETTINGS_TITLE,
                    &format!("The settings cannot be saved.\n\n{error}"),
                );
            }
        }
    }

    /// Read the settings file again if another program (the clock menu)
    /// changed it. Not while a change of this window is waiting to be saved.
    fn check_file(&mut self) {
        if self.changed_at.is_some() || self.last_file_check.elapsed() < FILE_CHECK {
            return;
        }
        self.last_file_check = Instant::now();
        // The start at sign-in is in Windows: the initial setup or Task
        // Manager can change it while this window is open.
        self.state.set_start_at_sign_in(win::start_at_sign_in());
        let time = modified_time(&self.path);
        if time == self.file_time {
            return;
        }
        self.file_time = time;
        if let Ok(config) = Config::read(&self.path)
            && config != self.state.config
        {
            log("settings file changed outside the window, read again");
            self.state.replace_config(config);
        }
    }
}

/// Text of the warning before "Remove SideClock" (user decision 2026-12-16:
/// warn that everything is removed).
const REMOVE_WARNING: &str = "Remove SideClock from this PC?\n\n\
This removes everything:\n\n\
- The clock stops now.\n\
- SideClock no longer starts when you sign in.\n\
- All settings are deleted: monitors, appearance, formats, favorite fonts.\n\
- All log files are deleted.\n\
(Folder: %LOCALAPPDATA%\\SideClock)\n\n\
This cannot be undone.\n\n\
The program file itself stays. After the removal its folder opens, so that you \
can delete SideClock.exe.";

/// "Remove SideClock" (build M6): stop the clock program, remove the start
/// at sign-in, delete the data folder, and show the program file. Returns
/// true if the removal was done.
fn remove_sideclock() -> bool {
    if !win::ask_warning(win::SETTINGS_TITLE, REMOVE_WARNING) {
        log("remove: cancelled");
        return false;
    }
    log("remove: started");
    // Wait until the clock program has ended completely (it holds the run
    // lock until then), so that its last log line is written before the
    // folder is deleted.
    let ended = win::close_running(10_000)
        && matches!(
            win::acquire_instance(10_000),
            Ok(win::InstanceLock::Acquired { .. })
        );
    if !ended {
        win::message_box(
            win::SETTINGS_TITLE,
            "The clock program did not stop. Nothing was removed. Use Exit in its menu and try again.",
        );
        return false;
    }
    let mut problems = Vec::new();
    if let Err(error) = win::set_start_at_sign_in(false) {
        problems.push(error);
    }
    // No more log lines: they would make the folder again.
    logging::stop();
    let dir = config::data_dir();
    let mut removed = !dir.exists();
    for _ in 0..10 {
        if removed {
            break;
        }
        removed = std::fs::remove_dir_all(&dir).is_ok() || !dir.exists();
        if !removed {
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    if !removed {
        problems.push(format!(
            "The folder {} was not deleted completely.",
            dir.display()
        ));
    }
    let text = if problems.is_empty() {
        "SideClock was removed.\n\nThe program folder opens now. Delete SideClock.exe to finish."
            .to_string()
    } else {
        format!(
            "SideClock was removed, with problems:\n\n{}\n\nThe program folder opens now. \
             Delete SideClock.exe to finish.",
            problems.join("\n")
        )
    };
    win::message_box(win::SETTINGS_TITLE, &text);
    if let Ok(program) = std::env::current_exe() {
        win::show_in_explorer(&program);
    }
    true
}

/// Frame in which the window size is checked one time (after the layout of
/// the first frames).
const START_SIZE_FRAME: u32 = 3;

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.check_file();
        if self.state.ui(ui) {
            self.changed_at.get_or_insert_with(Instant::now);
        }
        // One time at start, after the first layout: with more monitors than
        // the default size is for, make the window higher (not higher than
        // the screen).
        if self.frames < START_SIZE_FRAME {
            self.frames += 1;
            if self.frames == START_SIZE_FRAME {
                let ctx = ui.ctx().clone();
                let (screen, width) = ctx.input(|i| {
                    let v = i.viewport();
                    (
                        v.monitor_size.map(|s| s.y),
                        v.inner_rect
                            .map_or(settings_ui::WINDOW_SIZE[0], |r| r.width()),
                    )
                });
                if let Some(height) =
                    screen.and_then(|h| settings_ui::start_height(self.state.needed_height(), h))
                {
                    log(&format!(
                        "window height at start set to {height:.0} (monitor list or screen size)"
                    ));
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                        width, height,
                    )));
                }
            } else {
                ui.ctx().request_repaint();
            }
        }
        if self.state.take_remove_request() && remove_sideclock() {
            // Everything is deleted: close without saving.
            self.changed_at = None;
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.state.take_setup_request() {
            // The clock program asks the questions (its windows, its monitor
            // list).
            if win::start_initial_setup_in_running() {
                log("initial setup started from the settings window");
            } else {
                log("initial setup: the clock program does not run");
                win::message_box(
                    win::SETTINGS_TITLE,
                    "The initial setup needs the running SideClock. Start SideClock first.",
                );
            }
        }
        if let Some(on) = self.state.take_sign_in_request() {
            match win::set_start_at_sign_in(on) {
                Ok(()) => log(&format!("start at sign-in set to {on}")),
                Err(error) => log(&format!("start at sign-in: {error}")),
            }
            self.state.set_start_at_sign_in(win::start_at_sign_in());
        }
        for url in self.state.take_open_requests() {
            log(&format!("open link: {url}"));
            win::open_url(&url);
        }
        match self.changed_at {
            Some(at) if at.elapsed() >= SAVE_DELAY => self.save(),
            Some(at) => ui
                .ctx()
                .request_repaint_after(SAVE_DELAY.saturating_sub(at.elapsed())),
            None => {}
        }
        // Wake up again to check the file, also with no input.
        ui.ctx().request_repaint_after(FILE_CHECK);
    }
}

impl Drop for SettingsApp {
    fn drop(&mut self) {
        // The window closed before the save delay ended.
        if self.changed_at.is_some() {
            self.save();
        }
    }
}
