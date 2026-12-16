//! The clock application: state and reactions to events.
//! This module contains no `unsafe` code.

use crate::buildinfo;
use crate::config::{self, ClockSettings, Config, Loaded};
use crate::fullscreen;
use crate::instance::{self, Running, StartAtSignIn};
use crate::logging;
use crate::monitors::{self, Monitor};
use crate::timefmt::{self, PatternKind};
use crate::win::{self, ClockWindow, Event, MenuItem};
use std::cell::RefCell;
use std::path::PathBuf;

const TITLE: &str = "SideClock";
const MENU_EXIT: usize = 1;
const MENU_SELECT: usize = 2;
const MENU_HEADER: usize = 3;
// Id 4 was the full-screen option for all clocks (per monitor since M4f).
const MENU_DETAILED_LOG: usize = 5;
const MENU_SHOW_DATE: usize = 6;
const MENU_SHOW_SECONDS: usize = 7;
const MENU_SETTINGS: usize = 8;
const MENU_MONITOR_BASE: usize = 100;
/// Number of extra checks (one each second) when Windows gives no hardware
/// data for a monitor.
const MAX_RETRIES: u32 = 30;
/// State of the detailed full-screen log at program start. The option is
/// never saved; the menu can change it until exit.
/// DEVELOPMENT: on (user decision 2026-12-15).
/// RELEASE TO-DO: set to false before the public release (user decision
/// 2026-12-15: off by default for users).
const DETAILED_LOG_AT_START: bool = true;

/// DEVELOPMENT: a menu item that makes an internal error, to test the
/// self-restart (build M5). RELEASE TO-DO: set to false.
const TEST_ERROR_MENU: bool = true;
const MENU_TEST_ERROR: usize = 9;

/// One clock window and its state.
struct Clock {
    /// Runtime key of the monitor of this window.
    key: String,
    /// Desktop-only clock (FR-11a): behind all windows. A change of this
    /// choice makes a new window.
    desktop_only: bool,
    window: ClockWindow,
    /// True while a full-screen application is below the clock.
    hidden_for_fullscreen: bool,
    /// Last detailed log text of the windows at the clock position.
    last_report: String,
    /// "Always on top" full-screen window at the clock position while the
    /// hide option is off. The clock is kept in front of it.
    keep_above: Option<isize>,
    /// Window class of the full-screen window at the clock position, as last
    /// written to the log. Tracked with the hide option on and off.
    detected: Option<String>,
}

struct App {
    config: Config,
    config_path: PathBuf,
    monitors: Vec<Monitor>,
    clocks: Vec<Clock>,
    /// Number of extra checks made because Windows gave no hardware data.
    retries: u32,
    /// Last monitor list that was written to the log.
    logged_layout: String,
    /// Detailed log of the full-screen check. Always off at program start
    /// and never saved: the user must turn it on in the menu each time.
    detailed_log: bool,
    /// Last custom format problem written to the log, so that the same
    /// problem is written only one time.
    logged_format_problem: String,
    /// First start: ask about the start at sign-in after the monitor
    /// selection (user decision 2026-12-16).
    ask_start_at_sign_in: bool,
    /// Start time of this program, for the health line.
    started: std::time::Instant,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn log(text: &str) {
    logging::log(&win::timestamp(), text);
}

/// Wait for the old program after a self-restart, and for the other program
/// after "close it and start this one".
const RESTART_WAIT_MS: u32 = 10_000;

/// Name of the file with the times of the last self-restarts.
const RESTART_FILE: &str = "restarts.txt";

/// The clock program already runs (second start). Same version and file:
/// it opens its settings window (user decision 2026-12-16). Different
/// version or file: ask to close it and start this one. Returns true if
/// this start must go on (the other program ended).
fn second_start() -> bool {
    let this_exe = win::exe_text();
    let Some(title) = win::wait_running_controller_title(5000) else {
        log("second start: a SideClock is starting; this start stops");
        return false;
    };
    match instance::compare(&title, buildinfo::VERSION, &this_exe) {
        Running::Same => {
            log("second start: settings window opened in the running SideClock");
            win::open_settings_in_running();
            false
        }
        Running::Different { version, exe } => {
            let question = format!(
                "Another SideClock is running:\n\nVersion {version}\n{exe}\n\n\
                 Close it and start this one?\n\nVersion {}\n{this_exe}",
                buildinfo::VERSION
            );
            if !win::ask_yes_no(TITLE, &question) {
                log(&format!(
                    "second start: other SideClock runs (version {version}), user kept it"
                ));
                return false;
            }
            log(&format!(
                "second start: closing the other SideClock (version {version}, {exe})"
            ));
            win::close_running(RESTART_WAIT_MS)
        }
    }
}

/// After an internal error (panic): write it to the log, then start the
/// program again, at most `instance::MAX_RESTARTS` times in ten minutes
/// (user decision 2026-12-16). The lock is released when this program ends;
/// the new program waits for that.
fn set_panic_handler() {
    std::panic::set_hook(Box::new(|info| {
        log(&format!("internal error: {info}"));
        let path = config::data_dir().join(RESTART_FILE);
        let history = std::fs::read_to_string(&path)
            .map(|t| instance::parse_restarts(&t))
            .unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        match instance::restart_allowed(&history, now) {
            Some(times) => {
                let _ = std::fs::write(&path, instance::format_restarts(&times));
                let started = std::env::current_exe().and_then(|exe| {
                    std::process::Command::new(exe)
                        .arg(crate::RESTARTED_ARGUMENT)
                        .spawn()
                });
                match started {
                    Ok(_) => log(&format!(
                        "restart: new SideClock started ({} of {} in 10 minutes)",
                        times.len(),
                        instance::MAX_RESTARTS
                    )),
                    Err(error) => log(&format!("restart failed: {error}")),
                }
            }
            None => log(&format!(
                "restart: not done, {} restarts in 10 minutes",
                instance::MAX_RESTARTS
            )),
        }
    }));
}

fn log_health() {
    let uptime = with_app(|app| app.started.elapsed().as_secs()).unwrap_or(0);
    log(&instance::health_line(&win::health(), uptime));
}

fn open_settings_window(reason: &str) {
    log(&format!("settings window opened {reason}"));
    if let Err(error) = win::open_settings(crate::SETTINGS_ARGUMENT) {
        log(&format!("settings window: {error}"));
        win::message_box(
            TITLE,
            &format!("SideClock cannot open the settings.\n\n{error}"),
        );
    }
}

/// Run a function with the application state.
///
/// The state is removed from its place during the call. If Windows calls us
/// again during that time, the second call finds no state. It then asks for a
/// later rebuild and does nothing else.
fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let taken = APP.with(|cell| cell.borrow_mut().take());
    match taken {
        Some(mut app) => {
            let result = f(&mut app);
            APP.with(|cell| *cell.borrow_mut() = Some(app));
            Some(result)
        }
        None => {
            win::schedule_rebuild();
            None
        }
    }
}

/// Start the program. Returns when the program stops. `restarted`: this
/// program was started by the self-restart after an internal error.
pub fn run(restarted: bool) {
    let log_path = config::data_dir().join("sideclock.log");
    // After a self-restart the old program can still be ending: wait for it.
    let wait = if restarted { RESTART_WAIT_MS } else { 0 };
    let previous_ended_without_exit = match win::acquire_instance(wait) {
        Ok(win::InstanceLock::Acquired {
            previous_ended_without_exit,
        }) => previous_ended_without_exit,
        Ok(win::InstanceLock::Busy) => {
            // The running clock program owns the log size check.
            logging::init_shared(log_path.clone());
            if !second_start() {
                return;
            }
            // The other program ended. Take its place.
            match win::acquire_instance(RESTART_WAIT_MS) {
                Ok(win::InstanceLock::Acquired { .. }) => false,
                _ => {
                    log("start: the other SideClock did not end; this start stops");
                    win::message_box(TITLE, "The other SideClock did not end. Try again.");
                    return;
                }
            }
        }
        Err(error) => {
            // No lock: start anyway. The controller window check below still
            // finds a running program.
            logging::init_shared(log_path.clone());
            log(&format!("start: {error}"));
            false
        }
    };

    logging::init(log_path);
    log(&format!("start: {}", buildinfo::summary()));
    if restarted {
        log("start: restarted after an internal error");
    } else if previous_ended_without_exit {
        log("start: the previous run ended without Exit");
    }
    set_panic_handler();

    // A build before M5 does not use the lock: check for its window too.
    if win::running_controller_title().is_some() && !second_start() {
        return;
    }

    if let Err(error) = win::init(handle_event) {
        log(&format!("start failed: {error}"));
        win::message_box(TITLE, &format!("SideClock cannot start.\n\n{error}"));
        return;
    }

    if !win::tray_add(TITLE) {
        // Windows Explorer adds the icon later when it sends its start notification.
        log("tray icon not added at start");
    }

    match win::start_at_sign_in() {
        StartAtSignIn::Off => log("start at sign-in: off"),
        StartAtSignIn::On => log("start at sign-in: on"),
        StartAtSignIn::OffInTaskManager => log("start at sign-in: turned off in Task Manager"),
    }
    if let Some(old) = win::update_start_at_sign_in_path() {
        log(&format!(
            "start at sign-in: program file changed, entry updated (was {old})"
        ));
    }

    let config_path = config::settings_path();
    let (config, first_start) = match Config::load(&config_path) {
        Loaded::Ok(config) => (config, false),
        Loaded::Missing => {
            log("no settings file: first start");
            (Config::default(), true)
        }
        Loaded::Damaged(reason) => {
            log(&format!("settings file not used: {reason}"));
            (Config::default(), true)
        }
    };

    log(&format!("settings: {}", describe_config(&config)));

    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            config,
            config_path,
            monitors: Vec::new(),
            clocks: Vec::new(),
            retries: 0,
            logged_layout: String::new(),
            detailed_log: DETAILED_LOG_AT_START,
            logged_format_problem: String::new(),
            ask_start_at_sign_in: first_start,
            started: std::time::Instant::now(),
        });
    });
    log_health();
    win::start_health_timer();

    with_app(|app| {
        app.rebuild();
        app.arm_timer();
    });
    if first_start {
        win::post_select_request();
    }

    win::run_loop();
    // Destroy the clock windows before the program ends.
    APP.with(|cell| cell.borrow_mut().take());
    log("stop");
}

fn handle_event(event: Event) {
    match event {
        Event::Tick => {
            with_app(|app| {
                app.draw_all();
                app.arm_timer();
            });
        }
        Event::Rebuild => {
            with_app(|app| {
                app.rebuild();
                app.arm_timer();
            });
        }
        Event::FullscreenCheck => {
            with_app(|app| {
                if app.update_fullscreen() {
                    app.draw_all();
                }
            });
        }
        Event::KeepFrontCheck => {
            with_app(|app| {
                for clock in &app.clocks {
                    if let Some(target) = clock.keep_above {
                        clock.window.place_above(target);
                    }
                }
            });
        }
        Event::OpenSettings => open_settings_window("by a second start"),
        Event::Health => log_health(),
        Event::Foreground => {
            with_app(|app| app.place_desktop_clocks("foreground change"));
        }
        Event::Menu => show_menu(),
        Event::Select => ask_selection(),
        Event::SettingsChanged => {
            with_app(|app| {
                if app.reload_settings() {
                    app.rebuild();
                    app.arm_timer();
                }
            });
        }
    }
}

fn show_menu() {
    let Some((items, monitors)) = with_app(|app| {
        app.refresh_monitors();
        (app.menu_items(), app.monitors.clone())
    }) else {
        return;
    };
    // The menu is open here. The application state is free during this time.
    let Some(choice) = win::show_menu(&items) else {
        return;
    };
    match choice {
        MENU_EXIT => {
            log("exit selected in menu");
            win::quit();
        }
        MENU_SELECT => ask_selection(),
        MENU_SETTINGS => open_settings_window("from menu"),
        MENU_SHOW_DATE | MENU_SHOW_SECONDS => {
            with_app(|app| {
                // The menu changes the default settings (user decision
                // 2026-12-15). Monitors with own settings keep their value.
                let d = &mut app.config.defaults;
                let (name, value) = if choice == MENU_SHOW_DATE {
                    d.show_date = !d.show_date;
                    ("show date (default settings)", d.show_date)
                } else {
                    d.show_seconds = !d.show_seconds;
                    ("show seconds (default settings)", d.show_seconds)
                };
                log(&format!("option: {name} = {value}"));
                app.save();
                app.draw_all();
                app.arm_timer();
            });
        }
        MENU_TEST_ERROR if TEST_ERROR_MENU => {
            log("test: internal error from the menu");
            panic!("test of the self-restart (development menu item)");
        }
        MENU_DETAILED_LOG => {
            with_app(|app| {
                app.detailed_log = !app.detailed_log;
                log(&format!(
                    "option: detailed full-screen log = {} (not saved)",
                    app.detailed_log
                ));
                // Write the current state again when the log is turned on.
                for clock in &mut app.clocks {
                    clock.last_report.clear();
                }
                app.update_fullscreen();
            });
        }
        id if id >= MENU_MONITOR_BASE => {
            if let Some(monitor) = monitors.get(id - MENU_MONITOR_BASE) {
                with_app(|app| {
                    let enabled = !app.is_selected(monitor);
                    app.set_selection(&[(monitor.clone(), enabled)]);
                    app.rebuild();
                });
            }
        }
        _ => {}
    }
}

/// Ask for each monitor if it gets a clock.
fn ask_selection() {
    let Some(monitors) = with_app(|app| {
        app.refresh_monitors();
        app.monitors.clone()
    }) else {
        return;
    };

    let mut answers = Vec::new();
    for monitor in monitors.iter().filter(|m| m.stable) {
        let question = format!(
            "Show the clock on this monitor?\n\n{}\n\nYes = show the clock\nNo = no clock",
            monitor.label()
        );
        let yes = win::ask_yes_no(TITLE, &question);
        answers.push((monitor.clone(), yes));
    }
    let any = answers.iter().any(|(_, yes)| *yes);

    with_app(|app| {
        app.set_selection(&answers);
        app.rebuild();
    });

    if !any {
        win::message_box(
            TITLE,
            "No monitor is selected, so no clock is shown.\n\n\
             SideClock continues to run. To select a monitor, use the SideClock \
             icon in the notification area of the taskbar.",
        );
    }

    // First start: ask about the start at sign-in (user decision 2026-12-16).
    let ask = with_app(|app| std::mem::take(&mut app.ask_start_at_sign_in)).unwrap_or(false);
    if ask {
        let yes = win::ask_yes_no(
            TITLE,
            "Start SideClock automatically when you sign in to Windows?\n\n\
             You can change this later in Settings > System > General.",
        );
        match win::set_start_at_sign_in(yes) {
            Ok(()) => log(&format!("start at sign-in: set to {yes} at first start")),
            Err(error) => log(&format!("start at sign-in: {error}")),
        }
    }
}

impl App {
    /// Settings (position, alignment) of the clock on this monitor.
    fn settings_for(&self, monitor: &Monitor) -> ClockSettings {
        self.config.clock_settings(
            &monitor.model,
            &monitor.instance,
            monitors::count_model(&self.monitors, &monitor.model),
        )
    }

    /// Read the settings file again after the settings window saved it.
    /// Returns true if the settings changed.
    fn reload_settings(&mut self) -> bool {
        match Config::read(&self.config_path) {
            Ok(config) if config == self.config => {
                log("settings: file read again, no change");
                false
            }
            Ok(config) => {
                log(&format!(
                    "settings: changed in settings window: {}",
                    describe_changes(&self.config, &config)
                ));
                self.config = config;
                for clock in &mut self.clocks {
                    clock.last_report.clear();
                }
                true
            }
            Err(error) => {
                log(&format!(
                    "settings: file not read again, old settings kept: {error}"
                ));
                false
            }
        }
    }

    /// True if the clock on this monitor is a desktop-only clock.
    fn is_desktop_only(&self, monitor: &Monitor) -> bool {
        self.config.is_desktop_only(
            &monitor.model,
            &monitor.instance,
            monitors::count_model(&self.monitors, &monitor.model),
        )
    }

    /// True if this connected monitor must show a clock.
    fn is_selected(&self, monitor: &Monitor) -> bool {
        monitor.stable
            && self.config.is_enabled(
                &monitor.model,
                &monitor.instance,
                monitors::count_model(&self.monitors, &monitor.model),
            )
    }

    fn refresh_monitors(&mut self) {
        self.monitors = monitors::combine(&win::raw_monitors(), &win::display_targets());
        let layout = self
            .monitors
            .iter()
            .map(|m| {
                format!(
                    "[{} | model={} | connector={} | {},{} {}x{} | dpi={} | selected={}]",
                    m.name,
                    if m.stable {
                        m.model.as_str()
                    } else {
                        "(no hardware data)"
                    },
                    m.instance,
                    m.rect.left,
                    m.rect.top,
                    m.rect.width(),
                    m.rect.height(),
                    m.dpi,
                    self.is_selected(m)
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        if layout != self.logged_layout {
            log(&format!("monitors: {layout}"));
            self.logged_layout = layout;
        }
    }

    /// Read the monitor list again and make the clock windows agree with it.
    ///
    /// Rule: a window exists only for a monitor that is connected, has
    /// hardware data, and is selected in the settings.
    fn rebuild(&mut self) {
        self.refresh_monitors();

        // Monitor key and desktop-only choice of each clock that must exist.
        let wanted: Vec<(String, bool)> = self
            .monitors
            .iter()
            .filter(|m| self.is_selected(m))
            .map(|m| (m.runtime_key(), self.is_desktop_only(m)))
            .collect();

        // Directly after a monitor is connected, Windows sometimes has no
        // hardware data for it. No more notification comes when the data is
        // ready, so check again after a short time.
        if self.monitors.iter().any(|m| !m.stable) {
            if self.retries < MAX_RETRIES {
                self.retries += 1;
                win::schedule_retry();
            } else if self.retries == MAX_RETRIES {
                self.retries += 1;
                log("no hardware data for a monitor after all retries");
            }
        } else {
            self.retries = 0;
        }

        // Remove windows of monitors that are gone or not selected, and
        // windows whose desktop-only choice changed. Dropping a window
        // destroys it.
        self.clocks
            .retain(|clock| wanted.contains(&(clock.key.clone(), clock.desktop_only)));

        // Add windows for newly wanted monitors.
        for (key, desktop_only) in &wanted {
            if !self.clocks.iter().any(|clock| clock.key == *key) {
                match ClockWindow::create(*desktop_only) {
                    Ok(window) => self.clocks.push(Clock {
                        key: key.clone(),
                        desktop_only: *desktop_only,
                        window,
                        hidden_for_fullscreen: false,
                        last_report: String::new(),
                        keep_above: None,
                        detected: None,
                    }),
                    Err(error) => log(&format!("cannot create clock window: {error}")),
                }
            }
        }

        // The regular full-screen check runs while a clock exists. With the
        // hide option off it is still necessary: an "always on top"
        // full-screen window would cover the clock.
        win::set_fullscreen_timer(!self.clocks.is_empty());
        self.update_fullscreen();
        self.draw_all();
    }

    /// Check for each clock if a full-screen application is at its position.
    /// Option on: the clock hides. Option off: the clock is kept in front of
    /// an "always on top" full-screen window.
    /// Returns true if the hide state of a clock changed.
    fn update_fullscreen(&mut self) -> bool {
        let mut changed = false;
        if self.clocks.is_empty() {
            win::set_keep_front_timer(false);
            return false;
        }
        let windows = win::visible_windows();
        for clock in &mut self.clocks {
            let Some(monitor) = self.monitors.iter().find(|m| m.runtime_key() == clock.key) else {
                continue;
            };
            if clock.desktop_only {
                // All windows cover a desktop-only clock, full-screen windows
                // too. No hide is necessary. Put it in front of the desktop
                // again (after "Show desktop" or a click on the desktop).
                if clock.hidden_for_fullscreen {
                    clock.hidden_for_fullscreen = false;
                    changed = true;
                }
                clock.keep_above = None;
                clock.detected = None;
                if let Some(text) = clock.window.place_above_desktop() {
                    log(&format!(
                        "desktop only on {}: {text} (check each second)",
                        monitor.name
                    ));
                }
                continue;
            }
            let same_model = monitors::count_model(&self.monitors, &monitor.model);
            let settings =
                self.config
                    .clock_settings(&monitor.model, &monitor.instance, same_model);
            // Per monitor (user decision 2026-12-16).
            let hide_option =
                self.config
                    .is_hide_on_fullscreen(&monitor.model, &monitor.instance, same_model);
            let point = win::clock_point(monitor.rect, monitor.dpi, &settings);
            let found = fullscreen::fullscreen_below(&windows, monitor.rect, point);
            let hide = hide_option && found.is_some();
            // Detailed log (menu option, off at each start): write the windows
            // at the clock position when they change.
            if self.detailed_log {
                let report = format!(
                    "full-screen check on {}: monitor ({},{})-({},{}), point ({},{}), hide option={}, hide={}, windows below: {} | {} | {}",
                    monitor.name,
                    monitor.rect.left,
                    monitor.rect.top,
                    monitor.rect.right,
                    monitor.rect.bottom,
                    point.0,
                    point.1,
                    if hide_option { "on" } else { "off" },
                    hide,
                    fullscreen::describe_below(&windows, point, 3),
                    win::skipped_windows_report(point),
                    win::foreground_report()
                );
                if report != clock.last_report {
                    log(&report);
                    clock.last_report = report;
                }
            }
            // Detection log, with the hide option on and off, so that every
            // start and end of a full-screen window is in the log.
            let detected = found.map(|w| w.class_name.clone());
            if detected != clock.detected {
                let option = if hide_option { "on" } else { "off" };
                match &detected {
                    Some(class) => log(&format!(
                        "full-screen: detected on {} (window class {class}, hide option {option})",
                        monitor.name
                    )),
                    None => log(&format!(
                        "full-screen: ended on {} (hide option {option})",
                        monitor.name
                    )),
                }
                clock.detected = detected;
            }
            if hide != clock.hidden_for_fullscreen {
                clock.hidden_for_fullscreen = hide;
                changed = true;
                match found {
                    Some(window) if hide => log(&format!(
                        "full-screen: hide clock on {} (window class {})",
                        monitor.name, window.class_name
                    )),
                    _ => log(&format!("full-screen: show clock on {}", monitor.name)),
                }
            }
            // Option off: keep the clock in front of an "always on top"
            // full-screen window. A normal full-screen window is already
            // behind the clock.
            let keep_above = match found {
                Some(window) if !hide_option && fullscreen::is_topmost(window) => Some(window),
                _ => None,
            };
            let target = keep_above.map(|w| w.hwnd);
            if target != clock.keep_above {
                if let Some(window) = keep_above {
                    log(&format!(
                        "full-screen: keep clock in front on {} (window class {})",
                        monitor.name, window.class_name
                    ));
                }
                clock.keep_above = target;
            }
            if let Some(target) = clock.keep_above {
                clock.window.place_above(target);
            }
        }
        // The fast check runs only while a clock must stay in front of an
        // "always on top" full-screen window.
        win::set_keep_front_timer(self.clocks.iter().any(|c| c.keep_above.is_some()));
        changed
    }

    /// Put each desktop-only clock back in front of the desktop if a window
    /// change moved it. A line in the log for each move (RELEASE TO-DO:
    /// decide if this line stays, after the M4e test).
    fn place_desktop_clocks(&self, trigger: &str) {
        for clock in self.clocks.iter().filter(|c| c.desktop_only) {
            if let Some(text) = clock.window.place_above_desktop() {
                let name = self
                    .monitors
                    .iter()
                    .find(|m| m.runtime_key() == clock.key)
                    .map_or("?", |m| m.name.as_str());
                log(&format!("desktop only on {name}: {text} ({trigger})"));
            }
        }
    }

    /// Write format problems to the log one time (until they change).
    fn log_format_problems(&mut self, problems: Vec<String>) {
        let mut problems = problems;
        problems.sort();
        problems.dedup();
        let problem = problems.join(", ");
        if problem != self.logged_format_problem {
            if !problem.is_empty() {
                log(&format!(
                    "format: custom {problem}; the regional format is used"
                ));
            }
            self.logged_format_problem = problem;
        }
    }

    /// Draw the current time on all clock windows at their monitor positions.
    fn draw_all(&mut self) {
        let mut problems = Vec::new();
        for clock in &self.clocks {
            let monitor = self.monitors.iter().find(|m| m.runtime_key() == clock.key);
            match monitor {
                Some(_) if clock.hidden_for_fullscreen => clock.window.hide(),
                Some(monitor) => {
                    let settings = self.settings_for(monitor);
                    // Each monitor can have its own date, seconds, and formats.
                    let made = make_clock_text(&settings);
                    problems.extend(made.time_problem);
                    problems.extend(made.date_problem);
                    let text = made.text;
                    if let Err(error) =
                        clock
                            .window
                            .draw(&text, monitor.rect, monitor.dpi, &settings)
                    {
                        clock.window.hide();
                        log(&format!("draw failed on {}: {error}", monitor.name));
                    } else if let Some(target) = clock.keep_above {
                        // The draw puts the clock below the taskbar. Put it
                        // in front of the full-screen window again.
                        clock.window.place_above(target);
                    }
                }
                // No position is known for this window. Never show it.
                None => clock.window.hide(),
            }
        }
        self.log_format_problems(problems);
    }

    /// Set the timer to the start of the next minute.
    fn arm_timer(&self) {
        // A small extra time makes sure that the minute has changed.
        let now = win::local_now();
        // Each second if one clock shows seconds, else each minute.
        let per_second = self
            .monitors
            .iter()
            .filter(|m| self.clocks.iter().any(|c| c.key == m.runtime_key()))
            .map(|m| self.settings_for(m))
            .any(|s| timefmt::seconds_shown(&s.time_format, s.show_seconds));
        win::set_tick_timer(
            timefmt::ms_to_next_tick(now.second(), now.millisecond(), per_second) + 20,
        );
    }

    /// Write the settings file. Tell the user if this is not possible.
    fn save(&mut self) {
        match self.config.save(&self.config_path) {
            Ok(()) => log("settings saved"),
            Err(error) => {
                log(&format!("cannot save settings: {error}"));
                win::message_box(
                    TITLE,
                    &format!("SideClock cannot save the settings.\n\n{error}"),
                );
            }
        }
    }

    /// Change the selection and save it immediately.
    fn set_selection(&mut self, changes: &[(Monitor, bool)]) {
        let mut changed = false;
        for (monitor, enabled) in changes {
            let same_model = monitors::count_model(&self.monitors, &monitor.model);
            if self.config.set_enabled(
                &monitor.model,
                &monitor.instance,
                &monitor.name,
                same_model,
                *enabled,
            ) {
                changed = true;
                log(&format!(
                    "selection: {} (model {}) = {}",
                    monitor.name, monitor.model, enabled
                ));
            }
        }
        if changed {
            self.save();
        }
        // The log line with the monitor list contains the selection.
        self.logged_layout.clear();
    }

    fn menu_items(&self) -> Vec<MenuItem> {
        let mut items = vec![
            MenuItem {
                id: MENU_HEADER,
                label: buildinfo::summary(),
                checked: false,
                enabled: false,
                separator: false,
            },
            separator(),
        ];
        for (index, monitor) in self.monitors.iter().enumerate() {
            items.push(MenuItem {
                id: MENU_MONITOR_BASE + index,
                label: format!("Show clock on {}", monitor.label()),
                checked: self.is_selected(monitor),
                enabled: monitor.stable,
                separator: false,
            });
        }
        items.push(separator());
        items.push(MenuItem {
            id: MENU_SHOW_DATE,
            label: "Show date (default settings)".into(),
            checked: self.config.defaults.show_date,
            enabled: true,
            separator: false,
        });
        // With a custom time format, the pattern decides about seconds.
        let d = &self.config.defaults;
        let custom_time = timefmt::used_time_pattern(&d.time_format).is_some();
        items.push(MenuItem {
            id: MENU_SHOW_SECONDS,
            label: if custom_time {
                "Show seconds (default settings; set by custom time format)".into()
            } else {
                "Show seconds (default settings)".into()
            },
            checked: timefmt::seconds_shown(&d.time_format, d.show_seconds),
            enabled: !custom_time,
            separator: false,
        });
        items.push(separator());
        items.push(MenuItem {
            id: MENU_DETAILED_LOG,
            label: "Detailed log (until exit)".into(),
            checked: self.detailed_log,
            enabled: true,
            separator: false,
        });
        if TEST_ERROR_MENU {
            items.push(MenuItem {
                id: MENU_TEST_ERROR,
                label: "Test: internal error (development)".into(),
                checked: false,
                enabled: true,
                separator: false,
            });
        }
        items.push(MenuItem {
            id: MENU_SETTINGS,
            label: "Settings...".into(),
            checked: false,
            enabled: true,
            separator: false,
        });
        items.push(MenuItem {
            id: MENU_SELECT,
            label: "Ask for each monitor...".into(),
            checked: false,
            enabled: true,
            separator: false,
        });
        items.push(separator());
        items.push(MenuItem {
            id: MENU_EXIT,
            label: "Exit".into(),
            checked: false,
            enabled: true,
            separator: false,
        });
        items
    }
}

/// Clock text for the current time, and the custom formats that Windows
/// cannot use (the regional format is used for them).
pub struct ClockText {
    pub text: String,
    pub time_problem: Option<String>,
    pub date_problem: Option<String>,
}

/// Make the clock text with the settings. Also used for the preview in the
/// settings window, so the preview is always the same as the clock.
pub fn make_clock_text(config: &ClockSettings) -> ClockText {
    let now = win::local_now();
    let mut time_problem = None;
    let mut date_problem = None;

    let time = timefmt::custom_pattern(&config.time_format)
        .and_then(|p| {
            if let Some(reason) = timefmt::pattern_problem(p, PatternKind::Time) {
                time_problem = Some(format!("time format '{p}': {reason}"));
                return None;
            }
            let text = win::format_time(&now, Some(p), true);
            if text.is_none() {
                time_problem = Some(format!("time format '{p}': Windows cannot use it"));
            }
            text
        })
        .or_else(|| win::format_time(&now, None, config.show_seconds))
        .unwrap_or_else(|| "--:--".to_string());

    let date = if config.show_date {
        timefmt::custom_pattern(&config.date_format)
            .and_then(|p| {
                if let Some(reason) = timefmt::pattern_problem(p, PatternKind::Date) {
                    date_problem = Some(format!("date format '{p}': {reason}"));
                    return None;
                }
                let text = win::format_date(&now, Some(p));
                if text.is_none() {
                    date_problem = Some(format!("date format '{p}': Windows cannot use it"));
                }
                text
            })
            .or_else(|| win::format_date(&now, None))
    } else {
        None
    };

    ClockText {
        text: timefmt::clock_text(&time, date.as_deref()),
        time_problem,
        date_problem,
    }
}

/// Short text for the log: the clock settings at start.
fn describe_config(c: &Config) -> String {
    let mut parts = vec![format!(
        "default settings = {}",
        describe_settings(&c.defaults)
    )];
    for m in &c.monitors {
        if m.desktop_only {
            parts.push(format!("{} not always on top", m.name));
        }
        if !m.hide_on_fullscreen {
            parts.push(format!("{} not hidden on full-screen", m.name));
        }
        if let Some(own) = &m.custom {
            parts.push(format!(
                "{} own settings = {}",
                m.name,
                describe_settings(own)
            ));
        }
    }
    if !c.favorite_fonts.is_empty() {
        parts.push(format!("favorite fonts = {}", c.favorite_fonts.join(", ")));
    }
    parts.join("; ")
}

/// Short text for the log: which settings changed.
fn describe_changes(old: &Config, new: &Config) -> String {
    let mut parts = Vec::new();
    if old.defaults != new.defaults {
        parts.push(format!(
            "default settings = {}",
            describe_settings(&new.defaults)
        ));
    }
    for m in &new.monitors {
        let before = old
            .monitors
            .iter()
            .find(|o| o.model == m.model && o.instance == m.instance);
        if before.map(|b| b.enabled) != Some(m.enabled) {
            parts.push(format!("show clock on {} = {}", m.name, m.enabled));
        }
        if before.map_or(m.desktop_only, |b| b.desktop_only != m.desktop_only) {
            parts.push(format!("always on top on {} = {}", m.name, !m.desktop_only));
        }
        if before.map_or(!m.hide_on_fullscreen, |b| {
            b.hide_on_fullscreen != m.hide_on_fullscreen
        }) {
            parts.push(format!(
                "hide on full-screen on {} = {}",
                m.name, m.hide_on_fullscreen
            ));
        }
        if before.map(|b| &b.custom) != Some(&m.custom) {
            match &m.custom {
                Some(c) => parts.push(format!(
                    "{} own settings = {}",
                    m.name,
                    describe_settings(c)
                )),
                None => parts.push(format!("{} uses default settings", m.name)),
            }
        }
    }
    if old.favorite_fonts != new.favorite_fonts {
        parts.push(format!(
            "favorite fonts = {}",
            new.favorite_fonts.join(", ")
        ));
    }
    if parts.is_empty() {
        "other".into()
    } else {
        parts.join("; ")
    }
}

fn describe_settings(s: &ClockSettings) -> String {
    let position = format!(
        "{:?} {:?}, offset x={} y={}, text {:?}",
        s.vertical, s.horizontal, s.offset_x, s.offset_y, s.text_align
    )
    .to_lowercase();
    format!(
        "{position}, font '{}' {} pt, color {} on {} at {} %, date={}, seconds={}, time format '{}', date format '{}'",
        s.font,
        s.font_size,
        s.text_color.to_hex(),
        s.background_color.to_hex(),
        s.background_opacity,
        s.show_date,
        s.show_seconds,
        s.time_format,
        s.date_format
    )
}

fn separator() -> MenuItem {
    MenuItem {
        id: 0,
        label: String::new(),
        checked: false,
        enabled: false,
        separator: true,
    }
}
