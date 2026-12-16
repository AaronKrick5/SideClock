//! Update check rules (build M6): which release is newer, which file to
//! download, and how to check it. No Windows calls. All functions have tests.
//!
//! The program checks the newest GitHub release once a week (user decision
//! 2026-12-16). An update is the program file of the release for this
//! processor type, checked against the SHA-256 list of the release.

use sha2::{Digest, Sha256};

/// GitHub interface address of the newest release (pre-releases excluded).
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/AaronKrick5/SideClock/releases/latest";

/// Only files from the releases of this repository are downloaded.
const DOWNLOAD_PREFIX: &str = "https://github.com/AaronKrick5/SideClock/releases/download/";

/// Name of the SHA-256 list in each release.
pub const CHECKSUM_FILE: &str = "SHA256SUMS.txt";

/// Time between two automatic checks (one week).
pub const CHECK_INTERVAL_SECONDS: u64 = 7 * 24 * 3600;

/// Largest program file that is accepted (protection against a wrong file).
pub const MAX_PROGRAM_BYTES: usize = 64 * 1024 * 1024;

/// A version number `major.minor.patch`, with an optional pre-release part
/// (for example `1.0.0-rc.1`). A pre-release is older than the release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    numbers: [u64; 3],
    pre: Option<String>,
}

impl Version {
    /// Read `1.2.3`, `v1.2.3`, or `1.2.3-rc.1`.
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim().trim_start_matches('v');
        let (main, pre) = match text.split_once('-') {
            Some((m, p)) if !p.is_empty() => (m, Some(p.to_string())),
            Some(_) => return None,
            None => (text, None),
        };
        let parts: Vec<u64> = main
            .split('.')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        let numbers: [u64; 3] = parts.try_into().ok()?;
        Some(Version { numbers, pre })
    }

    /// True if `self` is newer than `other`.
    pub fn is_newer_than(&self, other: &Version) -> bool {
        match self.numbers.cmp(&other.numbers) {
            std::cmp::Ordering::Greater => true,
            std::cmp::Ordering::Less => false,
            std::cmp::Ordering::Equal => match (&self.pre, &other.pre) {
                (None, Some(_)) => true,
                (Some(a), Some(b)) => compare_pre(a, b) == std::cmp::Ordering::Greater,
                _ => false,
            },
        }
    }
}

/// Compare pre-release parts by their dot-separated pieces: numbers as
/// numbers, other text as text.
fn compare_pre(a: &str, b: &str) -> std::cmp::Ordering {
    let mut left = a.split('.');
    let mut right = b.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => {
                let order = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    _ => x.cmp(y),
                };
                if order != std::cmp::Ordering::Equal {
                    return order;
                }
            }
        }
    }
}

/// Name of the program file of a release for a processor type
/// (`std::env::consts::ARCH`).
pub fn program_asset(arch: &str) -> &'static str {
    if arch == "aarch64" {
        "SideClock-arm64.exe"
    } else {
        "SideClock-x64.exe"
    }
}

/// The newest release, as far as the update needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Text of the version tag, for example `v1.0.1`.
    pub tag: String,
    pub version: Version,
    /// Release page (release notes).
    pub page: String,
    /// Download address of the program file for this processor type.
    pub program_url: String,
    /// Download address of the SHA-256 list.
    pub checksum_url: String,
}

/// Read the GitHub answer for the newest release.
pub fn parse_release(json: &str, arch: &str) -> Result<Release, String> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("release data not readable: {e}"))?;
    let text = |key: &str| value.get(key).and_then(|v| v.as_str()).unwrap_or("");
    let tag = text("tag_name").to_string();
    let version =
        Version::parse(&tag).ok_or_else(|| format!("release tag '{tag}' is not a version"))?;
    let assets = value
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or("release has no files")?;
    let url_of = |name: &str| {
        assets
            .iter()
            .find(|a| a.get("name").and_then(|n| n.as_str()) == Some(name))
            .and_then(|a| a.get("browser_download_url"))
            .and_then(|u| u.as_str())
            .map(str::to_string)
    };
    let program = program_asset(arch);
    let program_url = url_of(program).ok_or_else(|| format!("release has no file {program}"))?;
    let checksum_url =
        url_of(CHECKSUM_FILE).ok_or_else(|| format!("release has no file {CHECKSUM_FILE}"))?;
    for url in [&program_url, &checksum_url] {
        if !download_allowed(url) {
            return Err(format!("download address not allowed: {url}"));
        }
    }
    Ok(Release {
        tag,
        version,
        page: text("html_url").to_string(),
        program_url,
        checksum_url,
    })
}

/// True for files of the SideClock releases on GitHub, over HTTPS.
pub fn download_allowed(url: &str) -> bool {
    url.starts_with(DOWNLOAD_PREFIX) && !url.contains("..")
}

/// The SHA-256 value (lower case hex) of `file` in a list in the format of
/// `sha256sum`: `<hex>  <name>` on each line.
pub fn expected_hash(list: &str, file: &str) -> Option<String> {
    list.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        let name = name.trim().trim_start_matches('*');
        (name == file && hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
            .then(|| hash.to_ascii_lowercase())
    })
}

/// SHA-256 of the data, lower case hex.
pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// True if a downloaded program file can be used: the hash matches and it
/// starts like a Windows program file.
pub fn program_ok(data: &[u8], expected: &str) -> bool {
    data.len() > 1024
        && data.len() <= MAX_PROGRAM_BYTES
        && data.starts_with(b"MZ")
        && sha256_hex(data) == expected.to_ascii_lowercase()
}

/// Host and path of an `https://` address.
pub fn split_https(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    (!host.is_empty() && !host.contains(['@', ':'])).then(|| (host.to_string(), path.to_string()))
}

/// True if an automatic check is due. `last` is the time of the last
/// successful check (seconds since 1970). A last time in the future (clock
/// changed) counts as due.
pub fn check_due(last: Option<u64>, now: u64) -> bool {
    match last {
        None => true,
        Some(t) if t > now => true,
        Some(t) => now - t >= CHECK_INTERVAL_SECONDS,
    }
}

/// Read the time of the last check from its file text.
pub fn parse_last_check(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Name of the old program file kept during an update (`SideClock.exe.old`).
pub fn old_file(program: &std::path::Path) -> std::path::PathBuf {
    program.with_extension("exe.old")
}

/// Put a new program file in place of `program`. Windows allows a running
/// program file to be renamed, but not to be replaced: so the running file
/// becomes `.exe.old`, and the new file takes its name. The new program
/// deletes the old file after the restart. On an error, the old file is
/// put back.
pub fn replace_file(program: &std::path::Path, data: &[u8]) -> Result<(), String> {
    let new = program.with_extension("exe.new");
    let old = old_file(program);
    std::fs::write(&new, data).map_err(|e| format!("cannot write the new program file: {e}"))?;
    if old.exists() {
        let _ = std::fs::remove_file(&old);
    }
    if let Err(e) = std::fs::rename(program, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("cannot rename the running program file: {e}"));
    }
    if let Err(e) = std::fs::rename(&new, program) {
        let _ = std::fs::rename(&old, program);
        let _ = std::fs::remove_file(&new);
        return Err(format!("cannot put the new program file in place: {e}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_file_is_replaced_and_old_kept() {
        let dir =
            std::env::temp_dir().join(format!("sideclock-update-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let program = dir.join("SideClock.exe");
        std::fs::write(&program, b"old program").unwrap();
        std::fs::write(old_file(&program), b"older backup").unwrap();
        replace_file(&program, b"new program").unwrap();
        assert_eq!(std::fs::read(&program).unwrap(), b"new program");
        assert_eq!(std::fs::read(old_file(&program)).unwrap(), b"old program");
        assert!(!dir.join("SideClock.exe.new").exists());
        assert_eq!(old_file(&program), dir.join("SideClock.exe.old"));
        // No program file: error, nothing left behind.
        let missing = dir.join("Missing.exe");
        assert!(replace_file(&missing, b"x").is_err());
        assert!(!dir.join("Missing.exe.new").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn versions_compare_like_semver() {
        assert!(v("1.0.1").is_newer_than(&v("1.0.0")));
        assert!(v("v1.1.0").is_newer_than(&v("1.0.9")));
        assert!(v("2.0.0").is_newer_than(&v("1.99.99")));
        assert!(!v("1.0.0").is_newer_than(&v("1.0.0")));
        assert!(!v("0.9.0").is_newer_than(&v("1.0.0")));
        // A release is newer than its pre-releases.
        assert!(v("1.0.0").is_newer_than(&v("1.0.0-rc.1")));
        assert!(!v("1.0.0-rc.1").is_newer_than(&v("1.0.0")));
        assert!(v("1.0.0-rc.2").is_newer_than(&v("1.0.0-rc.1")));
        assert!(v("1.0.0-rc.10").is_newer_than(&v("1.0.0-rc.9")));
        assert!(Version::parse("1.0").is_none());
        assert!(Version::parse("1.0.x").is_none());
        assert!(Version::parse("1.0.0-").is_none());
    }

    const RELEASE: &str = r#"{
        "tag_name": "v1.0.1",
        "html_url": "https://github.com/AaronKrick5/SideClock/releases/tag/v1.0.1",
        "assets": [
            {"name": "SideClock-x64.exe",
             "browser_download_url": "https://github.com/AaronKrick5/SideClock/releases/download/v1.0.1/SideClock-x64.exe"},
            {"name": "SideClock-arm64.exe",
             "browser_download_url": "https://github.com/AaronKrick5/SideClock/releases/download/v1.0.1/SideClock-arm64.exe"},
            {"name": "SHA256SUMS.txt",
             "browser_download_url": "https://github.com/AaronKrick5/SideClock/releases/download/v1.0.1/SHA256SUMS.txt"}
        ]}"#;

    #[test]
    fn release_answer_is_read() {
        let r = parse_release(RELEASE, "x86_64").unwrap();
        assert_eq!(r.tag, "v1.0.1");
        assert_eq!(r.version, v("1.0.1"));
        assert!(r.program_url.ends_with("/SideClock-x64.exe"));
        assert!(r.checksum_url.ends_with("/SHA256SUMS.txt"));
        let arm = parse_release(RELEASE, "aarch64").unwrap();
        assert!(arm.program_url.ends_with("/SideClock-arm64.exe"));
    }

    #[test]
    fn release_without_files_or_from_elsewhere_is_refused() {
        assert!(parse_release(r#"{"tag_name":"v1.0.1","assets":[]}"#, "x86_64").is_err());
        let other = RELEASE.replace(
            "https://github.com/AaronKrick5/SideClock/releases/download/v1.0.1/SideClock-x64.exe",
            "https://example.com/SideClock-x64.exe",
        );
        assert!(parse_release(&other, "x86_64").is_err());
        assert!(parse_release("not json", "x86_64").is_err());
        assert!(parse_release(r#"{"tag_name":"latest","assets":[]}"#, "x86_64").is_err());
        assert!(!download_allowed(
            "http://github.com/AaronKrick5/SideClock/releases/download/v1/SideClock-x64.exe"
        ));
    }

    #[test]
    fn checksum_list_is_read() {
        let hash = "a".repeat(64);
        let list = format!(
            "{hash}  SideClock-x64.exe\n{}  SideClock-arm64.exe\n",
            "B".repeat(64)
        );
        assert_eq!(expected_hash(&list, "SideClock-x64.exe"), Some(hash));
        assert_eq!(
            expected_hash(&list, "SideClock-arm64.exe"),
            Some("b".repeat(64))
        );
        assert_eq!(expected_hash(&list, "other.exe"), None);
        assert_eq!(
            expected_hash("short  SideClock-x64.exe", "SideClock-x64.exe"),
            None
        );
        // Binary mark of sha256sum.
        let star = format!("{}  *SideClock-x64.exe", "c".repeat(64));
        assert_eq!(
            expected_hash(&star, "SideClock-x64.exe"),
            Some("c".repeat(64))
        );
    }

    #[test]
    fn sha256_of_known_text() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn program_file_check() {
        let mut data = b"MZ".to_vec();
        data.resize(4096, 7);
        let hash = sha256_hex(&data);
        assert!(program_ok(&data, &hash));
        assert!(program_ok(&data, &hash.to_uppercase()));
        assert!(!program_ok(&data, &"0".repeat(64)));
        let mut not_program = data.clone();
        not_program[0] = b'X';
        assert!(!program_ok(&not_program, &sha256_hex(&not_program)));
        assert!(!program_ok(b"MZ", &sha256_hex(b"MZ")));
    }

    #[test]
    fn https_address_is_split() {
        assert_eq!(
            split_https("https://api.github.com/repos/a/b/releases/latest"),
            Some(("api.github.com".into(), "/repos/a/b/releases/latest".into()))
        );
        assert_eq!(
            split_https("https://github.com"),
            Some(("github.com".into(), "/".into()))
        );
        assert_eq!(split_https("http://github.com/x"), None);
        assert_eq!(split_https("https://user@evil.com/x"), None);
        assert_eq!(split_https("https://github.com:8443/x"), None);
    }

    #[test]
    fn weekly_check_rule() {
        let now = 2_000_000_000;
        assert!(check_due(None, now));
        assert!(!check_due(Some(now - 3600), now));
        assert!(check_due(Some(now - CHECK_INTERVAL_SECONDS), now));
        assert!(check_due(Some(now + 100), now));
        assert_eq!(parse_last_check(" 123\n"), Some(123));
        assert_eq!(parse_last_check("x"), None);
    }
}
