//! Content of the settings window (FR-26), builds M4a and M4b.
//!
//! Only egui calls, no Windows calls, so the content can be tested on any
//! system. The window frame (native window, fonts, saving, telling the clock
//! process) is in `settings_app`, which runs only on Windows.
//!
//! Rules (user decisions 2026-12-15):
//! - A change takes effect at once and is saved at once. No OK or Cancel.
//! - One set of default settings. Each monitor uses them or has its own.
//! - Tabs: Monitors, Position, Appearance, Format, General.

use crate::config::{
    ClockSettings, Config, HorizontalPosition, MAX_FONT_SIZE, MAX_OFFSET, MIN_FONT_SIZE, Rgb,
    TextAlign, VerticalEdge,
};
use egui::Ui;

/// Clock text for the current time with the given settings, made by Windows.
pub struct FormatPreview {
    /// The text as the clock shows it (time, then date on a second line).
    pub text: String,
    /// Why the custom time format is not used (then the regional format is).
    pub time_problem: Option<String>,
    /// Why the custom date format is not used (then the regional format is).
    pub date_problem: Option<String>,
}

/// Function that makes the preview. On Windows it calls the Windows format
/// functions; in tests it is a simple stand-in.
pub type PreviewFn = Box<dyn Fn(&ClockSettings) -> FormatPreview>;

/// One connected monitor, as the settings window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorEntry {
    /// Text for the user, for example `34GK950F (3440 x 1440)`.
    pub label: String,
    pub model: String,
    pub instance: String,
    pub name: String,
    /// Number of connected monitors with the same model code.
    pub same_model: usize,
    /// False if Windows gave no hardware data. Such a monitor cannot be used.
    pub stable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    /// Monitors and program options (user decision 2026-12-16: the Monitors
    /// and General tabs are one tab named "System").
    System,
    Format,
    Position,
    Appearance,
}

/// Which settings the Position tab changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Target {
    Defaults,
    /// Index in the monitor list.
    Monitor(usize),
}

pub struct SettingsState {
    pub config: Config,
    monitors: Vec<MonitorEntry>,
    /// Names of the installed fonts, sorted.
    fonts: Vec<String>,
    preview: PreviewFn,
    tab: Tab,
    target: Target,
    /// Text in the font search field.
    font_filter: String,
    /// Font that the list showed last time, to scroll to a new selection.
    font_shown: String,
    /// Text in the color fields while the user types.
    text_hex: String,
    background_hex: String,
}

/// Tabs in the order of the tab bar. Format is second (user decision
/// 2026-12-16).
const TABS: [(Tab, &str); 4] = [
    (Tab::System, "System"),
    (Tab::Format, "Format"),
    (Tab::Position, "Position"),
    (Tab::Appearance, "Appearance"),
];

/// Which part of the clock settings a tab shows.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Part {
    Position,
    Appearance,
    Format,
}

impl SettingsState {
    pub fn new(
        config: Config,
        monitors: Vec<MonitorEntry>,
        fonts: Vec<String>,
        preview: PreviewFn,
    ) -> Self {
        SettingsState {
            config,
            monitors,
            fonts,
            preview,
            tab: Tab::System,
            target: Target::Defaults,
            font_filter: String::new(),
            font_shown: String::new(),
            text_hex: String::new(),
            background_hex: String::new(),
        }
    }

    /// Use settings that were changed outside the window (for example in the
    /// clock menu). The open tab and the selected target stay.
    pub fn replace_config(&mut self, config: Config) {
        self.config = config;
    }

    /// Show the window content. Returns true if the settings changed.
    pub fn ui(&mut self, ui: &mut Ui) -> bool {
        let before = self.config.clone();

        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for (tab, text) in TABS {
                    ui.selectable_value(&mut self.tab, tab, text);
                }
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::System => self.system_tab(ui),
            Tab::Format => self.clock_settings_tab(ui, Part::Format),
            Tab::Position => self.clock_settings_tab(ui, Part::Position),
            Tab::Appearance => self.clock_settings_tab(ui, Part::Appearance),
        });

        self.config != before
    }

    fn system_tab(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("system")
            .show(ui, |ui| {
                self.monitors_section(ui);
                ui.add_space(16.0);
                self.general_section(ui);
            });
    }

    fn monitors_section(&mut self, ui: &mut Ui) {
        ui.heading("Monitors");
        ui.label("Select the monitors that show a clock. Changes apply at once.");
        ui.add_space(8.0);
        if self.monitors.is_empty() {
            ui.label("Windows reports no monitors.");
        }
        for index in 0..self.monitors.len() {
            let m = self.monitors[index].clone();
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                if !m.stable {
                    ui.label(&m.label);
                    ui.weak(
                        "Windows gives no hardware data for this monitor. It cannot show a clock.",
                    );
                    return;
                }
                let mut enabled = self.config.is_enabled(&m.model, &m.instance, m.same_model);
                if ui
                    .checkbox(&mut enabled, format!("Show clock on {}", m.label))
                    .changed()
                {
                    self.config
                        .set_enabled(&m.model, &m.instance, &m.name, m.same_model, enabled);
                }
                let mut own = self
                    .config
                    .custom_settings(&m.model, &m.instance, m.same_model)
                    .is_some();
                ui.horizontal(|ui| {
                    let before = own;
                    ui.radio_value(&mut own, false, "Use the default settings");
                    ui.radio_value(&mut own, true, "Own settings");
                    if own != before {
                        let custom = own.then(|| self.config.defaults.clone());
                        self.config.set_custom(
                            &m.model,
                            &m.instance,
                            &m.name,
                            m.same_model,
                            custom,
                        );
                    }
                    if ui.button("Edit position...").clicked() {
                        self.target = Target::Monitor(index);
                        self.tab = Tab::Position;
                    }
                    if ui.button("Edit appearance...").clicked() {
                        self.target = Target::Monitor(index);
                        self.tab = Tab::Appearance;
                    }
                });
            });
        }
    }

    /// Position or Appearance tab: the same selector (default settings or
    /// one monitor), then the controls of that part.
    fn clock_settings_tab(&mut self, ui: &mut Ui, part: Part) {
        ui.heading(match part {
            Part::Position => "Position",
            Part::Appearance => "Appearance",
            Part::Format => "Format",
        });

        // Choice of the settings to change.
        let target_text = |state: &SettingsState, target: Target| match target {
            Target::Defaults => "Default settings".to_string(),
            Target::Monitor(i) => state
                .monitors
                .get(i)
                .map_or_else(|| "Default settings".to_string(), |m| m.label.clone()),
        };
        let current = target_text(self, self.target);
        ui.horizontal(|ui| {
            ui.label("Settings for:");
            egui::ComboBox::from_id_salt(("target", part))
                .selected_text(current)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.target, Target::Defaults, "Default settings");
                    for (i, m) in self.monitors.iter().enumerate() {
                        if m.stable {
                            ui.selectable_value(
                                &mut self.target,
                                Target::Monitor(i),
                                m.label.clone(),
                            );
                        }
                    }
                });
        });
        ui.add_space(8.0);

        let monitor = match self.target {
            Target::Defaults => None,
            Target::Monitor(i) => match self.monitors.get(i) {
                Some(m) => Some(m.clone()),
                None => {
                    self.target = Target::Defaults;
                    None
                }
            },
        };

        let mut settings = match &monitor {
            None => self.config.defaults.clone(),
            Some(m) => match self
                .config
                .custom_settings(&m.model, &m.instance, m.same_model)
            {
                Some(own) => own.clone(),
                None => {
                    ui.label("This monitor uses the default settings.");
                    if ui.button("Give this monitor its own settings").clicked() {
                        let copy = self.config.defaults.clone();
                        self.config.set_custom(
                            &m.model,
                            &m.instance,
                            &m.name,
                            m.same_model,
                            Some(copy),
                        );
                    }
                    return;
                }
            },
        };

        match part {
            Part::Position => position_controls(ui, &mut settings),
            Part::Appearance => self.appearance_controls(ui, &mut settings),
            Part::Format => self.format_controls(ui, &mut settings),
        }
        ui.add_space(12.0);

        match &monitor {
            None => {
                let (button, reset): (&str, fn(&mut ClockSettings)) = match part {
                    Part::Position => ("Reset the default position", reset_position),
                    Part::Appearance => ("Reset the default appearance", reset_appearance),
                    Part::Format => ("Reset the default format", reset_format),
                };
                if ui.button(button).clicked() {
                    reset(&mut settings);
                }
                self.config.defaults = settings;
            }
            Some(m) => {
                self.config.set_custom(
                    &m.model,
                    &m.instance,
                    &m.name,
                    m.same_model,
                    Some(settings),
                );
                if ui
                    .button("Use the default settings for this monitor")
                    .clicked()
                {
                    self.config
                        .set_custom(&m.model, &m.instance, &m.name, m.same_model, None);
                }
            }
        }
    }

    fn format_controls(&mut self, ui: &mut Ui, s: &mut ClockSettings) {
        ui.checkbox(&mut s.show_date, "Show date");
        let custom_time = crate::timefmt::used_time_pattern(&s.time_format).is_some();
        ui.add_enabled_ui(!custom_time, |ui| {
            ui.checkbox(&mut s.show_seconds, "Show seconds");
        });
        if custom_time {
            ui.weak("A custom time format is set. The format decides about seconds.");
        }
        ui.add_space(8.0);

        let preview = (self.preview)(s);
        egui::Grid::new("formats")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Custom time format");
                // Fixed ids: the note under "Show seconds" appears with the
                // first typed letter, and an automatic id would then change
                // and the field would lose the focus (M4c test).
                ui.add(
                    egui::TextEdit::singleline(&mut s.time_format)
                        .id(format_field_id("time", self.target))
                        .hint_text("Empty: regional format")
                        .desired_width(200.0),
                );
                ui.end_row();
                ui.label("Custom date format");
                ui.add(
                    egui::TextEdit::singleline(&mut s.date_format)
                        .id(format_field_id("date", self.target))
                        .hint_text("Empty: regional format")
                        .desired_width(200.0),
                );
                ui.end_row();
                ui.label("Preview");
                ui.group(|ui| {
                    ui.label(egui::RichText::new(&preview.text).size(16.0));
                });
                ui.end_row();
            });
        for problem in [&preview.time_problem, &preview.date_problem]
            .into_iter()
            .flatten()
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Custom {problem}. The clock uses the regional format."),
            );
        }
        ui.add_space(8.0);
        // Closed at start (user decision 2026-12-16).
        egui::CollapsingHeader::new("Format patterns")
            .default_open(false)
            .show(ui, |ui| {
                egui::Grid::new("patterns")
                    .num_columns(4)
                    .spacing([16.0, 2.0])
                    .striped(true)
                    .show(ui, |ui| {
                        for row in PATTERN_HELP.chunks(2) {
                            for (pattern, meaning) in row {
                                ui.monospace(*pattern);
                                ui.label(*meaning);
                            }
                            ui.end_row();
                        }
                    });
                ui.weak("Put other text in single quotes, for example: HH:mm 'h'");
            });
    }

    fn appearance_controls(&mut self, ui: &mut Ui, s: &mut ClockSettings) {
        egui::Grid::new("appearance")
            .num_columns(2)
            .spacing([16.0, 8.0])
            .show(ui, |ui| {
                ui.label("Font");
                ui.vertical(|ui| {
                    // A search field and a list in the tab, not a drop-down:
                    // a text field in a drop-down closes it on click (M4b test).
                    ui.add(
                        egui::TextEdit::singleline(&mut self.font_filter)
                            .id(egui::Id::unique("font search"))
                            .hint_text("Search fonts")
                            .desired_width(260.0),
                    );
                    let filter = self.font_filter.to_lowercase();
                    let matches =
                        |name: &String| filter.is_empty() || name.to_lowercase().contains(&filter);
                    // Sections at the top (user decision 2026-12-15): favorites
                    // (star button) and the fonts that the clocks use now.
                    let favorites: Vec<String> = self
                        .config
                        .favorite_fonts
                        .iter()
                        .filter(|n| matches(n))
                        .cloned()
                        .collect();
                    let in_use: Vec<String> = self
                        .config
                        .fonts_in_use()
                        .into_iter()
                        .filter(|n| matches(n))
                        .collect();
                    let all: Vec<String> =
                        self.fonts.iter().filter(|n| matches(n)).cloned().collect();
                    // Scroll to the selected font when it changes from outside
                    // the list (first view, other monitor, reset).
                    let scroll = self.font_shown != s.font;
                    let mut toggled: Option<String> = None;
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("fonts")
                            .max_height(200.0)
                            .min_scrolled_height(200.0)
                            .show(ui, |ui| {
                                ui.set_width(270.0);
                                let sections = [
                                    ("Favorites", &favorites, false),
                                    ("In use", &in_use, false),
                                    ("All fonts", &all, true),
                                ];
                                for (title, names, scroll_here) in sections {
                                    if names.is_empty() {
                                        continue;
                                    }
                                    ui.label(egui::RichText::new(title).strong());
                                    for name in names {
                                        ui.horizontal(|ui| {
                                            let favorite =
                                                self.config.favorite_fonts.contains(name);
                                            let star = if favorite { "★" } else { "☆" };
                                            let hint = if favorite {
                                                "Remove from favorites"
                                            } else {
                                                "Add to favorites"
                                            };
                                            if ui
                                                .add(egui::Button::new(star).frame(false))
                                                .on_hover_text(hint)
                                                .clicked()
                                            {
                                                toggled = Some(name.clone());
                                            }
                                            let response = ui.selectable_value(
                                                &mut s.font,
                                                name.clone(),
                                                name,
                                            );
                                            if scroll && scroll_here && *name == s.font {
                                                response.scroll_to_me(Some(egui::Align::Center));
                                            }
                                        });
                                    }
                                    ui.add_space(4.0);
                                }
                                if all.is_empty() {
                                    ui.weak("No font matches the search.");
                                }
                            });
                    });
                    if let Some(name) = toggled {
                        toggle_favorite(&mut self.config.favorite_fonts, &name);
                    }
                    self.font_shown = s.font.clone();
                    if !self.fonts.is_empty() && !self.fonts.contains(&s.font) {
                        ui.weak("This font is not installed. Windows uses a similar font.");
                    }
                });
                ui.end_row();

                ui.label("Text size");
                ui.add(
                    egui::Slider::new(&mut s.font_size, MIN_FONT_SIZE..=MAX_FONT_SIZE)
                        .integer()
                        .suffix(" pt"),
                );
                ui.end_row();

                ui.label("Text color");
                color_field(ui, "text_hex", &mut self.text_hex, &mut s.text_color);
                ui.end_row();

                ui.label("Background color");
                color_field(
                    ui,
                    "background_hex",
                    &mut self.background_hex,
                    &mut s.background_color,
                );
                ui.end_row();

                ui.label("Background opacity");
                ui.add(egui::Slider::new(&mut s.background_opacity, 0..=100).suffix(" %"));
                ui.end_row();
            });
        ui.weak("Text size is in points at 100 % Windows scaling.");
    }

    fn general_section(&mut self, ui: &mut Ui) {
        ui.heading("General");
        ui.checkbox(
            &mut self.config.hide_on_fullscreen,
            "Hide clock for full-screen applications",
        );
        ui.weak("When this is off, the clock stays in front of full-screen windows.");
        ui.add_space(8.0);
        ui.label("Start at sign-in comes in build M5.");
    }
}

/// Id of a custom format field. Fixed, so that the focus stays while the
/// layout above the field changes.
fn format_field_id(kind: &str, target: Target) -> egui::Id {
    egui::Id::unique(("format field", kind, target))
}

/// Windows format patterns for the help list (pattern, meaning).
const PATTERN_HELP: [(&str, &str); 14] = [
    ("H / HH", "hour 0-23 / 00-23"),
    ("h / hh", "hour 1-12 / 01-12"),
    ("m / mm", "minute 0-59 / 00-59"),
    ("s / ss", "second 0-59 / 00-59"),
    ("t / tt", "A or P / AM or PM"),
    ("d / dd", "day 1-31 / 01-31"),
    ("ddd", "day name, short (Mon)"),
    ("dddd", "day name (Monday)"),
    ("M / MM", "month 1-12 / 01-12"),
    ("MMM", "month name, short (Jan)"),
    ("MMMM", "month name (January)"),
    ("yy", "year, 2 digits"),
    ("yyyy", "year, 4 digits"),
    ("'text'", "text as written"),
];

fn reset_position(s: &mut ClockSettings) {
    let d = ClockSettings::default();
    s.vertical = d.vertical;
    s.horizontal = d.horizontal;
    s.offset_x = d.offset_x;
    s.offset_y = d.offset_y;
    s.text_align = d.text_align;
}

fn reset_format(s: &mut ClockSettings) {
    let d = ClockSettings::default();
    s.show_date = d.show_date;
    s.show_seconds = d.show_seconds;
    s.time_format = d.time_format;
    s.date_format = d.date_format;
}

/// Add a font to the favorites, or remove it. The list stays sorted.
fn toggle_favorite(favorites: &mut Vec<String>, name: &str) {
    if let Some(i) = favorites.iter().position(|n| n == name) {
        favorites.remove(i);
    } else {
        favorites.push(name.to_string());
        favorites.sort_by_key(|n| n.to_lowercase());
    }
}

fn reset_appearance(s: &mut ClockSettings) {
    let d = ClockSettings::default();
    s.font = d.font;
    s.font_size = d.font_size;
    s.text_color = d.text_color;
    s.background_color = d.background_color;
    s.background_opacity = d.background_opacity;
}

/// Color button with a picker, and a text field for `#RRGGBB`. `buffer`
/// keeps the typed text until it is a valid color.
fn color_field(ui: &mut Ui, id: &str, buffer: &mut String, color: &mut Rgb) {
    ui.horizontal(|ui| {
        let mut rgb = [color.0, color.1, color.2];
        if egui::color_picker::color_edit_button_srgb(ui, &mut rgb).changed() {
            *color = Rgb(rgb[0], rgb[1], rgb[2]);
        }
        let id = egui::Id::unique(("color field", id));
        if !ui.memory(|m| m.has_focus(id)) {
            *buffer = color.to_hex();
        }
        let response = ui.add(
            egui::TextEdit::singleline(buffer)
                .id(id)
                .desired_width(80.0)
                .char_limit(7),
        );
        if response.changed()
            && let Some(typed) = Rgb::from_hex(buffer)
        {
            *color = typed;
        }
    });
}

/// Controls for position and text alignment of one set of settings.
fn position_controls(ui: &mut Ui, s: &mut ClockSettings) {
    egui::Grid::new("position")
        .num_columns(2)
        .spacing([16.0, 8.0])
        .show(ui, |ui| {
            ui.label("Edge of the monitor");
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.vertical, VerticalEdge::Top, "Top");
                ui.radio_value(&mut s.vertical, VerticalEdge::Bottom, "Bottom");
            });
            ui.end_row();

            ui.label("Position along the edge");
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.horizontal, HorizontalPosition::Left, "Left");
                ui.radio_value(&mut s.horizontal, HorizontalPosition::Center, "Center");
                ui.radio_value(&mut s.horizontal, HorizontalPosition::Right, "Right");
            });
            ui.end_row();

            let side = match s.horizontal {
                HorizontalPosition::Left => "Distance from the left edge",
                HorizontalPosition::Center => "Distance from the side edge (not used)",
                HorizontalPosition::Right => "Distance from the right edge",
            };
            ui.label(side);
            ui.add_enabled(
                s.horizontal != HorizontalPosition::Center,
                egui::DragValue::new(&mut s.offset_x)
                    .range(0..=MAX_OFFSET)
                    .suffix(" px"),
            );
            ui.end_row();

            let edge = match s.vertical {
                VerticalEdge::Top => "Distance from the top edge",
                VerticalEdge::Bottom => "Distance from the bottom edge",
            };
            ui.label(edge);
            ui.add(
                egui::DragValue::new(&mut s.offset_y)
                    .range(0..=MAX_OFFSET)
                    .suffix(" px"),
            );
            ui.end_row();

            ui.label("Text alignment");
            ui.horizontal(|ui| {
                ui.radio_value(&mut s.text_align, TextAlign::Left, "Left");
                ui.radio_value(&mut s.text_align, TextAlign::Center, "Center");
                ui.radio_value(&mut s.text_align, TextAlign::Right, "Right");
            });
            ui.end_row();
        });
    ui.weak("Distances are in pixels at 100 % Windows scaling.");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitors() -> Vec<MonitorEntry> {
        vec![
            MonitorEntry {
                label: "34GK950F (3440 x 1440)".into(),
                model: "gsm7727".into(),
                instance: "a".into(),
                name: "34GK950F".into(),
                same_model: 1,
                stable: true,
            },
            MonitorEntry {
                label: "DISPLAY5 (no hardware data)".into(),
                model: String::new(),
                instance: "x".into(),
                name: "DISPLAY5".into(),
                same_model: 0,
                stable: false,
            },
        ]
    }

    fn state() -> SettingsState {
        SettingsState::new(
            Config::default(),
            monitors(),
            vec!["Arial".into(), "Segoe UI Semibold".into()],
            Box::new(|c: &ClockSettings| FormatPreview {
                text: format!("12:34\n{}", c.date_format),
                time_problem: (c.time_format == "bad").then(|| "bad".to_string()),
                date_problem: None,
            }),
        )
    }

    #[test]
    fn favorites_toggle_and_stay_sorted() {
        let mut f = vec![];
        toggle_favorite(&mut f, "Jost");
        toggle_favorite(&mut f, "arial");
        assert_eq!(f, vec!["arial".to_string(), "Jost".to_string()]);
        toggle_favorite(&mut f, "Jost");
        assert_eq!(f, vec!["arial".to_string()]);
    }

    #[test]
    fn reset_format_changes_only_the_format() {
        let mut s = ClockSettings {
            show_date: false,
            time_format: "HH".into(),
            font_size: 20,
            ..ClockSettings::default()
        };
        reset_format(&mut s);
        assert!(s.show_date);
        assert_eq!((s.time_format.as_str(), s.font_size), ("", 20));
    }

    #[test]
    fn reset_functions_change_only_their_part() {
        let custom = ClockSettings {
            vertical: VerticalEdge::Top,
            offset_x: 99,
            font: "Arial".into(),
            font_size: 20,
            ..ClockSettings::default()
        };
        let mut a = custom.clone();
        reset_position(&mut a);
        assert_eq!(
            (a.vertical, a.offset_x, a.font.as_str(), a.font_size),
            (VerticalEdge::Bottom, 10, "Arial", 20)
        );
        let mut b = custom;
        reset_appearance(&mut b);
        assert_eq!(
            (b.vertical, b.offset_x, b.font_size),
            (VerticalEdge::Top, 99, 12)
        );
        assert_eq!(b.font, crate::config::DEFAULT_FONT);
    }

    /// Context with a font from the test system, so that egui can lay out
    /// text. None if no font file is found (then the test is skipped).
    fn context() -> Option<egui::Context> {
        let paths = [
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "C:\\Windows\\Fonts\\segoeui.ttf",
        ];
        let bytes = paths.iter().find_map(|p| std::fs::read(p).ok())?;
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::empty();
        fonts.font_data.insert(
            "test".into(),
            std::sync::Arc::new(egui::FontData::from_owned(bytes)),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts.families.insert(family, vec!["test".into()]);
        }
        ctx.set_fonts(fonts);
        Some(ctx)
    }

    #[test]
    fn every_tab_shows_without_change_or_panic() {
        let Some(ctx) = context() else {
            eprintln!("no test font found: test skipped");
            return;
        };
        let mut state = state();
        for (tab, _) in TABS {
            for target in [Target::Defaults, Target::Monitor(0), Target::Monitor(7)] {
                state.tab = tab;
                state.target = target;
                // Two passes: egui lays out on the first pass.
                for _ in 0..2 {
                    let mut changed = false;
                    let mut output =
                        ctx.run_ui(egui::RawInput::default(), |ui| changed |= state.ui(ui));
                    output.textures_delta.clear();
                    assert!(
                        !changed,
                        "{tab:?} {target:?} changed the settings without input"
                    );
                }
            }
        }
        assert_eq!(state.config, Config::default());
    }

    #[test]
    fn time_format_field_keeps_focus_while_typing() {
        // M4c test: after the first letter the field lost the focus, because
        // the note under "Show seconds" appeared above it.
        let Some(ctx) = context() else {
            return;
        };
        let mut state = state();
        state.tab = Tab::Format;
        state.target = Target::Defaults;
        let id = format_field_id("time", Target::Defaults);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            state.ui(ui);
        });
        output.textures_delta.clear();
        ctx.memory_mut(|m| m.request_focus(id));
        for letter in ["H", "H", ":", "m", "m"] {
            // The letter, then a pass without input (the new layout).
            for events in [vec![egui::Event::Text(letter.into())], Vec::new()] {
                let input = egui::RawInput {
                    events,
                    ..Default::default()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    state.ui(ui);
                });
                output.textures_delta.clear();
                assert!(
                    ctx.memory(|m| m.has_focus(id)),
                    "focus lost at '{}'",
                    state.config.defaults.time_format
                );
            }
        }
        assert_eq!(state.config.defaults.time_format, "HH:mm");
    }

    #[test]
    fn tab_order_is_system_format_position_appearance() {
        let order: Vec<Tab> = TABS.iter().map(|(tab, _)| *tab).collect();
        assert_eq!(
            order,
            [Tab::System, Tab::Format, Tab::Position, Tab::Appearance]
        );
        assert_eq!(TABS[0].1, "System");
    }

    #[test]
    fn missing_monitor_target_falls_back_to_defaults() {
        let Some(ctx) = context() else {
            return;
        };
        let mut state = state();
        state.tab = Tab::Position;
        state.target = Target::Monitor(42);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            state.ui(ui);
        });
        output.textures_delta.clear();
        assert_eq!(state.target, Target::Defaults);
    }
}
