//! The clock application: state and reactions to events.
//! This module contains no `unsafe` code.

use crate::buildinfo;
use crate::config::{self, ClockSettings, Config, Loaded};
use crate::fullscreen;
use crate::geometry;
use crate::instance::{self, Running, StartAtSignIn};
use crate::logging;
use crate::monitors::{self, Monitor};
use crate::timefmt::{self, PatternKind};
use crate::update;
use crate::win::{self, ClockWindow, Event, MenuItem};
use std::cell::RefCell;
use std::path::PathBuf;

const TITLE: &str = "SideClock";
const MENU_EXIT: usize = 1;
// Id 2 was "Ask for each monitor" (Settings > System > Initial setup since M5b).
const MENU_HEADER: usize = 3;
// Id 4 was the full-screen option for all clocks (per monitor since M4f).
// Id 5 was the detailed log (Settings > System > General > Developer logs since M5b).
const MENU_SHOW_DATE: usize = 6;
const MENU_SHOW_SECONDS: usize = 7;
const MENU_SETTINGS: usize = 8;
const MENU_CHECK_UPDATES: usize = 10;
const MENU_LOCK_POSITION: usize = 11;
const MENU_MONITOR_BASE: usize = 100;
/// Click-through items, one per monitor with a clock (build P1).
const MENU_CLICK_THROUGH_BASE: usize = 200;
/// Distance offset from the bottom edge that puts the clock above the Windows
/// 11 taskbar (48 px at 100 % scaling), and the default distance (build P1,
/// user decisions 2026-12-19).
const ABOVE_TASKBAR_OFFSET: i32 = 50;
const BELOW_TASKBAR_OFFSET: i32 = 10;
/// A clock dropped this close to the middle of the monitor (1/96 inch) is
/// centered.
const CENTER_SNAP: i32 = 16;
/// Number of extra checks (one each second) when Windows gives no hardware
/// data for a monitor.
const MAX_RETRIES: u32 = 30;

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
    /// Last custom format problem written to the log, so that the same
    /// problem is written only one time.
    logged_format_problem: String,
    /// Start time of this program, for the health line.
    started: std::time::Instant,
    /// Newer release found by the update check, not installed yet.
    update_offer: Option<update::Release>,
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

/// True after the first internal error of this program.
static PANIC_SEEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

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
        // A panic inside a Windows callback is followed by a second panic
        // ("cannot unwind") before the program stops. Only the first one
        // counts and restarts (M5a test: one error gave two restarts).
        if PANIC_SEEN.swap(true, std::sync::atomic::Ordering::SeqCst) {
            log(&format!(
                "internal error (follow-up, no second restart): {info}"
            ));
            return;
        }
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

/// First update check after start (one minute).
const UPDATE_FIRST_CHECK_MS: u32 = 60_000;

/// Name of the file with the time of the last successful update check.
const UPDATE_CHECK_FILE: &str = "update-check.txt";

/// Result of a background update task, for the message loop.
enum UpdateOutcome {
    Found {
        release: update::Release,
        manual: bool,
    },
    UpToDate {
        latest: String,
        manual: bool,
    },
    CheckFailed {
        error: String,
        manual: bool,
    },
    Installed {
        tag: String,
    },
    InstallFailed {
        error: String,
        page: String,
    },
}

static UPDATE_RESULT: std::sync::Mutex<Option<UpdateOutcome>> = std::sync::Mutex::new(None);
static UPDATE_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// True while the initial setup questions are open. The automatic update
/// check waits until the user has answered (timers still run in a message box).
static SETUP_OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Automatic check: only when on in the settings and a week has passed.
fn maybe_check_for_update() {
    if SETUP_OPEN.load(std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let on = with_app(|app| app.config.check_updates).unwrap_or(false);
    if !on {
        return;
    }
    let last = std::fs::read_to_string(config::data_dir().join(UPDATE_CHECK_FILE))
        .ok()
        .and_then(|t| update::parse_last_check(&t));
    if update::check_due(last, now_seconds()) {
        start_update_check(false);
    }
}

/// Ask GitHub for the newest release, in a background thread.
fn start_update_check(manual: bool) {
    if UPDATE_BUSY.swap(true, std::sync::atomic::Ordering::SeqCst) {
        if manual {
            win::message_box(TITLE, "An update check or download is already running.");
        }
        return;
    }
    log(&format!(
        "update: check started ({})",
        if manual { "menu" } else { "weekly" }
    ));
    std::thread::spawn(move || {
        let outcome = match check_latest_release() {
            Ok(release) => {
                let _ = std::fs::write(
                    config::data_dir().join(UPDATE_CHECK_FILE),
                    now_seconds().to_string(),
                );
                let current = update::Version::parse(buildinfo::VERSION);
                if current.is_some_and(|c| release.version.is_newer_than(&c)) {
                    UpdateOutcome::Found { release, manual }
                } else {
                    UpdateOutcome::UpToDate {
                        latest: release.tag,
                        manual,
                    }
                }
            }
            Err(error) => UpdateOutcome::CheckFailed { error, manual },
        };
        finish_update_task(outcome);
    });
}

fn check_latest_release() -> Result<update::Release, String> {
    let data = win::https_get(update::LATEST_RELEASE_URL, 1024 * 1024)?;
    let text = String::from_utf8(data).map_err(|_| "release data is not text".to_string())?;
    update::parse_release(&text, buildinfo::ARCH)
}

fn finish_update_task(outcome: UpdateOutcome) {
    if let Ok(mut slot) = UPDATE_RESULT.lock() {
        *slot = Some(outcome);
    }
    UPDATE_BUSY.store(false, std::sync::atomic::Ordering::SeqCst);
    win::post_update_result();
}

fn handle_update_result() {
    let Some(outcome) = UPDATE_RESULT.lock().ok().and_then(|mut slot| slot.take()) else {
        return;
    };
    match outcome {
        UpdateOutcome::Found { release, manual } => {
            log(&format!(
                "update: {} is available (this is {})",
                release.tag,
                buildinfo::VERSION
            ));
            let tag = release.tag.clone();
            with_app(|app| app.update_offer = Some(release));
            if manual {
                offer_update();
            } else if !win::tray_balloon(
                &format!("SideClock {tag} is available"),
                "Click here to update.",
            ) {
                log("update: tray balloon not shown");
            }
        }
        UpdateOutcome::UpToDate { latest, manual } => {
            log(&format!(
                "update: no newer version (newest release {latest}, this is {})",
                buildinfo::VERSION
            ));
            if manual {
                win::message_box(
                    TITLE,
                    &format!("SideClock {} is up to date.", buildinfo::VERSION),
                );
            }
        }
        UpdateOutcome::CheckFailed { error, manual } => {
            log(&format!("update: check failed: {error}"));
            if manual {
                win::message_box(TITLE, &format!("The update check did not work.\n\n{error}"));
            }
        }
        UpdateOutcome::Installed { tag } => {
            log(&format!("update: {tag} is in place, restarting"));
            let started = std::env::current_exe().and_then(|exe| {
                std::process::Command::new(exe)
                    .arg(crate::UPDATED_ARGUMENT)
                    .spawn()
            });
            // The settings window runs the old program file: close it too.
            close_settings_windows();
            match started {
                Ok(_) => win::quit(),
                Err(error) => {
                    log(&format!("update: restart failed: {error}"));
                    win::message_box(
                        TITLE,
                        "The update is installed. Start SideClock again to use it.",
                    );
                    win::quit();
                }
            }
        }
        UpdateOutcome::InstallFailed { error, page } => {
            log(&format!("update: install failed: {error}"));
            let question = format!(
                "The update was not installed.\n\n{error}\n\n\
                 Open the release page to download it yourself?"
            );
            if win::ask_yes_no(TITLE, &question) {
                win::open_url(&page);
            }
        }
    }
}

/// Ask the user to install the update that was found (balloon click or menu).
fn offer_update() {
    let Some(release) = with_app(|app| app.update_offer.clone()).flatten() else {
        return;
    };
    let question = format!(
        "SideClock {} is available. You have {}.\n\n\
         Download and install it now? SideClock restarts after the update. \
         Your settings stay.\n\nRelease notes: {}",
        release.tag,
        buildinfo::VERSION,
        release.page
    );
    if !win::ask_yes_no(TITLE, &question) {
        log(&format!("update: {} not installed now (user)", release.tag));
        return;
    }
    if UPDATE_BUSY.swap(true, std::sync::atomic::Ordering::SeqCst) {
        win::message_box(TITLE, "An update check or download is already running.");
        return;
    }
    log(&format!("update: download of {} started", release.tag));
    std::thread::spawn(move || {
        let outcome = match install_release(&release) {
            Ok(()) => UpdateOutcome::Installed { tag: release.tag },
            Err(error) => UpdateOutcome::InstallFailed {
                error,
                page: release.page,
            },
        };
        finish_update_task(outcome);
    });
}

/// Download the program file, check its SHA-256, and put it in place.
fn install_release(release: &update::Release) -> Result<(), String> {
    let list = win::https_get(&release.checksum_url, 64 * 1024)?;
    let list = String::from_utf8_lossy(&list);
    let asset = update::program_asset(buildinfo::ARCH);
    let expected = update::expected_hash(&list, asset)
        .ok_or_else(|| format!("{} has no value for {asset}", update::CHECKSUM_FILE))?;
    let data = win::https_get(&release.program_url, update::MAX_PROGRAM_BYTES)?;
    if !update::program_ok(&data, &expected) {
        return Err("the downloaded file does not match its SHA-256 value".into());
    }
    let program = std::env::current_exe().map_err(|e| format!("program file not found: {e}"))?;
    update::replace_file(&program, &data)
}

/// After an update: delete the old program file (`.exe.old`).
fn remove_old_program_file() {
    let Ok(program) = std::env::current_exe() else {
        return;
    };
    let old = update::old_file(&program);
    for _ in 0..20 {
        if !old.exists() || std::fs::remove_file(&old).is_ok() {
            log("update: old program file removed");
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    log(&format!(
        "update: old program file not removed: {}",
        old.display()
    ));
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
pub fn run(restarted: bool, updated: bool) {
    let log_path = config::data_dir().join("sideclock.log");
    // After a self-restart or an update the old program can still be
    // ending: wait for it.
    let restarted = restarted || updated;
    let wait = if restarted { RESTART_WAIT_MS } else { 0 };
    let previous_ended_without_exit = match win::acquire_instance(wait) {
        Ok(win::InstanceLock::Acquired {
            previous_ended_without_exit,
        }) => previous_ended_without_exit,
        Ok(win::InstanceLock::Busy) => {
            // The running clock program owns the log size check.
            logging::init_shared(log_path.clone());
            if restarted {
                // Another SideClock runs (for example a second restart).
                log("start: restart not needed, a SideClock already runs");
                return;
            }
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
    if updated {
        log(&format!("start: updated to version {}", buildinfo::VERSION));
        remove_old_program_file();
    } else if restarted {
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
            logged_format_problem: String::new(),
            started: std::time::Instant::now(),
            update_offer: None,
        });
    });
    log_health();
    win::start_health_timer();
    // First update check one minute after start, then hourly with the
    // health line; each runs only when a week has passed (user decision
    // 2026-12-16).
    win::schedule_update_check(UPDATE_FIRST_CHECK_MS);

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

/// Close an open settings window, so that no SideClock process stays after
/// "Exit" (user report 2026-12-17: the folder could not be renamed). Not used
/// when the settings window itself ends the clock ("Remove SideClock").
fn close_settings_windows() {
    let asked = win::close_settings_windows();
    if asked > 0 {
        log(&format!("exit: settings window asked to close ({asked})"));
    }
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
        Event::Health => {
            log_health();
            maybe_check_for_update();
        }
        Event::UpdateCheckTime => maybe_check_for_update(),
        Event::UpdateResult => handle_update_result(),
        Event::BalloonClick => offer_update(),
        Event::Foreground => {
            with_app(|app| app.place_desktop_clocks("foreground change"));
        }
        Event::Menu => show_menu(),
        Event::DragEnd(hwnd) => {
            with_app(|app| app.finish_drag(hwnd));
        }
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
            close_settings_windows();
            win::quit();
        }
        MENU_SETTINGS => open_settings_window("from menu"),
        MENU_LOCK_POSITION => {
            with_app(|app| {
                app.config.position_locked = !app.config.position_locked;
                log(&format!(
                    "option: lock position = {}",
                    app.config.position_locked
                ));
                app.save();
                app.draw_all();
            });
        }
        id if (MENU_CLICK_THROUGH_BASE..MENU_CLICK_THROUGH_BASE + 100).contains(&id) => {
            if let Some(monitor) = monitors.get(id - MENU_CLICK_THROUGH_BASE) {
                with_app(|app| {
                    let same_model = monitors::count_model(&app.monitors, &monitor.model);
                    let on =
                        !app.config
                            .is_click_through(&monitor.model, &monitor.instance, same_model);
                    if app.config.set_click_through(
                        &monitor.model,
                        &monitor.instance,
                        &monitor.name,
                        same_model,
                        on,
                    ) {
                        log(&format!("option: click-through on {} = {on}", monitor.name));
                        app.save();
                    }
                    app.draw_all();
                });
            }
        }
        MENU_CHECK_UPDATES => start_update_check(true),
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
        id if (MENU_MONITOR_BASE..MENU_CLICK_THROUGH_BASE).contains(&id) => {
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

/// Initial setup: at first start, and from the "Initial setup" button in the
/// settings window (user decision 2026-12-16). Asks for each monitor if it
/// gets a clock, then about the start at sign-in and the weekly update check.
fn ask_selection() {
    SETUP_OPEN.store(true, std::sync::atomic::Ordering::SeqCst);
    ask_setup_questions();
    SETUP_OPEN.store(false, std::sync::atomic::Ordering::SeqCst);
}

fn ask_setup_questions() {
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

    // Then the clock above or below the taskbar (build P1).
    ask_taskbar_position();

    // Then the start at sign-in (user decision 2026-12-16).
    let yes = win::ask_yes_no(
        TITLE,
        "Start SideClock automatically when you sign in to Windows?\n\n\
         You can change this later in Settings > System > General.",
    );
    match win::set_start_at_sign_in(yes) {
        Ok(()) => log(&format!(
            "start at sign-in: set to {yes} in the initial setup"
        )),
        Err(error) => log(&format!("start at sign-in: {error}")),
    }

    // Then the weekly update check (user decision 2026-12-17: SignPath
    // Foundation rule, a connection the user did not choose must be shown at
    // installation and can be turned off).
    let yes = win::ask_yes_no(
        TITLE,
        "Check GitHub for a new SideClock version once a week?\n\n\
         SideClock sends no personal data. GitHub sees your IP address, as with \
         any web page. Updates install only after your OK.\n\n\
         You can change this later in Settings > System > General.",
    );
    with_app(|app| {
        app.config.check_updates = yes;
        app.save();
    });
    log(&format!(
        "update check: weekly check set to {yes} in the initial setup"
    ));
}

/// Initial setup (build P1, user decisions 2026-12-19): if the taskbar hides
/// automatically, ask if the clock goes above the taskbar (offset 50) or
/// below it (offset 10, the taskbar covers it when in view). If the taskbar
/// is always in view, the clock goes above it without a question (it would
/// always be covered). Changes the default settings only.
fn ask_taskbar_position() {
    let Some((vertical, current)) =
        with_app(|app| (app.config.defaults.vertical, app.config.defaults.offset_y))
    else {
        return;
    };
    if vertical != config::VerticalEdge::Bottom {
        log("taskbar question: not asked, the default position is at the top edge");
        return;
    }
    let auto_hide = win::taskbar_auto_hide();
    let offset = if auto_hide {
        let above = win::ask_yes_no(
            TITLE,
            "The Windows taskbar is set to hide automatically.\n\n\
             Put the clock above the taskbar?\n\n\
             Yes = above the taskbar (50 px from the bottom edge). The clock stays in \
             view when the taskbar slides up.\n\
             No = at the bottom edge (10 px). The taskbar covers the clock when it \
             slides up.\n\n\
             You can change this later in Settings > Position.",
        );
        if above {
            ABOVE_TASKBAR_OFFSET
        } else {
            BELOW_TASKBAR_OFFSET
        }
    } else if current >= ABOVE_TASKBAR_OFFSET {
        log(&format!(
            "taskbar question: taskbar always in view, distance {current} kept (above the taskbar)"
        ));
        return;
    } else {
        ABOVE_TASKBAR_OFFSET
    };
    with_app(|app| {
        app.config.defaults.offset_y = offset;
        app.save();
        app.draw_all();
    });
    log(&format!(
        "taskbar question: auto-hide {}, distance from the bottom edge set to {offset} (default settings)",
        if auto_hide { "on" } else { "off (not asked)" }
    ));
}

impl App {
    /// Move a clock to where the user dropped it (build P1): save the new
    /// position as edge, side, and distances. The clock's own settings
    /// change. A clock that uses the default settings gets own settings,
    /// except when it is on the only monitor: then the default settings
    /// change (user decision 2026-12-19).
    fn finish_drag(&mut self, hwnd: isize) {
        let Some(clock) = self.clocks.iter().find(|c| c.window.handle() == hwnd) else {
            return;
        };
        let Some(monitor) = self
            .monitors
            .iter()
            .find(|m| m.runtime_key() == clock.key)
            .cloned()
        else {
            return;
        };
        let Some(rect) = clock.window.rect() else {
            return;
        };
        let same_model = monitors::count_model(&self.monitors, &monitor.model);
        let own = self
            .config
            .custom_settings(&monitor.model, &monitor.instance, same_model)
            .cloned();
        let old_x = own.as_ref().unwrap_or(&self.config.defaults).offset_x;
        let (vertical, horizontal, offset_x, offset_y) = geometry::placement_from_window(
            monitor.rect,
            rect,
            monitor.dpi,
            geometry::scale(CENTER_SNAP, monitor.dpi),
            old_x,
        );
        let apply = |s: &mut ClockSettings| {
            s.vertical = vertical;
            s.horizontal = horizontal;
            s.offset_x = offset_x;
            s.offset_y = offset_y;
        };
        let target = match own {
            Some(mut s) => {
                apply(&mut s);
                self.config.set_custom(
                    &monitor.model,
                    &monitor.instance,
                    &monitor.name,
                    same_model,
                    Some(s),
                );
                "own settings"
            }
            None if self.monitors.len() == 1 => {
                apply(&mut self.config.defaults);
                "default settings (only monitor)"
            }
            None => {
                let mut s = self.config.defaults.clone();
                apply(&mut s);
                self.config.set_custom(
                    &monitor.model,
                    &monitor.instance,
                    &monitor.name,
                    same_model,
                    Some(s),
                );
                "own settings (new, from the default settings)"
            }
        };
        let place = format!("{vertical:?} {horizontal:?}").to_lowercase();
        log(&format!(
            "position: clock on {} moved with the mouse to ({},{}): {place}, offset x={offset_x} y={offset_y}, saved in {target}",
            monitor.name, rect.left, rect.top,
        ));
        self.save();
        self.update_fullscreen();
        self.draw_all();
    }

    /// Click-through in effect for the clock on this monitor: the saved
    /// choice, but never while the position is unlocked (build P1).
    fn click_through_active(&self, monitor: &Monitor) -> bool {
        self.config.position_locked
            && self.config.is_click_through(
                &monitor.model,
                &monitor.instance,
                monitors::count_model(&self.monitors, &monitor.model),
            )
    }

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
                if let Some(text) = clock.window.place_above_desktop()
                    && self.config.developer_log
                {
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
            if self.config.developer_log {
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
    /// change moved it. With developer logs on: a line for each move.
    fn place_desktop_clocks(&self, trigger: &str) {
        for clock in self.clocks.iter().filter(|c| c.desktop_only) {
            if let Some(text) = clock.window.place_above_desktop()
                && self.config.developer_log
            {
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
        // Position lock and click-through (build P1).
        win::set_drag_allowed(!self.config.position_locked);
        for clock in &self.clocks {
            let monitor = self.monitors.iter().find(|m| m.runtime_key() == clock.key);
            if let Some(monitor) = monitor {
                clock
                    .window
                    .set_click_through(self.click_through_active(monitor));
            }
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
            id: MENU_LOCK_POSITION,
            label: "Lock position".into(),
            checked: self.config.position_locked,
            enabled: true,
            separator: false,
        });
        // Click-through per monitor with a clock (user decision 2026-12-19).
        for (index, monitor) in self.monitors.iter().enumerate() {
            if !self.is_selected(monitor) || index >= 100 {
                continue;
            }
            let on = self.config.is_click_through(
                &monitor.model,
                &monitor.instance,
                monitors::count_model(&self.monitors, &monitor.model),
            );
            let label = if self.config.position_locked {
                format!("Click-through on {}", monitor.label())
            } else {
                format!(
                    "Click-through on {} (off while the position is unlocked)",
                    monitor.label()
                )
            };
            items.push(MenuItem {
                id: MENU_CLICK_THROUGH_BASE + index,
                label,
                checked: on,
                enabled: true,
                separator: false,
            });
        }
        items.push(separator());
        items.push(MenuItem {
            id: MENU_SETTINGS,
            label: "Settings...".into(),
            checked: false,
            enabled: true,
            separator: false,
        });
        items.push(MenuItem {
            id: MENU_CHECK_UPDATES,
            label: "Check for updates...".into(),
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
                // `W` / `WW` is SideClock's week code: put the number in first.
                let pattern = if timefmt::pattern_has_week(p) {
                    let week =
                        timefmt::week_number(now.year(), now.month(), now.day(), win::week_rule());
                    timefmt::with_week(p, week)
                } else {
                    p.to_string()
                };
                let text = win::format_date(&now, Some(&pattern));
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
        if m.click_through {
            parts.push(format!("{} click-through", m.name));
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
    if c.developer_log {
        parts.push("developer logs on".into());
    }
    if !c.position_locked {
        parts.push("position unlocked".into());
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
        if before.map_or(m.click_through, |b| b.click_through != m.click_through) {
            parts.push(format!("click-through on {} = {}", m.name, m.click_through));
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
    if old.check_updates != new.check_updates {
        parts.push(format!("check for updates weekly = {}", new.check_updates));
    }
    if old.developer_log != new.developer_log {
        parts.push(format!("developer logs = {}", new.developer_log));
    }
    if old.position_locked != new.position_locked {
        parts.push(format!("lock position = {}", new.position_locked));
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
