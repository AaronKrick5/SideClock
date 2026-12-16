//! Start-up rules of the clock program (build M5): one running program,
//! self-restart after an internal error, start at sign-in, health log.
//! No Windows calls. All functions have tests.

/// Start of the title of the hidden controller window. The title also has
/// the version and the program file, so that a second start can see which
/// program runs.
const TITLE_START: &str = "SideClock ";

/// Most restarts after an internal error in `RESTART_WINDOW_SECONDS`
/// (user decision 2026-12-16).
pub const MAX_RESTARTS: usize = 3;
pub const RESTART_WINDOW_SECONDS: u64 = 600;

/// Title of the controller window: `SideClock <version> <program file>`.
pub fn controller_title(version: &str, exe: &str) -> String {
    format!("{TITLE_START}{version} {exe}")
}

/// The program that already runs, as read from its controller window title.
#[derive(Debug, PartialEq, Eq)]
pub enum Running {
    /// The same version from the same program file.
    Same,
    /// A different version or program file. Builds before M5 have no
    /// version in the title: then `version` is "an older build".
    Different { version: String, exe: String },
}

/// Compare the running program with this one.
pub fn compare(title: &str, version: &str, exe: &str) -> Running {
    let rest = title.strip_prefix(TITLE_START).unwrap_or("");
    match rest.split_once(' ') {
        Some((v, path)) if !v.is_empty() && !path.is_empty() => {
            if v == version && path.eq_ignore_ascii_case(exe) {
                Running::Same
            } else {
                Running::Different {
                    version: v.to_string(),
                    exe: path.to_string(),
                }
            }
        }
        _ => Running::Different {
            version: "an older build".into(),
            exe: "unknown program file".into(),
        },
    }
}

/// Restart times (seconds since 1970) from the text of the restart file,
/// one number on each line. Lines that are not numbers are ignored.
pub fn parse_restarts(text: &str) -> Vec<u64> {
    text.lines().filter_map(|l| l.trim().parse().ok()).collect()
}

/// Decide about a restart after an internal error. Returns the restart
/// times to save (old times removed) if a restart is allowed, else None.
pub fn restart_allowed(history: &[u64], now: u64) -> Option<Vec<u64>> {
    let mut recent: Vec<u64> = history
        .iter()
        .copied()
        .filter(|&t| t <= now && now - t < RESTART_WINDOW_SECONDS)
        .collect();
    if recent.len() >= MAX_RESTARTS {
        return None;
    }
    recent.push(now);
    Some(recent)
}

/// Text of the restart file.
pub fn format_restarts(times: &[u64]) -> String {
    times.iter().map(|t| format!("{t}\n")).collect()
}

/// Value of the "Run" registry entry: the program file in quotes.
pub fn run_command(exe: &str) -> String {
    format!("\"{exe}\"")
}

/// State of the start at sign-in (FR-28).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartAtSignIn {
    Off,
    On,
    /// The "Run" entry exists, but the user turned it off in Task Manager
    /// (Startup apps). Windows then does not start the program.
    OffInTaskManager,
}

/// True if the Task Manager value (`StartupApproved\Run`) says "off".
/// The first byte is odd (3) for off and even (2 or 6) for on.
pub fn turned_off_in_task_manager(data: &[u8]) -> bool {
    data.first().is_some_and(|b| b & 1 == 1)
}

/// Program state for the hourly health line (FR RL-2, one-week run).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Health {
    /// Physical memory in use (working set), bytes.
    pub working_set: u64,
    /// Private memory (commit), bytes.
    pub private: u64,
    pub gdi_objects: u32,
    pub user_objects: u32,
    pub handles: u32,
}

/// One log line, for example
/// `health: up 1 d 02:03, memory 5.2 MB (private 3.1 MB), GDI 41, USER 23, handles 180`.
pub fn health_line(h: &Health, uptime_seconds: u64) -> String {
    let mb = |b: u64| b as f64 / (1024.0 * 1024.0);
    let days = uptime_seconds / 86_400;
    let hours = (uptime_seconds % 86_400) / 3600;
    let minutes = (uptime_seconds % 3600) / 60;
    format!(
        "health: up {days} d {hours:02}:{minutes:02}, memory {:.1} MB (private {:.1} MB), GDI {}, USER {}, handles {}",
        mb(h.working_set),
        mb(h.private),
        h.gdi_objects,
        h.user_objects,
        h.handles
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Tools\SideClock\SideClock.exe";

    #[test]
    fn same_program_is_found() {
        let title = controller_title("0.5.0", EXE);
        assert_eq!(compare(&title, "0.5.0", EXE), Running::Same);
        // Windows file names: case does not matter.
        let lower = EXE.to_lowercase();
        assert_eq!(compare(&title, "0.5.0", &lower), Running::Same);
    }

    #[test]
    fn other_version_or_file_is_different() {
        let title = controller_title("0.5.0", EXE);
        assert_eq!(
            compare(&title, "0.5.1", EXE),
            Running::Different {
                version: "0.5.0".into(),
                exe: EXE.into()
            }
        );
        let other = r"C:\Users\me\Downloads\SideClock.exe";
        assert!(matches!(
            compare(&title, "0.5.0", other),
            Running::Different { .. }
        ));
        // A path with spaces stays whole.
        let spaced = r"C:\Program Files\SideClock\SideClock.exe";
        let title = controller_title("0.5.0", spaced);
        assert_eq!(compare(&title, "0.5.0", spaced), Running::Same);
    }

    #[test]
    fn build_before_m5_is_an_older_build() {
        // Up to M4h the title was only "SideClock".
        assert_eq!(
            compare("SideClock", "0.5.0", EXE),
            Running::Different {
                version: "an older build".into(),
                exe: "unknown program file".into()
            }
        );
    }

    #[test]
    fn at_most_three_restarts_in_ten_minutes() {
        let now = 1_000_000;
        let first = restart_allowed(&[], now).unwrap();
        assert_eq!(first, vec![now]);
        let history = vec![now - 500, now - 300, now - 100];
        assert_eq!(restart_allowed(&history, now), None);
        // Older than ten minutes: no longer counted, and removed.
        let history = vec![now - 700, now - 300, now - 100];
        assert_eq!(
            restart_allowed(&history, now),
            Some(vec![now - 300, now - 100, now])
        );
        // A time in the future (clock changed) is not counted.
        assert_eq!(restart_allowed(&[now + 50], now), Some(vec![now]));
    }

    #[test]
    fn restart_file_round_trip() {
        let times = vec![10, 20, 30];
        assert_eq!(parse_restarts(&format_restarts(&times)), times);
        assert_eq!(parse_restarts("x\n5\n\n 7 \n"), vec![5, 7]);
    }

    #[test]
    fn run_command_quotes_the_path() {
        assert_eq!(
            run_command(r"C:\Program Files\SideClock\SideClock.exe"),
            r#""C:\Program Files\SideClock\SideClock.exe""#
        );
    }

    #[test]
    fn task_manager_value() {
        assert!(turned_off_in_task_manager(&[3, 0, 0, 0]));
        assert!(!turned_off_in_task_manager(&[2, 0, 0, 0]));
        assert!(!turned_off_in_task_manager(&[6, 0, 0, 0]));
        assert!(!turned_off_in_task_manager(&[]));
    }

    #[test]
    fn health_line_text() {
        let h = Health {
            working_set: 5 * 1024 * 1024 + 200 * 1024,
            private: 3 * 1024 * 1024,
            gdi_objects: 41,
            user_objects: 23,
            handles: 180,
        };
        assert_eq!(
            health_line(&h, 86_400 + 2 * 3600 + 3 * 60 + 59),
            "health: up 1 d 02:03, memory 5.2 MB (private 3.0 MB), GDI 41, USER 23, handles 180"
        );
    }
}
