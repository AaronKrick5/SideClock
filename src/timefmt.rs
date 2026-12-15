//! Rules for the clock text and the update timing.
//! No Windows calls. All functions have tests.
//!
//! Custom formats use the Windows pattern style (for example `HH:mm:ss` or
//! `ddd d MMM`), the same style as the Windows regional settings. Windows
//! itself formats the text, so this module only decides what to ask for.

/// True if a Windows time pattern shows seconds: an `s` that is not inside
/// single quotes (quoted text is shown as it is).
pub fn pattern_has_seconds(pattern: &str) -> bool {
    let mut in_quote = false;
    for c in pattern.chars() {
        match c {
            '\'' => in_quote = !in_quote,
            's' if !in_quote => return true,
            _ => {}
        }
    }
    false
}

/// The custom pattern to use, or None for the Windows regional format.
/// An empty or blank setting means the regional format.
pub fn custom_pattern(setting: &str) -> Option<&str> {
    let trimmed = setting.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// True if the time line shows seconds. With a custom time format the
/// pattern decides; the "Show seconds" option is not used.
pub fn seconds_shown(custom_time: &str, show_seconds: bool) -> bool {
    match custom_pattern(custom_time) {
        Some(pattern) => pattern_has_seconds(pattern),
        None => show_seconds,
    }
}

/// Milliseconds until the displayed text can change next: the next second
/// when seconds are shown, otherwise the next minute.
pub fn ms_to_next_tick(second: u16, millisecond: u16, per_second: bool) -> u32 {
    let ms = u32::from(millisecond.min(999));
    if per_second {
        (1000 - ms).max(1)
    } else {
        let elapsed = u32::from(second.min(59)) * 1000 + ms;
        (60_000 - elapsed).max(1)
    }
}

/// The full clock text: the time line, and the date line below it.
pub fn clock_text(time: &str, date: Option<&str>) -> String {
    match date {
        Some(date) if !date.is_empty() => format!("{time}\n{date}"),
        _ => time.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_in_pattern() {
        assert!(pattern_has_seconds("HH:mm:ss"));
        assert!(pattern_has_seconds("h:mm:s tt"));
        assert!(!pattern_has_seconds("HH:mm"));
        // Quoted text is not a format code.
        assert!(!pattern_has_seconds("HH:mm 'secs'"));
        assert!(pattern_has_seconds("'at' HH:mm:ss"));
    }

    #[test]
    fn blank_setting_means_regional_format() {
        assert_eq!(custom_pattern(""), None);
        assert_eq!(custom_pattern("   "), None);
        assert_eq!(custom_pattern(" HH:mm "), Some("HH:mm"));
    }

    #[test]
    fn seconds_option_only_without_custom_format() {
        assert!(seconds_shown("", true));
        assert!(!seconds_shown("", false));
        assert!(!seconds_shown("HH:mm", true));
        assert!(seconds_shown("HH:mm:ss", false));
    }

    #[test]
    fn next_tick_timing() {
        assert_eq!(ms_to_next_tick(10, 250, true), 750);
        assert_eq!(ms_to_next_tick(10, 0, true), 1000);
        assert_eq!(ms_to_next_tick(59, 999, true), 1);
        assert_eq!(ms_to_next_tick(0, 0, false), 60_000);
        assert_eq!(ms_to_next_tick(30, 500, false), 29_500);
        assert_eq!(ms_to_next_tick(59, 999, false), 1);
        // Leap second or bad values do not give zero or an overflow.
        assert_eq!(ms_to_next_tick(60, 999, false), 1);
    }

    #[test]
    fn text_with_and_without_date() {
        assert_eq!(
            clock_text("4:52:07 PM", Some("12/15/2026")),
            "4:52:07 PM\n12/15/2026"
        );
        assert_eq!(clock_text("16:52", None), "16:52");
        assert_eq!(clock_text("16:52", Some("")), "16:52");
    }
}
