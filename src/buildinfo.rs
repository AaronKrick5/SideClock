//! Text that identifies this build.

/// Version from Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Processor type that this build is for (for example `x86_64` or `aarch64`).
pub const ARCH: &str = std::env::consts::ARCH;

/// Name of a test build (for example "RC1"). Empty for a release.
pub const BUILD_NAME: &str = "RC1";

/// Project page on GitHub (from Cargo.toml).
pub const REPOSITORY_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// Page to report a problem.
pub const ISSUES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");

/// GitHub Sponsors page of the author (user decision 2026-12-16).
pub const SPONSOR_URL: &str = "https://github.com/sponsors/AaronKrick5";

/// One short text that identifies the build.
pub fn summary() -> String {
    if BUILD_NAME.is_empty() {
        format!("SideClock {VERSION} ({ARCH})")
    } else {
        format!("SideClock {VERSION} ({ARCH}), build {BUILD_NAME}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_contains_version_and_arch() {
        let s = summary();
        assert!(s.contains(VERSION));
        assert!(s.starts_with("SideClock "));
        assert!(s.contains(ARCH));
    }

    #[test]
    fn links_are_https_github() {
        for url in [REPOSITORY_URL, ISSUES_URL, SPONSOR_URL] {
            assert!(url.starts_with("https://github.com/"), "{url}");
        }
        assert_eq!(REPOSITORY_URL, "https://github.com/AaronKrick5/SideClock");
    }
}
