//! Rules for the clock text and the update timing.
//! No Windows calls. All functions have tests.
//!
//! Custom formats use the Windows pattern style (for example `HH:mm:ss` or
//! `ddd d MMM`), the same style as the Windows regional settings. Windows
//! itself formats the text, so this module only decides what to ask for.
//!
//! One code is SideClock's own: `W` / `WW` in a date pattern is the week
//! number (Windows has no week code). SideClock puts the number into the
//! pattern before Windows formats it (user decision 2026-12-17).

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
/// - Date: d, M (1 to 4 times), y (1, 2, 4, or 5 times), g (1 or 2 times),
///   W (1 or 2 times, week number: SideClock code).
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
            (PatternKind::Date, 'g' | 'W') => &[1, 2],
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

/// Week-number positions in a date pattern: `W` (1 time) or `WW` (2 times)
/// outside single quotes. Each item: (start, end) as char indexes.
fn week_codes(pattern: &str) -> Vec<(usize, usize)> {
    let chars: Vec<char> = pattern.chars().collect();
    let mut found = Vec::new();
    let mut in_quote = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' {
            in_quote = !in_quote;
            i += 1;
            continue;
        }
        let run = chars[i..].iter().take_while(|&&x| x == c).count();
        if !in_quote && c == 'W' && run <= 2 {
            found.push((i, i + run));
        }
        i += run;
    }
    found
}

/// True if a date pattern has the week-number code.
pub fn pattern_has_week(pattern: &str) -> bool {
    !week_codes(pattern).is_empty()
}

/// The pattern with each week code replaced by the number: `W` = 1 to 53,
/// `WW` = 01 to 53. Digits are not Windows format codes, so Windows copies
/// them as they are. No quotes are added: a quote next to quoted text would
/// make `''` (one quote character).
pub fn with_week(pattern: &str, week: u32) -> String {
    let chars: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut last = 0;
    for (start, end) in week_codes(pattern) {
        out.extend(&chars[last..start]);
        if end - start == 2 {
            out.push_str(&format!("{week:02}"));
        } else {
            out.push_str(&week.to_string());
        }
        last = end;
    }
    out.extend(&chars[last..]);
    out
}

/// Which week is week 1 (Windows LOCALE_IFIRSTWEEKOFYEAR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstWeek {
    /// 0: the week that contains 1 January (United States).
    ContainsJan1,
    /// 1: the first full week of the year.
    FirstFullWeek,
    /// 2: the first week with 4 or more days of the new year (ISO 8601 with Monday).
    FirstFourDayWeek,
}

/// The regional week rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeekRule {
    /// First day of the week, 0 = Monday ... 6 = Sunday
    /// (Windows LOCALE_IFIRSTDAYOFWEEK).
    pub first_day: u8,
    pub first_week: FirstWeek,
}

impl WeekRule {
    /// The rule from the two Windows locale values. Unknown values: the
    /// United States rule (Sunday, week with 1 January).
    pub fn from_locale(first_day: u32, first_week: u32) -> Self {
        WeekRule {
            first_day: if first_day <= 6 { first_day as u8 } else { 6 },
            first_week: match first_week {
                1 => FirstWeek::FirstFullWeek,
                2 => FirstWeek::FirstFourDayWeek,
                _ => FirstWeek::ContainsJan1,
            },
        }
    }
}

/// Days since 1970-01-01 (proleptic Gregorian calendar).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// First day of week 1 of a year, in days since 1970-01-01.
fn week_one_start(year: i32, rule: WeekRule) -> i64 {
    let jan1 = days_from_civil(year, 1, 1);
    // 1970-01-01 was a Thursday: (days + 3) mod 7 gives 0 = Monday.
    let weekday = (jan1 + 3).rem_euclid(7);
    let into_week = (weekday - i64::from(rule.first_day)).rem_euclid(7);
    let start = jan1 - into_week;
    let move_on = match rule.first_week {
        FirstWeek::ContainsJan1 => false,
        FirstWeek::FirstFullWeek => into_week != 0,
        FirstWeek::FirstFourDayWeek => 7 - into_week < 4,
    };
    if move_on { start + 7 } else { start }
}

/// Week number of a date (1 to 53). All 7 days of a week get the same
/// number, also at the year end: with the United States rule, 28 December
/// 2026 is in week 1 (the week with 1 January 2027).
pub fn week_number(year: i32, month: u32, day: u32, rule: WeekRule) -> u32 {
    let date = days_from_civil(year, month, day);
    let start = if date < week_one_start(year, rule) {
        week_one_start(year - 1, rule)
    } else if date >= week_one_start(year + 1, rule) {
        week_one_start(year + 1, rule)
    } else {
        week_one_start(year, rule)
    };
    ((date - start) / 7 + 1) as u32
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
            "ddd d MMM 'Wk' WW",
            "'Week' W",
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
        assert!(date("WWW").is_some());
        assert!(date("w").is_some(), "lower case w is not the week code");
        assert!(
            time("HH:mm W").is_some(),
            "week code only in the date format"
        );
    }

    #[test]
    fn week_code_in_pattern() {
        assert!(pattern_has_week("ddd d MMM WW"));
        assert!(!pattern_has_week("ddd d MMM 'Week'"));
        assert_eq!(with_week("ddd d MMM 'Wk' WW", 5), "ddd d MMM 'Wk' 05");
        assert_eq!(with_week("'Wk'WW", 51), "'Wk'51");
        assert_eq!(with_week("'Week' W, d MMM", 7), "'Week' 7, d MMM");
        assert_eq!(with_week("W/WW", 3), "3/03");
        assert_eq!(with_week("d MMM", 3), "d MMM");
        assert_eq!(with_week("'W' d", 3), "'W' d");
    }

    const US: WeekRule = WeekRule {
        first_day: 6,
        first_week: FirstWeek::ContainsJan1,
    };
    const ISO: WeekRule = WeekRule {
        first_day: 0,
        first_week: FirstWeek::FirstFourDayWeek,
    };

    #[test]
    fn days_and_weekdays() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2000, 3, 1), 11_017);
        // 2026-12-17 is a Thursday (index 3).
        assert_eq!((days_from_civil(2026, 12, 17) + 3).rem_euclid(7), 3);
    }

    #[test]
    fn united_states_weeks() {
        assert_eq!(week_number(2026, 1, 1, US), 1);
        assert_eq!(week_number(2026, 1, 3, US), 1);
        assert_eq!(week_number(2026, 1, 4, US), 2, "Sunday starts week 2");
        assert_eq!(week_number(2026, 12, 17, US), 51);
        assert_eq!(week_number(2026, 12, 26, US), 52);
        assert_eq!(week_number(2026, 12, 27, US), 1, "week with 1 Jan 2027");
        assert_eq!(week_number(2027, 1, 1, US), 1);
        assert_eq!(week_number(2027, 1, 3, US), 2);
        assert_eq!(week_number(2025, 12, 31, US), 1);
    }

    #[test]
    fn iso_weeks() {
        assert_eq!(week_number(2026, 12, 17, ISO), 51);
        assert_eq!(week_number(2027, 1, 1, ISO), 53);
        assert_eq!(week_number(2027, 1, 4, ISO), 1);
        assert_eq!(week_number(2024, 12, 30, ISO), 1);
        assert_eq!(week_number(2021, 1, 3, ISO), 53);
        assert_eq!(week_number(2026, 1, 1, ISO), 1);
        assert_eq!(week_number(2020, 12, 31, ISO), 53);
    }

    #[test]
    fn first_full_week() {
        let rule = WeekRule {
            first_day: 6,
            first_week: FirstWeek::FirstFullWeek,
        };
        // 1 Jan 2026 is a Thursday; first full Sunday week starts 4 Jan.
        assert_eq!(week_number(2026, 1, 4, rule), 1);
        assert_eq!(week_number(2026, 1, 3, rule), 52, "last week of 2025");
        // 1 Jan 2023 is a Sunday: week 1 starts that day.
        assert_eq!(week_number(2023, 1, 1, rule), 1);
    }

    #[test]
    fn rule_from_locale_values() {
        assert_eq!(WeekRule::from_locale(6, 0), US);
        assert_eq!(WeekRule::from_locale(0, 2), ISO);
        assert_eq!(WeekRule::from_locale(99, 99), US);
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
