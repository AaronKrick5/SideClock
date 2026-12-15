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

/// Which line a custom pattern is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternKind {
    Time,
    Date,
}

/// Check a custom pattern before Windows uses it. Windows copies letters
/// that are not format codes into the text without a warning, so the check
/// is done here (user decision 2026-12-15: random text must not appear).
///
/// Rules:
/// - Time: h, H, m, s (1 or 2 times), t (1 or 2 times).
/// - Date: d, M (1 to 4 times), y (1, 2, 4, or 5 times), g (1 or 2 times).
/// - Other letters must be in single quotes. `''` is one quote character.
/// - Characters that are not letters (`:` `.` `,` `-` `/` space, digits) are
///   allowed as they are.
/// - The pattern must have at least one format code.
///
/// Returns None if the pattern is good, else a short reason for the user.
pub fn pattern_problem(pattern: &str, kind: PatternKind) -> Option<String> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut i = 0;
    let mut codes = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            // Quoted text, or '' for one quote character.
            let mut j = i + 1;
            loop {
                match chars.get(j) {
                    None => return Some("a single quote is not closed".into()),
                    Some('\'') if chars.get(j + 1) == Some(&'\'') => j += 2,
                    Some('\'') => break,
                    Some(_) => j += 1,
                }
            }
            i = j + 1;
            continue;
        }
        if !c.is_alphabetic() {
            i += 1;
            continue;
        }
        let run = chars[i..].iter().take_while(|&&x| x == c).count();
        let allowed: &[usize] = match (kind, c) {
            (PatternKind::Time, 'h' | 'H' | 'm' | 's' | 't') => &[1, 2],
            (PatternKind::Date, 'd' | 'M') => &[1, 2, 3, 4],
            (PatternKind::Date, 'y') => &[1, 2, 4, 5],
            (PatternKind::Date, 'g') => &[1, 2],
            _ => {
                return Some(format!(
                    "'{c}' is not a {} code; put other text in single quotes",
                    match kind {
                        PatternKind::Time => "time",
                        PatternKind::Date => "date",
                    }
                ));
            }
        };
        if !allowed.contains(&run) {
            return Some(format!(
                "'{}' is not a valid code",
                c.to_string().repeat(run)
            ));
        }
        codes += 1;
        i += run;
    }
    if codes == 0 {
        return Some("the format has no time or date code".into());
    }
    None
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

/// The custom time pattern that the clock really uses: None if the setting
/// is blank or the pattern has a problem (then the regional format is used).
pub fn used_time_pattern(setting: &str) -> Option<&str> {
    custom_pattern(setting).filter(|p| pattern_problem(p, PatternKind::Time).is_none())
}

/// True if the time line shows seconds. With a usable custom time format
/// the pattern decides; the "Show seconds" option is not used.
pub fn seconds_shown(custom_time: &str, show_seconds: bool) -> bool {
    match used_time_pattern(custom_time) {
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
    fn good_patterns() {
        for p in [
            "HH:mm:ss",
            "h:mm tt",
            "H.mm",
            "'at' HH:mm",
            "HH'h'mm",
            "HH:mm ''",
        ] {
            assert_eq!(pattern_problem(p, PatternKind::Time), None, "{p}");
        }
        for p in [
            "ddd d MMM",
            "dddd, MMMM d, yyyy",
            "yy-MM-dd",
            "d/M/y",
            "'week' d",
            "gg yyyy",
        ] {
            assert_eq!(pattern_problem(p, PatternKind::Date), None, "{p}");
        }
    }

    #[test]
    fn bad_custom_time_pattern_uses_the_seconds_option() {
        assert!(!seconds_shown("HH:mm", true));
        assert!(seconds_shown("hello", true));
        assert!(!seconds_shown("hello", false));
        assert_eq!(used_time_pattern(" HH:mm "), Some("HH:mm"));
        assert_eq!(used_time_pattern("x"), None);
    }

    #[test]
    fn bad_patterns() {
        let time = |p| pattern_problem(p, PatternKind::Time);
        let date = |p| pattern_problem(p, PatternKind::Date);
        assert!(time("hello").is_some());
        assert!(time("HH:mm at").is_some());
        assert!(time("HHH:mm").is_some());
        assert!(time("HH:mm 'open").is_some());
        assert!(time("':'").is_some(), "only quoted text, no code");
        assert!(time("dd HH").is_some(), "date code in time format");
        assert!(date("ddddd").is_some());
        assert!(date("yyy").is_some());
        assert!(date("d x M").is_some());
        assert!(date("HH").is_some(), "time code in date format");
        assert!(date("--").is_some());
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
