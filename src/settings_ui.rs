//! Content of the settings window (FR-26), build M4a.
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
    ClockSettings, Config, HorizontalPosition, MAX_OFFSET, TextAlign, VerticalEdge,
};
use egui::Ui;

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
    Monitors,
    Position,
    Appearance,
    Format,
    General,
}

/// Which settings the Position tab changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Defaults,
    /// Index in the monitor list.
    Monitor(usize),
}

pub struct SettingsState {
    pub config: Config,
    monitors: Vec<MonitorEntry>,
    tab: Tab,
    target: Target,
}

impl SettingsState {
    pub fn new(config: Config, monitors: Vec<MonitorEntry>) -> Self {
        SettingsState {
            config,
            monitors,
            tab: Tab::Monitors,
            target: Target::Defaults,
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
                for (tab, text) in [
                    (Tab::Monitors, "Monitors"),
                    (Tab::Position, "Position"),
                    (Tab::Appearance, "Appearance"),
                    (Tab::Format, "Format"),
                    (Tab::General, "General"),
                ] {
                    ui.selectable_value(&mut self.tab, tab, text);
                }
            });
            ui.add_space(4.0);
        });

        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Monitors => self.monitors_tab(ui),
            Tab::Position => self.position_tab(ui),
            Tab::Appearance => {
                ui.heading("Appearance");
                ui.label("Font, text size, text color, and background come in build M4b.");
            }
            Tab::Format => self.format_tab(ui),
            Tab::General => self.general_tab(ui),
        });

        self.config != before
    }

    fn monitors_tab(&mut self, ui: &mut Ui) {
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
                });
            });
        }
    }

    fn position_tab(&mut self, ui: &mut Ui) {
        ui.heading("Position");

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
            egui::ComboBox::from_id_salt("target")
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

        position_controls(ui, &mut settings);
        ui.add_space(12.0);

        match &monitor {
            None => {
                self.config.defaults = settings;
                if ui.button("Reset the default settings").clicked() {
                    self.config.defaults = ClockSettings::default();
                }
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

    fn format_tab(&mut self, ui: &mut Ui) {
        ui.heading("Format");
        ui.checkbox(&mut self.config.show_date, "Show date");
        let custom_time = crate::timefmt::custom_pattern(&self.config.time_format).is_some();
        ui.add_enabled_ui(!custom_time, |ui| {
            ui.checkbox(&mut self.config.show_seconds, "Show seconds");
        });
        if custom_time {
            ui.weak("A custom time format is set. The format decides about seconds.");
        }
        ui.add_space(8.0);
        ui.label("Custom time and date formats with a live preview come in build M4b.");
    }

    fn general_tab(&mut self, ui: &mut Ui) {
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
        let mut state = SettingsState::new(Config::default(), monitors());
        for tab in [
            Tab::Monitors,
            Tab::Position,
            Tab::Appearance,
            Tab::Format,
            Tab::General,
        ] {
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
    fn missing_monitor_target_falls_back_to_defaults() {
        let Some(ctx) = context() else {
            return;
        };
        let mut state = SettingsState::new(Config::default(), monitors());
        state.tab = Tab::Position;
        state.target = Target::Monitor(42);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            state.ui(ui);
        });
        output.textures_delta.clear();
        assert_eq!(state.target, Target::Defaults);
    }
}
