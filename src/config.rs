//! The settings file. One file for each Windows user.
//!
//! Rules:
//! - A change is saved immediately.
//! - A monitor that is not in the file has no clock (default: off).
//! - The file is written to a temporary file first and then replaces the old
//!   file, so a power loss cannot leave a half-written file.
//!
//! Monitor matching rule:
//! - If exactly one connected monitor has a model code and exactly one saved
//!   entry has that model code, they match. The connector does not matter.
//! - In all other cases (two monitors of the same model), the connector part
//!   must also be the same. If it is not, the monitor counts as new: no clock.

use crate::monitors;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Version of the file format. Increase it when the format changes.
/// Version 1 (build M1, first test): key was the full hardware path.
/// Version 2: model code and connector part.
pub const CURRENT_VERSION: u32 = 2;

/// Vertical edge of the monitor where the clock stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerticalEdge {
    Top,
    #[default]
    Bottom,
}

/// Horizontal position of the clock on the monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HorizontalPosition {
    Left,
    Center,
    #[default]
    Right,
}

/// Alignment of the time and date lines in the clock box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextAlign {
    Left,
    #[default]
    Center,
    Right,
}

/// What is drawn behind the text (user decision 2026-12-16).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundStyle {
    /// A box behind the whole clock (builds M1 to M4g).
    #[default]
    Box,
    /// A line around each character, `OUTLINE_WIDTH` wide.
    Outline,
    /// Only the text.
    None,
}

/// Width of the outline in pixels at 100 % scaling (user decision 2026-12-16).
pub const OUTLINE_WIDTH: i32 = 3;

/// Largest offset from a monitor edge, in pixels at 100 % scaling.
pub const MAX_OFFSET: i32 = 2000;
/// Allowed text size in points.
pub const MIN_FONT_SIZE: i32 = 8;
/// Largest text size in points (user decision 2026-12-16, was 32).
pub const MAX_FONT_SIZE: i32 = 200;
/// Default font: the clock look of builds M1 to M4a, close to the taskbar text.
pub const DEFAULT_FONT: &str = "Segoe UI Semibold";
/// Longest font name that Windows accepts (31 characters).
pub const MAX_FONT_NAME: usize = 31;

/// A color, saved as text `#RRGGBB` so the settings file is easy to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const WHITE: Rgb = Rgb(255, 255, 255);
    pub const BLACK: Rgb = Rgb(0, 0, 0);

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }

    /// Read `#RRGGBB` or `RRGGBB` (upper or lower case). None if not valid.
    pub fn from_hex(text: &str) -> Option<Rgb> {
        let t = text.trim();
        let t = t.strip_prefix('#').unwrap_or(t);
        if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let part = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).ok();
        Some(Rgb(part(0)?, part(2)?, part(4)?))
    }
}

impl Serialize for Rgb {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex())
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Rgb::from_hex(&text)
            .ok_or_else(|| serde::de::Error::custom(format!("not a color #RRGGBB: {text}")))
    }
}

/// Settings of one clock: the default settings, or the own settings of one
/// monitor (FR-23). Build M4a: position and text alignment. Fields that a
/// file does not have get their default value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClockSettings {
    pub vertical: VerticalEdge,
    pub horizontal: HorizontalPosition,
    /// Distance from the left or right monitor edge, in pixels at 100 %
    /// scaling. Not used when the clock is centered.
    pub offset_x: i32,
    /// Distance from the top or bottom monitor edge, in pixels at 100 % scaling.
    pub offset_y: i32,
    pub text_align: TextAlign,
    /// Windows font name, for example `Segoe UI Semibold`.
    pub font: String,
    /// Text size in points.
    pub font_size: i32,
    pub text_color: Rgb,
    pub background_color: Rgb,
    /// Opacity of the background, 0 (none) to 100 (solid).
    pub background_opacity: u8,
    /// Box, outline, or nothing behind the text. The box and the outline use
    /// the background color and opacity.
    pub background_style: BackgroundStyle,
    /// Show the date below the time. Default on (user decision 2026-12-15).
    pub show_date: bool,
    /// Show seconds in the time. Default on (user decision 2026-12-15).
    /// Not used when a valid `time_format` is set: the pattern decides.
    pub show_seconds: bool,
    /// Custom time format in the Windows pattern style, for example
    /// `HH:mm:ss`. Empty: the Windows regional format.
    pub time_format: String,
    /// Custom date format in the Windows pattern style, for example
    /// `ddd d MMM`. Empty: the Windows short date format.
    pub date_format: String,
}

impl Default for ClockSettings {
    fn default() -> Self {
        ClockSettings {
            vertical: VerticalEdge::Bottom,
            horizontal: HorizontalPosition::Right,
            offset_x: 10,
            offset_y: 10,
            text_align: TextAlign::Center,
            font: DEFAULT_FONT.to_string(),
            font_size: 12,
            text_color: Rgb::WHITE,
            background_color: Rgb::BLACK,
            // 67 % is about 170 of 255, the background of builds M1 to M4a.
            background_opacity: 67,
            background_style: BackgroundStyle::Box,
            show_date: true,
            show_seconds: true,
            time_format: String::new(),
            date_format: String::new(),
        }
    }
}

impl ClockSettings {
    /// The same settings with all values in the allowed range, so that a
    /// hand-edited file cannot move the clock off the monitor or break it.
    pub fn limited(&self) -> ClockSettings {
        let font = self.font.trim();
        let font = if font.is_empty() || font.chars().count() > MAX_FONT_NAME {
            DEFAULT_FONT.to_string()
        } else {
            font.to_string()
        };
        ClockSettings {
            offset_x: self.offset_x.clamp(0, MAX_OFFSET),
            offset_y: self.offset_y.clamp(0, MAX_OFFSET),
            font,
            font_size: self.font_size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            background_opacity: self.background_opacity.min(100),
            ..self.clone()
        }
    }

    /// Background opacity as a value 0 to 255.
    pub fn background_alpha(&self) -> u8 {
        ((u32::from(self.background_opacity.min(100)) * 255 + 50) / 100) as u8
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorSetting {
    /// Model code of the monitor, lower case.
    pub model: String,
    /// Connector part of the hardware path when the entry was last saved.
    #[serde(default)]
    pub instance: String,
    /// True if the clock shows on this monitor.
    pub enabled: bool,
    /// Last known name of the monitor. Only for the user who reads the file.
    #[serde(default)]
    pub name: String,
    /// Own settings of this monitor. None: the monitor uses the default settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<ClockSettings>,
    /// True if the clock is behind all windows and shows only where the
    /// desktop is visible (FR-11a, user decision 2026-12-16: per monitor).
    #[serde(default, skip_serializing_if = "is_false")]
    pub desktop_only: bool,
    /// True if the clock hides while a full-screen application is below it
    /// (FR-13). Per monitor, on by default (user decisions 2026-12-16). Only
    /// written to the file when off. Not used by desktop-only clocks.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub hide_on_fullscreen: bool,
    /// True if mouse clicks go through the clock to the window below it
    /// (build P1, user decision 2026-12-19: per monitor, off by default).
    /// Not in effect while the position is unlocked.
    #[serde(default, skip_serializing_if = "is_false")]
    pub click_through: bool,
}

impl MonitorSetting {
    /// New entry with the default choices.
    fn new(model: &str, instance: &str, name: &str) -> MonitorSetting {
        MonitorSetting {
            model: model.to_string(),
            instance: instance.to_string(),
            enabled: false,
            name: name.to_string(),
            custom: None,
            desktop_only: false,
            hide_on_fullscreen: true,
            click_through: false,
        }
    }
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    /// Fonts that the user marked as favorites in the settings window.
    #[serde(default)]
    pub favorite_fonts: Vec<String>,
    /// Check GitHub for a new version once a week (build M6, user decision
    /// 2026-12-16). On by default.
    #[serde(default = "default_true")]
    pub check_updates: bool,
    /// Detailed log lines for problem analysis (full-screen check, desktop
    /// placement). Off by default (user decision 2026-12-16).
    #[serde(default)]
    pub developer_log: bool,
    /// Clock position locked (build P1, user decision 2026-12-19: one
    /// setting for all clocks, locked by default). Unlocked: a clock can be
    /// moved with the mouse, and click-through is not in effect.
    #[serde(default = "default_true")]
    pub position_locked: bool,
    /// Default settings for all clocks (FR-23). A monitor can have its own.
    #[serde(default)]
    pub defaults: ClockSettings,
    #[serde(default)]
    pub monitors: Vec<MonitorSetting>,
}

/// Names of the format settings that were one setting for all clocks up to
/// build M4b2 and are now part of the clock settings (user decision
/// 2026-12-15: date, seconds, and formats per monitor).
const FORMAT_KEYS: [&str; 4] = ["show_date", "show_seconds", "time_format", "date_format"];

/// Move the format settings of a file from builds M3 to M4b2 into the default
/// settings and into each monitor's own settings, so that nothing the user
/// set is lost. Values that are already in the new place are kept.
fn move_format_settings(mut value: serde_json::Value) -> serde_json::Value {
    let Some(root) = value.as_object_mut() else {
        return value;
    };
    let old: Vec<(&str, serde_json::Value)> = FORMAT_KEYS
        .iter()
        .filter_map(|&k| root.remove(k).map(|v| (k, v)))
        .collect();
    if old.is_empty() {
        return value;
    }
    let fill = |target: &mut serde_json::Value| {
        if let Some(object) = target.as_object_mut() {
            for (key, v) in &old {
                object.entry(*key).or_insert_with(|| v.clone());
            }
        }
    };
    fill(
        root.entry("defaults")
            .or_insert_with(|| serde_json::Value::Object(Default::default())),
    );
    if let Some(serde_json::Value::Array(monitors)) = root.get_mut("monitors") {
        for m in monitors.iter_mut() {
            if let Some(custom) = m.get_mut("custom") {
                fill(custom);
            }
        }
    }
    value
}

/// Move the full-screen option of a file up to build M4f (one option for all
/// clocks) into each monitor entry that does not have its own value (user
/// decision 2026-12-16: per monitor). The old value stays in effect.
fn move_fullscreen_setting(mut value: serde_json::Value) -> serde_json::Value {
    let Some(root) = value.as_object_mut() else {
        return value;
    };
    let Some(old) = root.remove("hide_on_fullscreen") else {
        return value;
    };
    if let Some(serde_json::Value::Array(monitors)) = root.get_mut("monitors") {
        for m in monitors.iter_mut() {
            if let Some(object) = m.as_object_mut() {
                object
                    .entry("hide_on_fullscreen")
                    .or_insert_with(|| old.clone());
            }
        }
    }
    value
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: CURRENT_VERSION,
            favorite_fonts: Vec::new(),
            check_updates: true,
            developer_log: false,
            position_locked: true,
            defaults: ClockSettings::default(),
            monitors: Vec::new(),
        }
    }
}

/// File format of version 1.
#[derive(Deserialize)]
struct ConfigV1 {
    #[serde(default)]
    monitors: BTreeMap<String, MonitorSettingV1>,
}

#[derive(Deserialize)]
struct MonitorSettingV1 {
    enabled: bool,
    #[serde(default)]
    name: String,
}

impl From<ConfigV1> for Config {
    fn from(old: ConfigV1) -> Self {
        let mut config = Config::default();
        for (path, setting) in old.monitors {
            if let Some((model, instance)) = monitors::split_device_path(&path) {
                // Two old entries for the same monitor on different connectors:
                // keep one entry. "Selected" wins only if all agree, so that a
                // clock never shows where the user said no.
                if let Some(existing) = config
                    .monitors
                    .iter_mut()
                    .find(|m| m.model == model && m.instance == instance)
                {
                    existing.enabled = existing.enabled && setting.enabled;
                } else {
                    config.monitors.push(MonitorSetting {
                        enabled: setting.enabled,
                        ..MonitorSetting::new(&model, &instance, &setting.name)
                    });
                }
            }
        }
        config
    }
}

/// Result of reading the settings file.
pub enum Loaded {
    /// The file was read.
    Ok(Config),
    /// No file exists. This is the first start.
    Missing,
    /// The file exists but cannot be used. It was renamed and default settings are used.
    Damaged(String),
}

impl Config {
    /// Find the saved entry for a connected monitor.
    ///
    /// `connected_same_model` is the number of connected monitors that have
    /// this model code (the monitor itself included).
    fn find(&self, model: &str, instance: &str, connected_same_model: usize) -> Option<usize> {
        if model.is_empty() {
            return None;
        }
        let same_model: Vec<usize> = self
            .monitors
            .iter()
            .enumerate()
            .filter(|(_, m)| m.model == model)
            .map(|(i, _)| i)
            .collect();
        let exact = same_model
            .iter()
            .copied()
            .find(|&i| self.monitors[i].instance == instance);
        if exact.is_some() || connected_same_model > 1 {
            return exact;
        }
        // One connected monitor of this model, and its connector part is not
        // in the file.
        match same_model.as_slice() {
            [] => None,
            [only] => Some(*only),
            // More than one saved entry (the same monitor seen on changed
            // connectors, or two monitors of one model). Use them only if all
            // entries agree, so that a clock never shows where the user said no.
            [first, rest @ ..] => {
                let enabled = self.monitors[*first].enabled;
                if rest.iter().all(|&i| self.monitors[i].enabled == enabled) {
                    Some(*first)
                } else {
                    None
                }
            }
        }
    }

    /// True if the clock is selected for this monitor.
    pub fn is_enabled(&self, model: &str, instance: &str, connected_same_model: usize) -> bool {
        self.find(model, instance, connected_same_model)
            .is_some_and(|i| self.monitors[i].enabled)
    }

    /// Set the selection for one monitor. Returns true if the settings changed.
    pub fn set_enabled(
        &mut self,
        model: &str,
        instance: &str,
        name: &str,
        connected_same_model: usize,
        enabled: bool,
    ) -> bool {
        if model.is_empty() {
            return false;
        }
        let found = self.find(model, instance, connected_same_model);
        // The other choices of the monitor stay.
        let new = MonitorSetting {
            enabled,
            name: name.to_string(),
            instance: instance.to_string(),
            ..found.map_or_else(
                || MonitorSetting::new(model, instance, name),
                |i| self.monitors[i].clone(),
            )
        };
        match found {
            Some(i) => {
                let changed = self.monitors[i] != new;
                self.monitors[i] = new;
                changed
            }
            None => {
                self.monitors.push(new);
                true
            }
        }
    }

    /// True if the clock on this monitor is a desktop-only clock.
    pub fn is_desktop_only(
        &self,
        model: &str,
        instance: &str,
        connected_same_model: usize,
    ) -> bool {
        self.find(model, instance, connected_same_model)
            .is_some_and(|i| self.monitors[i].desktop_only)
    }

    /// Set the desktop-only choice for one monitor. A monitor that is not in
    /// the file is added with no clock. Returns true if the settings changed.
    pub fn set_desktop_only(
        &mut self,
        model: &str,
        instance: &str,
        name: &str,
        connected_same_model: usize,
        desktop_only: bool,
    ) -> bool {
        if model.is_empty() {
            return false;
        }
        match self.find(model, instance, connected_same_model) {
            Some(i) => {
                let changed = self.monitors[i].desktop_only != desktop_only;
                self.monitors[i].desktop_only = desktop_only;
                changed
            }
            None => {
                self.monitors.push(MonitorSetting {
                    desktop_only,
                    ..MonitorSetting::new(model, instance, name)
                });
                true
            }
        }
    }

    /// True if the clock on this monitor hides for full-screen applications.
    /// On for a monitor that is not in the file.
    pub fn is_hide_on_fullscreen(
        &self,
        model: &str,
        instance: &str,
        connected_same_model: usize,
    ) -> bool {
        self.find(model, instance, connected_same_model)
            .is_none_or(|i| self.monitors[i].hide_on_fullscreen)
    }

    /// Set the full-screen choice for one monitor. A monitor that is not in
    /// the file is added with no clock. Returns true if the settings changed.
    pub fn set_hide_on_fullscreen(
        &mut self,
        model: &str,
        instance: &str,
        name: &str,
        connected_same_model: usize,
        hide: bool,
    ) -> bool {
        if model.is_empty() {
            return false;
        }
        match self.find(model, instance, connected_same_model) {
            Some(i) => {
                let changed = self.monitors[i].hide_on_fullscreen != hide;
                self.monitors[i].hide_on_fullscreen = hide;
                changed
            }
            None => {
                self.monitors.push(MonitorSetting {
                    hide_on_fullscreen: hide,
                    ..MonitorSetting::new(model, instance, name)
                });
                true
            }
        }
    }

    /// True if clicks go through the clock on this monitor (saved choice;
    /// the caller also checks the position lock).
    pub fn is_click_through(
        &self,
        model: &str,
        instance: &str,
        connected_same_model: usize,
    ) -> bool {
        self.find(model, instance, connected_same_model)
            .is_some_and(|i| self.monitors[i].click_through)
    }

    /// Set the click-through choice for one monitor. A monitor that is not in
    /// the file is added with no clock. Returns true if the settings changed.
    pub fn set_click_through(
        &mut self,
        model: &str,
        instance: &str,
        name: &str,
        connected_same_model: usize,
        click_through: bool,
    ) -> bool {
        if model.is_empty() {
            return false;
        }
        match self.find(model, instance, connected_same_model) {
            Some(i) => {
                let changed = self.monitors[i].click_through != click_through;
                self.monitors[i].click_through = click_through;
                changed
            }
            None => {
                self.monitors.push(MonitorSetting {
                    click_through,
                    ..MonitorSetting::new(model, instance, name)
                });
                true
            }
        }
    }

    /// The settings that the clock on this monitor uses: its own settings, or
    /// the default settings.
    pub fn clock_settings(
        &self,
        model: &str,
        instance: &str,
        connected_same_model: usize,
    ) -> ClockSettings {
        self.custom_settings(model, instance, connected_same_model)
            .unwrap_or(&self.defaults)
            .limited()
    }

    /// The own settings of this monitor, if it has them.
    pub fn custom_settings(
        &self,
        model: &str,
        instance: &str,
        connected_same_model: usize,
    ) -> Option<&ClockSettings> {
        self.find(model, instance, connected_same_model)
            .and_then(|i| self.monitors[i].custom.as_ref())
    }

    /// Give a monitor its own settings (Some), or let it use the default
    /// settings again (None). A monitor that is not in the file is added with
    /// no clock. Returns true if the settings changed.
    pub fn set_custom(
        &mut self,
        model: &str,
        instance: &str,
        name: &str,
        connected_same_model: usize,
        custom: Option<ClockSettings>,
    ) -> bool {
        if model.is_empty() {
            return false;
        }
        match self.find(model, instance, connected_same_model) {
            Some(i) => {
                let changed = self.monitors[i].custom != custom;
                self.monitors[i].custom = custom;
                changed
            }
            None => {
                self.monitors.push(MonitorSetting {
                    custom,
                    ..MonitorSetting::new(model, instance, name)
                });
                true
            }
        }
    }

    /// Read settings from text. Converts older file versions.
    fn parse(text: &str) -> Result<Config, String> {
        let value: serde_json::Value =
            serde_json::from_str(text).map_err(|e| format!("cannot understand file: {e}"))?;
        let version = value
            .get("version")
            .and_then(|v| v.as_u64())
            .ok_or("file has no version number")?;
        match version {
            1 => serde_json::from_value::<ConfigV1>(value)
                .map(Config::from)
                .map_err(|e| format!("cannot understand version 1 file: {e}")),
            2 => serde_json::from_value::<Config>(move_fullscreen_setting(move_format_settings(
                value,
            )))
            .map_err(|e| format!("cannot understand file: {e}")),
            newer => Err(format!("file version {newer} is newer than this program")),
        }
    }

    /// The names of the fonts that the clocks use: the default settings and
    /// the own settings of each monitor. Sorted, each name one time.
    pub fn fonts_in_use(&self) -> Vec<String> {
        let mut fonts: Vec<String> = std::iter::once(&self.defaults)
            .chain(self.monitors.iter().filter_map(|m| m.custom.as_ref()))
            .map(|s| s.font.clone())
            .collect();
        fonts.sort_by_key(|n| n.to_lowercase());
        fonts.dedup();
        fonts
    }

    /// Read the settings file again after the settings window changed it.
    /// Unlike `load`, a file that cannot be used is not renamed.
    pub fn read(path: &Path) -> Result<Config, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("cannot read file: {e}"))?;
        Config::parse(&text)
    }

    /// Read the settings file.
    pub fn load(path: &Path) -> Loaded {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Loaded::Missing,
            Err(e) => return Loaded::Damaged(format!("cannot read file: {e}")),
        };
        match Config::parse(&text) {
            Ok(config) => Loaded::Ok(config),
            Err(reason) => {
                // Keep the file for analysis, but do not use it.
                let _ = fs::rename(path, path.with_extension("json.damaged"));
                Loaded::Damaged(reason)
            }
        }
    }

    /// Write the settings file safely.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        let temp = path.with_extension("json.tmp");
        fs::write(&temp, text)?;
        fs::rename(&temp, path)
    }
}

/// Folder for the settings file and the log file of the current user.
pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("SideClock")
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sideclock-test-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        dir.join("settings.json")
    }

    #[test]
    fn file_from_build_m2_gets_new_defaults() {
        let text = r#"{"version":2,"hide_on_fullscreen":false,"monitors":[]}"#;
        let c = Config::parse(text).unwrap();
        assert!(c.defaults.show_date);
        assert!(c.defaults.show_seconds);
        assert_eq!(c.defaults.time_format, "");
        assert_eq!(c.defaults.date_format, "");
    }

    #[test]
    fn format_settings_are_saved_and_read() {
        let c = Config {
            defaults: ClockSettings {
                show_date: false,
                time_format: "HH:mm".into(),
                date_format: "ddd d MMM".into(),
                ..ClockSettings::default()
            },
            favorite_fonts: vec!["Arial".into()],
            ..Config::default()
        };
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(Config::parse(&text).unwrap(), c);
    }

    #[test]
    fn format_settings_of_build_m4b2_move_to_clock_settings() {
        // One setting for all clocks, a monitor with own settings (no format
        // fields yet), and a monitor that uses the default settings.
        let text = r#"{"version":2,"show_date":false,"show_seconds":false,"time_format":"HH:mm","date_format":"d MMM",
            "defaults":{"font":"Arial"},
            "monitors":[{"model":"gsm7727","instance":"a","enabled":true,"name":"LG","custom":{"font":"Jost"}},
                        {"model":"dela246","instance":"b","enabled":true,"name":"Dell"}]}"#;
        let c = Config::parse(text).unwrap();
        for s in [
            c.defaults.clone(),
            c.clock_settings("gsm7727", "a", 1),
            c.clock_settings("dela246", "b", 1),
        ] {
            assert!(!s.show_date);
            assert!(!s.show_seconds);
            assert_eq!(
                (s.time_format.as_str(), s.date_format.as_str()),
                ("HH:mm", "d MMM")
            );
        }
        assert_eq!(c.defaults.font, "Arial");
        assert_eq!(c.clock_settings("gsm7727", "a", 1).font, "Jost");
        assert!(c.monitors[1].custom.is_none());
    }

    #[test]
    fn fonts_in_use_lists_each_font_once() {
        let mut c = Config::default();
        c.set_custom(
            "a",
            "1",
            "A",
            1,
            Some(ClockSettings {
                font: "Arial".into(),
                ..ClockSettings::default()
            }),
        );
        c.set_custom("b", "1", "B", 1, Some(ClockSettings::default()));
        assert_eq!(
            c.fonts_in_use(),
            vec!["Arial".to_string(), DEFAULT_FONT.to_string()]
        );
    }

    #[test]
    fn file_from_build_m3_gets_default_position() {
        let text = r#"{"version":2,"monitors":[{"model":"gsm7727","instance":"a","enabled":true,"name":"LG"}]}"#;
        let c = Config::parse(text).unwrap();
        assert_eq!(c.defaults, ClockSettings::default());
        assert_eq!(
            c.clock_settings("gsm7727", "a", 1),
            ClockSettings::default()
        );
    }

    #[test]
    fn monitor_with_own_settings() {
        let mut c = Config::default();
        c.set_enabled("gsm7727", "a", "LG", 1, true);
        let own = ClockSettings {
            horizontal: HorizontalPosition::Left,
            text_align: TextAlign::Right,
            ..ClockSettings::default()
        };
        assert!(c.set_custom("gsm7727", "a", "LG", 1, Some(own.clone())));
        assert_eq!(c.clock_settings("gsm7727", "a", 1), own);
        // A selection change keeps the own settings.
        c.set_enabled("gsm7727", "a", "LG", 1, false);
        assert_eq!(c.custom_settings("gsm7727", "a", 1), Some(&own));
        // Back to the default settings.
        assert!(c.set_custom("gsm7727", "a", "LG", 1, None));
        assert_eq!(c.clock_settings("gsm7727", "a", 1), c.defaults);
        // Own settings for a monitor that is not in the file: added with no clock.
        assert!(c.set_custom("dela246", "b", "Dell", 1, Some(own)));
        assert!(!c.is_enabled("dela246", "b", 1));
    }

    #[test]
    fn position_settings_round_trip_and_limits() {
        let c = Config {
            defaults: ClockSettings {
                vertical: VerticalEdge::Top,
                horizontal: HorizontalPosition::Center,
                offset_x: -5,
                offset_y: 99_999,
                text_align: TextAlign::Left,
                text_color: Rgb(1, 2, 3),
                ..ClockSettings::default()
            },
            ..Config::default()
        };
        let text = serde_json::to_string(&c).unwrap();
        assert!(text.contains(r#""vertical":"top""#));
        assert!(text.contains(r#""horizontal":"center""#));
        assert_eq!(Config::parse(&text).unwrap(), c);
        let used = c.clock_settings("x", "y", 1);
        assert_eq!((used.offset_x, used.offset_y), (0, MAX_OFFSET));
    }

    #[test]
    fn colors_as_text() {
        assert_eq!(Rgb(255, 128, 0).to_hex(), "#FF8000");
        assert_eq!(Rgb::from_hex("#ff8000"), Some(Rgb(255, 128, 0)));
        assert_eq!(Rgb::from_hex(" 00ff00 "), Some(Rgb(0, 255, 0)));
        assert_eq!(Rgb::from_hex("#12345"), None);
        assert_eq!(Rgb::from_hex("#GG0000"), None);
        assert_eq!(Rgb::from_hex("#ÄÄ0000"), None);
    }

    #[test]
    fn appearance_defaults_and_limits() {
        let d = ClockSettings::default();
        assert_eq!(d.background_alpha(), 171);
        let text = r#"{"version":2,"defaults":{"vertical":"top"}}"#;
        let c = Config::parse(text).unwrap();
        assert_eq!(c.defaults.font, DEFAULT_FONT);
        assert_eq!(c.defaults.text_color, Rgb::WHITE);
        let bad = ClockSettings {
            font: "  ".into(),
            font_size: 999,
            background_opacity: 250,
            ..d.clone()
        };
        let l = bad.limited();
        assert_eq!(
            (l.font.as_str(), l.font_size, l.background_opacity),
            (DEFAULT_FONT, MAX_FONT_SIZE, 100)
        );
        let long = ClockSettings {
            font: "x".repeat(40),
            ..d
        };
        assert_eq!(long.limited().font, DEFAULT_FONT);
    }

    #[test]
    fn bad_color_in_file_is_reported() {
        let text = r##"{"version":2,"defaults":{"text_color":"red"}}"##;
        assert!(Config::parse(text).is_err());
        let text = r##"{"version":2,"defaults":{"text_color":"#FF0000"}}"##;
        assert_eq!(
            Config::parse(text).unwrap().defaults.text_color,
            Rgb(255, 0, 0)
        );
    }

    #[test]
    fn unknown_monitor_is_off() {
        let c = Config::default();
        assert!(!c.is_enabled("gsm7727", "a", 1));
    }

    #[test]
    fn monitor_without_hardware_data_is_never_selected() {
        let mut c = Config::default();
        assert!(!c.set_enabled("", "x", "DISPLAY5", 1, true));
        assert!(!c.is_enabled("", "x", 1));
        assert!(c.monitors.is_empty());
    }

    #[test]
    fn reconnect_on_changed_connector_keeps_selection() {
        // Test case TC-4: the connector part changed from uid512 to uid516.
        let mut c = Config::default();
        c.set_enabled("gsm7727", "5&2cacaf54&0&uid512", "34GK950F", 1, true);
        c.set_enabled("dela246", "5&37e83992&0&uid4357", "AW3225QF", 1, false);
        assert!(c.is_enabled("gsm7727", "5&2cacaf54&0&uid516", 1));
        assert!(!c.is_enabled("dela246", "5&37e83992&0&uid9999", 1));
        // A later change updates the same entry. No second entry is made.
        assert!(c.set_enabled("gsm7727", "5&2cacaf54&0&uid516", "34GK950F", 1, false));
        assert_eq!(c.monitors.len(), 2);
        assert!(!c.is_enabled("gsm7727", "5&2cacaf54&0&uid512", 1));
    }

    #[test]
    fn two_monitors_of_the_same_model_need_the_same_connector() {
        let mut c = Config::default();
        c.set_enabled("abc1234", "left", "Twin", 2, true);
        c.set_enabled("abc1234", "right", "Twin", 2, false);
        assert_eq!(c.monitors.len(), 2);
        assert!(c.is_enabled("abc1234", "left", 2));
        assert!(!c.is_enabled("abc1234", "right", 2));
        // Connector changed: counts as a new monitor, so no clock.
        assert!(!c.is_enabled("abc1234", "other", 2));
        // Only one of the two is connected: still matched by connector.
        assert!(c.is_enabled("abc1234", "left", 1));
        assert!(!c.is_enabled("abc1234", "other", 1));
    }

    #[test]
    fn second_monitor_of_a_saved_model_is_new() {
        let mut c = Config::default();
        c.set_enabled("abc1234", "left", "Twin", 1, true);
        // A second monitor of the same model is connected.
        assert!(c.is_enabled("abc1234", "left", 2));
        assert!(!c.is_enabled("abc1234", "right", 2));
    }

    #[test]
    fn save_and_load_keeps_selection() {
        let path = temp_file("roundtrip");
        let mut c = Config::default();
        assert!(c.set_enabled("mon-a", "1", "IPS", 1, true));
        assert!(c.set_enabled("mon-b", "2", "OLED", 1, false));
        assert!(!c.set_enabled("mon-a", "1", "IPS", 1, true));
        c.save(&path).unwrap();
        // Save a second time: the old file must be replaced.
        c.save(&path).unwrap();
        match Config::load(&path) {
            Loaded::Ok(loaded) => {
                assert_eq!(loaded, c);
                assert!(loaded.is_enabled("mon-a", "1", 1));
                assert!(!loaded.is_enabled("mon-b", "2", 1));
            }
            _ => panic!("file not loaded"),
        }
    }

    #[test]
    fn version_1_file_is_converted() {
        // Content of a real settings file from the first M1 test.
        let text = r#"{
          "version": 1,
          "monitors": {
            "\\\\?\\display#dela246#5&37e83992&0&uid4357#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}": { "enabled": false, "name": "AW3225QF" },
            "\\\\?\\display#gsm7727#5&2cacaf54&0&uid512#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}": { "enabled": true, "name": "34GK950F" },
            "\\\\?\\display#gsm7727#5&2cacaf54&0&uid516#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}": { "enabled": true, "name": "34GK950F" }
          }
        }"#;
        let c = Config::parse(text).unwrap();
        assert_eq!(c.version, CURRENT_VERSION);
        assert_eq!(c.monitors.len(), 3);
        assert!(!c.is_enabled("dela246", "5&37e83992&0&uid4357", 1));
        // Two saved entries for the model: matched by connector.
        assert!(c.is_enabled("gsm7727", "5&2cacaf54&0&uid516", 1));
        assert!(c.is_enabled("gsm7727", "5&2cacaf54&0&uid512", 1));
        // A third connector value: both saved entries agree, so the clock shows.
        assert!(c.is_enabled("gsm7727", "5&2cacaf54&0&uid520", 1));
    }

    #[test]
    fn full_screen_option_is_on_if_the_file_does_not_have_it() {
        let text =
            r#"{"version": 2, "monitors": [{"model":"gsm7727","instance":"a","enabled":true}]}"#;
        let c = Config::parse(text).unwrap();
        assert!(c.is_hide_on_fullscreen("gsm7727", "a", 1));
        // A monitor that is not in the file: on.
        assert!(c.is_hide_on_fullscreen("dela246", "b", 1));
    }

    #[test]
    fn old_full_screen_option_moves_to_each_monitor() {
        // Files up to build M4f: one option for all clocks.
        let text = r#"{"version": 2, "hide_on_fullscreen": false, "monitors": [
            {"model":"gsm7727","instance":"a","enabled":true},
            {"model":"dela246","instance":"b","enabled":false,"hide_on_fullscreen":true}]}"#;
        let mut c = Config::parse(text).unwrap();
        assert!(!c.is_hide_on_fullscreen("gsm7727", "a", 1));
        // A value that is already in the entry is kept.
        assert!(c.is_hide_on_fullscreen("dela246", "b", 1));
        // New monitors: on.
        assert!(c.is_hide_on_fullscreen("abc1234", "c", 1));
        // Saved: no option for all clocks any more; off is written per monitor.
        let saved = serde_json::to_value(&c).unwrap();
        assert!(saved.get("hide_on_fullscreen").is_none());
        assert_eq!(saved.to_string().matches("hide_on_fullscreen").count(), 1);
        // The choice is per monitor and a selection change keeps it.
        assert!(c.set_hide_on_fullscreen("gsm7727", "a", "LG", 1, true));
        assert!(c.set_hide_on_fullscreen("dela246", "b", "Dell", 1, false));
        c.set_enabled("dela246", "b", "Dell", 1, true);
        assert!(c.is_hide_on_fullscreen("gsm7727", "a", 1));
        assert!(!c.is_hide_on_fullscreen("dela246", "b", 1));
    }

    #[test]
    fn missing_file_is_first_start() {
        let path = temp_file("missing");
        assert!(matches!(Config::load(&path), Loaded::Missing));
    }

    #[test]
    fn damaged_file_is_renamed_and_not_used() {
        let path = temp_file("damaged");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ this is not valid").unwrap();
        assert!(matches!(Config::load(&path), Loaded::Damaged(_)));
        assert!(!path.exists());
        assert!(path.with_extension("json.damaged").exists());
    }

    #[test]
    fn newer_file_version_is_not_used() {
        let path = temp_file("newer");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, r#"{"version": 999, "monitors": []}"#).unwrap();
        assert!(matches!(Config::load(&path), Loaded::Damaged(_)));
    }

    #[test]
    fn data_folder_is_named_sideclock() {
        // Product name SideClock (user decision 2026-12-16). The old
        // WindowsClock folder is not read (start fresh).
        assert_eq!(data_dir().file_name().unwrap(), "SideClock");
    }

    #[test]
    fn desktop_only_is_per_monitor_and_kept() {
        let mut c = Config::default();
        c.set_enabled("gsm7727", "a", "LG", 1, true);
        c.set_enabled("dela246", "b", "Dell", 1, true);
        assert!(!c.is_desktop_only("gsm7727", "a", 1));
        assert!(c.set_desktop_only("gsm7727", "a", "LG", 1, true));
        assert!(!c.set_desktop_only("gsm7727", "a", "LG", 1, true));
        assert!(c.is_desktop_only("gsm7727", "a", 1));
        assert!(!c.is_desktop_only("dela246", "b", 1));
        // A change of the clock selection keeps the choice.
        c.set_enabled("gsm7727", "a", "LG", 1, false);
        c.set_enabled("gsm7727", "a", "LG", 1, true);
        assert!(c.is_desktop_only("gsm7727", "a", 1));
        // Saved and read again. Off is not written to the file.
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(text.matches("desktop_only").count(), 1);
        let back = Config::parse(&text).unwrap();
        assert!(back.is_desktop_only("gsm7727", "a", 1));
        assert!(!back.is_desktop_only("dela246", "b", 1));
    }

    #[test]
    fn click_through_is_per_monitor_and_kept() {
        let mut c = Config::default();
        c.set_enabled("gsm7727", "a", "LG", 1, true);
        c.set_enabled("dela246", "b", "Dell", 1, true);
        assert!(!c.is_click_through("gsm7727", "a", 1));
        assert!(c.set_click_through("gsm7727", "a", "LG", 1, true));
        assert!(!c.set_click_through("gsm7727", "a", "LG", 1, true));
        assert!(!c.is_click_through("dela246", "b", 1));
        c.set_enabled("gsm7727", "a", "LG", 1, false);
        c.set_enabled("gsm7727", "a", "LG", 1, true);
        assert!(c.is_click_through("gsm7727", "a", 1));
        // Off is not written to the file.
        let text = serde_json::to_string(&c).unwrap();
        assert_eq!(text.matches("click_through").count(), 1);
        let back = Config::parse(&text).unwrap();
        assert!(back.is_click_through("gsm7727", "a", 1));
        // Unknown monitor: added with no clock.
        assert!(c.set_click_through("abc1234", "c", "X", 1, true));
        assert!(!c.is_enabled("abc1234", "c", 1));
    }

    #[test]
    fn position_is_locked_by_default_and_in_old_files() {
        assert!(Config::default().position_locked);
        let c = Config::parse(r#"{"version":2,"monitors":[]}"#).unwrap();
        assert!(c.position_locked);
        let unlocked = Config {
            position_locked: false,
            ..Config::default()
        };
        let text = serde_json::to_string(&unlocked).unwrap();
        assert!(!Config::parse(&text).unwrap().position_locked);
    }

    #[test]
    fn text_size_limit_is_200() {
        let size = |font_size| {
            ClockSettings {
                font_size,
                ..ClockSettings::default()
            }
            .limited()
            .font_size
        };
        assert_eq!(size(500), 200);
        assert_eq!(size(150), 150);
        assert_eq!(size(2), 8);
    }

    #[test]
    fn background_style_default_and_file_names() {
        assert_eq!(
            ClockSettings::default().background_style,
            BackgroundStyle::Box
        );
        let text = r#"{"version":2,"defaults":{"background_style":"outline"}}"#;
        let c = Config::parse(text).unwrap();
        assert_eq!(c.defaults.background_style, BackgroundStyle::Outline);
        let saved = serde_json::to_string(&ClockSettings {
            background_style: BackgroundStyle::None,
            ..ClockSettings::default()
        })
        .unwrap();
        assert!(saved.contains(r#""background_style":"none""#));
    }
}
