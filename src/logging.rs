//! A small log file to help find the cause of problems.
//! The file has a size limit. When the limit is reached, the old file is
//! kept as one backup and a new file is started. The clock program checks
//! the size at start and while it runs (build M5); the settings window
//! never renames the file.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

const MAX_BYTES: u64 = 512 * 1024;

/// The size is checked after this number of lines while the program runs.
const CHECK_EVERY: u32 = 200;

static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();
/// True in the clock program: it owns the size check.
static OWNER: AtomicBool = AtomicBool::new(false);
static WRITES: AtomicU32 = AtomicU32::new(0);

/// Set the log file. Call one time at start.
pub fn init(path: PathBuf) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    rotate_if_large(&path, MAX_BYTES);
    OWNER.store(true, Ordering::Relaxed);
    let _ = LOG_PATH.set(path);
}

/// Set the log file without the size check. For the settings window and a
/// second start: the running clock program owns the size check, and two
/// programs must not rename the same file.
pub fn init_shared(path: PathBuf) {
    let _ = LOG_PATH.set(path);
}

/// Keep a file that is larger than `limit` as the one backup
/// (`.log.old`, an older backup is replaced). Returns true if it was moved.
fn rotate_if_large(path: &Path, limit: u64) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() > limit)
        && fs::rename(path, path.with_extension("log.old")).is_ok()
}

/// True after "Remove SideClock": no more lines, so that no file is made
/// again in the deleted folder.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// Stop writing to the log (after "Remove SideClock").
pub fn stop() {
    STOPPED.store(true, Ordering::Relaxed);
}

/// Write one line. Errors are ignored: a log problem must not stop the clock.
pub fn log(timestamp: &str, text: &str) {
    if STOPPED.load(Ordering::Relaxed) {
        return;
    }
    let Some(path) = LOG_PATH.get() else { return };
    if OWNER.load(Ordering::Relaxed) {
        let count = WRITES.fetch_add(1, Ordering::Relaxed) + 1;
        if count.is_multiple_of(CHECK_EVERY) {
            rotate_if_large(path, MAX_BYTES);
        }
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{timestamp} {text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_file_becomes_the_backup() {
        let dir = std::env::temp_dir().join(format!("sideclock-log-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sideclock.log");
        fs::write(&path, "small").unwrap();
        assert!(!rotate_if_large(&path, 100));
        fs::write(&path, "x".repeat(150)).unwrap();
        fs::write(dir.join("sideclock.log.old"), "older backup").unwrap();
        assert!(rotate_if_large(&path, 100));
        assert!(!path.exists());
        assert_eq!(
            fs::read_to_string(dir.join("sideclock.log.old"))
                .unwrap()
                .len(),
            150
        );
        // No file: nothing happens.
        assert!(!rotate_if_large(&path, 100));
        let _ = fs::remove_dir_all(&dir);
    }
}
