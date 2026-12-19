//! Content of the settings window (FR-26), builds M4a and M4b.
//!
//! Only egui calls, no Windows calls, so the content can be tested on any
//! system. The window frame (native window, fonts, saving, telling the clock
//! process) is in `settings_app`, which runs only on Windows.
//!
//! Rules (user decisions 2026-12-15):
//! - A change takes effect at once and is saved at once. No OK or Cancel.
//! - One set of default settings. Each monitor uses them or has its own.
//! - Tabs: System (General, Monitors, About), Format, Appearance, Position.

use crate::config::{
    BackgroundStyle, ClockSettings, Config, HorizontalPosition, MAX_FONT_SIZE, MAX_OFFSET,
    MIN_FONT_SIZE, OUTLINE_WIDTH, Rgb, TextAlign, VerticalEdge,
};
use crate::instance::StartAtSignIn;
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// Font that the list showed last time. A change from outside the list
    /// (reset, file change) moves the list to the top.
    font_shown: String,
    /// Settings that the font list showed last time. None after the
    /// Appearance tab was closed: the list then opens at the top again.
    font_list_target: Option<Target>,
    /// Bottom edge of the tab content in the last frame (points). Used by
    /// the test that checks the default window size.
    content_bottom: f32,
    /// Right edge of the tab content in the last frame (points).
    content_right: f32,
    /// Web addresses that the user clicked (About section). The window
    /// program opens them in the browser.
    open_requests: Vec<String>,
    /// State of the start at sign-in, read by the window program from
    /// Windows. None: not known (the checkbox is greyed).
    start_at_sign_in: Option<StartAtSignIn>,
    /// The user changed the start at sign-in checkbox: the new value.
    sign_in_request: Option<bool>,
    /// The user clicked "Initial setup".
    setup_request: bool,
    /// The user clicked "Remove SideClock".
    remove_request: bool,
    /// Text in the color fields while the user types.
    text_hex: String,
    background_hex: String,
}

/// Size of the settings window at start (points, inner size). All tabs fit
/// without scrolling (test `every_tab_fits_the_default_window_size`).
pub const WINDOW_SIZE: [f32; 2] = [800.0, 800.0];
/// Smallest size of the settings window. Tabs then scroll.
pub const MIN_WINDOW_SIZE: [f32; 2] = [480.0, 360.0];
/// Space kept free above and below the window when it grows at start.
const SCREEN_MARGIN: f32 = 80.0;

/// Window height at start, if it must be different from `WINDOW_SIZE`:
/// higher when the content needs more (for example the System tab with
/// five or more monitors), lower on a small screen. `needed` is the content
/// height, `screen` the height of the monitor (points). The window is never
/// higher than the screen; on a small screen the tabs can then scroll.
pub fn start_height(needed: f32, screen: f32) -> Option<f32> {
    let limit = (screen - SCREEN_MARGIN).max(MIN_WINDOW_SIZE[1]);
    let height = needed.max(WINDOW_SIZE[1]).min(limit);
    (height != WINDOW_SIZE[1]).then_some(height)
}

/// Height of the font list in the Appearance tab (points).
const FONT_LIST_HEIGHT: f32 = 200.0;

/// Tabs in the order of the tab bar. Format second, Appearance third (user
/// decisions 2026-12-16).
const TABS: [(Tab, &str); 4] = [
    (Tab::System, "System"),
    (Tab::Format, "Format"),
    (Tab::Appearance, "Appearance"),
    (Tab::Position, "Position"),
];

/// Buttons in each monitor box: open a tab with the settings of that
/// monitor. Same order as the tabs.
const EDIT_BUTTONS: [(Tab, &str); 3] = [
    (Tab::Format, "Edit format..."),
    (Tab::Appearance, "Edit appearance..."),
    (Tab::Position, "Edit position..."),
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
            font_list_target: None,
            content_bottom: 0.0,
            content_right: 0.0,
            open_requests: Vec::new(),
            start_at_sign_in: None,
            sign_in_request: None,
            setup_request: false,
            remove_request: false,
            text_hex: String::new(),
            background_hex: String::new(),
        }
    }

    /// Height that the content of the open tab needed in the last frame,
    /// from the top of the window (points).
    pub fn needed_height(&self) -> f32 {
        // Bottom margin of the central panel.
        self.content_bottom + 8.0
    }

    /// Show the current state of the start at sign-in.
    pub fn set_start_at_sign_in(&mut self, state: StartAtSignIn) {
        self.start_at_sign_in = Some(state);
    }

    /// The new value if the user changed the start at sign-in checkbox.
    pub fn take_sign_in_request(&mut self) -> Option<bool> {
        self.sign_in_request.take()
    }

    /// True once after the user clicked "Remove SideClock".
    pub fn take_remove_request(&mut self) -> bool {
        std::mem::take(&mut self.remove_request)
    }

    /// True once after the user clicked "Initial setup".
    pub fn take_setup_request(&mut self) -> bool {
        std::mem::take(&mut self.setup_request)
    }

    /// Web addresses that the user clicked since the last call.
    pub fn take_open_requests(&mut self) -> Vec<String> {
        std::mem::take(&mut self.open_requests)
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

        if self.tab != Tab::Appearance {
            self.font_list_target = None;
        }
        egui::CentralPanel::default().show(ui, |ui| {
            // Each tab can scroll if the window is made smaller than
            // WINDOW_SIZE. At WINDOW_SIZE no tab needs to scroll (test).
            let output = egui::ScrollArea::vertical()
                .id_salt(("tab", self.tab))
                .show(ui, |ui| match self.tab {
                    Tab::System => self.system_tab(ui),
                    Tab::Format => self.clock_settings_tab(ui, Part::Format),
                    Tab::Position => self.clock_settings_tab(ui, Part::Position),
                    Tab::Appearance => self.clock_settings_tab(ui, Part::Appearance),
                });
            self.content_bottom = output.inner_rect.top() + output.content_size.y;
            self.content_right = output.inner_rect.left() + output.content_size.x;
        });

        self.config != before
    }

    /// System tab: General first (user decision 2026-12-16), Monitors,
    /// then About.
    fn system_tab(&mut self, ui: &mut Ui) {
        self.general_section(ui);
        ui.add_space(16.0);
        self.monitors_section(ui);
        ui.add_space(16.0);
        self.about_section(ui);
    }

    fn about_section(&mut self, ui: &mut Ui) {
        ui.heading("About");
        ui.label(crate::buildinfo::summary());
        ui.label(ABOUT_TEXT);
        // Each link on its own line (user decision 2026-12-16).
        for (text, url) in ABOUT_LINKS {
            if ui.link(text).on_hover_text(url).clicked() {
                self.open_requests.push(url.to_string());
            }
        }
    }

    fn monitors_section(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading("Monitors")
                .on_hover_text("Changes apply at once.");
            ui.add_space(16.0);
            if ui
                .button("Initial setup...")
                .on_hover_text(SETUP_HELP)
                .clicked()
            {
                self.setup_request = true;
            }
        });
        ui.add_space(4.0);
        if self.monitors.is_empty() {
            ui.label("Windows reports no monitors.");
        }
        // Two boxes in a row, so that four monitors fit the window with no
        // scrolling (user decision 2026-12-16).
        let indexes: Vec<usize> = (0..self.monitors.len()).collect();
        for pair in indexes.chunks(2) {
            ui.columns(2, |columns| {
                for (column, &index) in columns.iter_mut().zip(pair) {
                    self.monitor_box(column, index);
                }
            });
        }
    }

    /// One box per monitor: a title line with the name and the resolution,
    /// then each option on its own line (user decision 2026-12-16).
    fn monitor_box(&mut self, ui: &mut Ui, index: usize) {
        let m = self.monitors[index].clone();
        ui.group(|ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(&m.label).strong());
            if !m.stable {
                ui.weak("Windows gives no hardware data for this monitor. It cannot show a clock.");
                return;
            }
            let mut enabled = self.config.is_enabled(&m.model, &m.instance, m.same_model);
            if ui.checkbox(&mut enabled, "Show clock").changed() {
                self.config
                    .set_enabled(&m.model, &m.instance, &m.name, m.same_model, enabled);
            }
            // "Always on top" is the opposite of the saved desktop-only
            // choice (user decision 2026-12-16), so that saved choices stay
            // as they are.
            let mut on_top = !self
                .config
                .is_desktop_only(&m.model, &m.instance, m.same_model);
            if ui
                .add_enabled(enabled, egui::Checkbox::new(&mut on_top, "Always on top"))
                .on_hover_text(ON_TOP_HELP)
                .on_disabled_hover_text(ON_TOP_HELP)
                .changed()
            {
                self.config
                    .set_desktop_only(&m.model, &m.instance, &m.name, m.same_model, !on_top);
            }
            let mut hide = self
                .config
                .is_hide_on_fullscreen(&m.model, &m.instance, m.same_model);
            if ui
                .add_enabled(
                    enabled && on_top,
                    egui::Checkbox::new(&mut hide, "Hide on full-screen"),
                )
                .on_hover_text(HIDE_HELP)
                .on_disabled_hover_text(HIDE_HELP)
                .changed()
            {
                self.config.set_hide_on_fullscreen(
                    &m.model,
                    &m.instance,
                    &m.name,
                    m.same_model,
                    hide,
                );
            }
            // Build P1 (user decision 2026-12-19): per monitor, off by default.
            let mut click_through =
                self.config
                    .is_click_through(&m.model, &m.instance, m.same_model);
            let label = if self.config.position_locked {
                "Click-through"
            } else {
                "Click-through (off while the position is unlocked)"
            };
            if ui
                .add_enabled(enabled, egui::Checkbox::new(&mut click_through, label))
                .on_hover_text(CLICK_THROUGH_HELP)
                .on_disabled_hover_text(CLICK_THROUGH_HELP)
                .changed()
            {
                self.config.set_click_through(
                    &m.model,
                    &m.instance,
                    &m.name,
                    m.same_model,
                    click_through,
                );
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
                    self.config
                        .set_custom(&m.model, &m.instance, &m.name, m.same_model, custom);
                }
            });
            // Buttons in the order of the tabs.
            ui.horizontal(|ui| {
                for (tab, text) in EDIT_BUTTONS {
                    if ui.button(text).clicked() {
                        self.target = Target::Monitor(index);
                        self.tab = tab;
                    }
                }
            });
        });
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
                    // The list starts at the top, so that Favorites and In use
                    // show (user decision 2026-12-16): when the tab opens, for
                    // other settings, and after a change from outside the
                    // list (reset). The selected font is always in "In use".
                    let to_top =
                        self.font_list_target != Some(self.target) || self.font_shown != s.font;
                    self.font_list_target = Some(self.target);
                    let mut toggled: Option<String> = None;
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        let mut list = egui::ScrollArea::vertical()
                            .id_salt("fonts")
                            .max_height(FONT_LIST_HEIGHT)
                            .min_scrolled_height(FONT_LIST_HEIGHT);
                        if to_top {
                            list = list.vertical_scroll_offset(0.0);
                        }
                        list.show(ui, |ui| {
                            ui.set_width(270.0);
                            let sections = [
                                ("Favorites", &favorites),
                                ("In use", &in_use),
                                ("All fonts", &all),
                            ];
                            for (title, names) in sections {
                                if names.is_empty() {
                                    continue;
                                }
                                ui.label(egui::RichText::new(title).strong());
                                for name in names {
                                    ui.horizontal(|ui| {
                                        let favorite = self.config.favorite_fonts.contains(name);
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
                                        ui.selectable_value(&mut s.font, name.clone(), name);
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

                // A number field, no slider (user decision 2026-12-16):
                // drag left or right to change it, or click and type.
                ui.label("Text size");
                ui.add(
                    egui::DragValue::new(&mut s.font_size)
                        .range(MIN_FONT_SIZE..=MAX_FONT_SIZE)
                        .speed(0.5)
                        .suffix(" pt"),
                )
                .on_hover_text("Drag left or right, or click and type a number.");
                ui.end_row();

                ui.label("Text color");
                color_field(ui, "text_hex", &mut self.text_hex, &mut s.text_color);
                ui.end_row();

                // Box, outline, or nothing (user decision 2026-12-16).
                ui.label("Background");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut s.background_style, BackgroundStyle::Box, "Box");
                    ui.radio_value(&mut s.background_style, BackgroundStyle::Outline, "Outline")
                        .on_hover_text(format!(
                            "A line {OUTLINE_WIDTH} px wide around each character \
                             (at 100 % Windows scaling)."
                        ));
                    ui.radio_value(&mut s.background_style, BackgroundStyle::None, "None");
                });
                ui.end_row();

                let background = s.background_style != BackgroundStyle::None;
                ui.label("Background color");
                ui.add_enabled_ui(background, |ui| {
                    color_field(
                        ui,
                        "background_hex",
                        &mut self.background_hex,
                        &mut s.background_color,
                    );
                });
                ui.end_row();

                ui.label("Background opacity");
                ui.add_enabled(
                    background,
                    egui::Slider::new(&mut s.background_opacity, 0..=100).suffix(" %"),
                );
                ui.end_row();
            });
        ui.weak("Text size is in points at 100 % Windows scaling.");
    }

    fn general_section(&mut self, ui: &mut Ui) {
        ui.heading("General");
        // Options on the left, "Remove SideClock" on the right (build M6).
        ui.columns(2, |columns| {
            let ui = &mut columns[0];
            // FR-28 (build M5). The state is in Windows, not in the settings file.
            let state = self.start_at_sign_in;
            let mut on = state == Some(StartAtSignIn::On);
            let label = if state == Some(StartAtSignIn::OffInTaskManager) {
                "Start at sign-in (turned off in Task Manager)"
            } else {
                "Start at sign-in"
            };
            if ui
                .add_enabled(state.is_some(), egui::Checkbox::new(&mut on, label))
                .on_hover_text(SIGN_IN_HELP)
                .changed()
            {
                self.sign_in_request = Some(on);
            }
            ui.checkbox(&mut self.config.check_updates, "Check for updates weekly")
                .on_hover_text(UPDATE_HELP);
            ui.checkbox(&mut self.config.developer_log, "Developer logs")
                .on_hover_text(DEVELOPER_LOG_HELP);
            let ui = &mut columns[1];
            if ui
                .button("Remove SideClock...")
                .on_hover_text(REMOVE_HELP)
                .clicked()
            {
                self.remove_request = true;
            }
        });
    }
}

/// Id of a custom format field. Fixed, so that the focus stays while the
/// layout above the field changes.
fn format_field_id(kind: &str, target: Target) -> egui::Id {
    egui::Id::unique(("format field", kind, target))
}

/// Hover text of the "Start at sign-in" checkbox.
const SIGN_IN_HELP: &str = "SideClock starts when you sign in to Windows. You can also turn \
this off in Task Manager > Startup apps.";

/// Hover text of the "Check for updates weekly" checkbox.
const UPDATE_HELP: &str = "Once a week SideClock asks GitHub for a newer version. If there \
is one, a notification appears; nothing is installed without your OK.";

/// Hover text of the "Remove SideClock" button.
const REMOVE_HELP: &str = "Removes SideClock from this PC: stops the clock, removes the start \
at sign-in, and deletes all settings and log files. Asks first.";

/// Hover text of the "Developer logs" checkbox.
const DEVELOPER_LOG_HELP: &str = "Writes many more lines to the log file, to find the cause \
of a problem (full-screen check, clock placement). Off for normal use.";

/// Hover text of the "Initial setup" button.
const SETUP_HELP: &str = "Asks the first-start questions again: a clock on each monitor \
(yes or no), the clock above or below an auto-hiding taskbar, the start at sign-in, and the \
weekly update check.";

/// Hover text of the "Always on top" checkbox.
const ON_TOP_HELP: &str = "On: the clock is in front of all windows (below the taskbar). \
Off: the clock is behind all windows and shows only where the desktop is visible, in front \
of the desktop icons.";

/// Hover text of the "Click-through" checkbox.
const CLICK_THROUGH_HELP: &str = "On: mouse clicks go through the clock to the window below \
it. A right-click on the clock then does not open the menu: use the SideClock icon in the \
notification area. Not in effect while the position is unlocked (menu > Lock position).";

/// Hover text of the "Hide on full-screen" checkbox.
const HIDE_HELP: &str = "On: the clock hides while a full-screen program (for example a \
video or a game) is on this monitor. Off: the clock stays in front of it. Only for clocks \
that are always on top.";

/// Text in the About section (user text, 2026-12-16).
const ABOUT_TEXT: &str = "SideClock is free and open source. If you find this program \
valuable, donations are appreciated and accepted on my GitHub page.";

/// Links in the About section (text, address).
const ABOUT_LINKS: [(&str, &str); 3] = [
    ("Project page", crate::buildinfo::REPOSITORY_URL),
    ("Report a problem", crate::buildinfo::ISSUES_URL),
    ("Sponsor", crate::buildinfo::SPONSOR_URL),
];

/// Windows format patterns for the help list (pattern, meaning).
const PATTERN_HELP: [(&str, &str); 15] = [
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
    ("W / WW", "week 1-53 / 01-53 (regional rule)"),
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
    s.background_style = d.background_style;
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
    ui.weak("To move a clock with the mouse, turn off \"Lock position\" in the SideClock menu.");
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

    /// Monitors for the size test: `count` monitors that can show a clock
    /// (the second one has own settings in the test).
    fn many_monitors(count: usize) -> Vec<MonitorEntry> {
        let mut list = vec![monitors()[0].clone()];
        for (label, instance) in [
            ("DELL U2723QE (3840 x 2160)", "b"),
            ("DELL U2723QE (2560 x 1440)", "c"),
            ("DELL U2723QE (1920 x 1080)", "d"),
        ]
        .into_iter()
        .take(count.saturating_sub(1))
        {
            list.push(MonitorEntry {
                label: label.into(),
                model: "del4321".into(),
                instance: instance.into(),
                name: "DELL U2723QE".into(),
                same_model: 2,
                stable: true,
            });
        }
        list
    }

    /// Height that the content of the current tab needs, in points, from
    /// the top of the window. The test screen is high, so nothing scrolls.
    fn needed_height(ctx: &egui::Context, state: &mut SettingsState) -> f32 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(WINDOW_SIZE[0], 3000.0),
            )),
            ..Default::default()
        };
        for _ in 0..3 {
            let mut output = ctx.run_ui(input.clone(), |ui| {
                state.ui(ui);
            });
            output.textures_delta.clear();
        }
        state.needed_height()
    }

    #[test]
    fn every_tab_fits_the_default_window_size() {
        let Some(ctx) = context() else {
            eprintln!("no test font found: test skipped");
            return;
        };
        // The test font on Linux (DejaVu Sans) has lower lines than Segoe UI
        // (line height 1.164 and 1.330 of the font size). All heights are
        // made larger by this factor, so that the test also holds for
        // Segoe UI. With Segoe UI (Windows) the factor is 1.
        let factor = if cfg!(windows) { 1.0 } else { 1.330 / 1.164 };
        let mut state = state();
        // The default size is for four monitors (user decision 2026-12-16).
        // With more, the window grows at start (test
        // `window_grows_at_start_for_more_monitors`).
        state.monitors = many_monitors(4);
        // Settings that make each tab as high as it gets: own settings for
        // one monitor, a custom time format (note under "Show seconds"),
        // both format warnings, a font that is not installed, favorites.
        let mut own = state.config.defaults.clone();
        own.time_format = "bad".into();
        own.date_format = "bad date".into();
        own.font = "Missing Font".into();
        state
            .config
            .set_custom("del4321", "b", "DELL U2723QE", 2, Some(own));
        state.config.defaults.time_format = "bad".into();
        state.config.defaults.font = "Missing Font".into();
        state.config.favorite_fonts = vec!["Arial".into(), "Segoe UI Semibold".into()];
        state.fonts = (0..300).map(|i| format!("Font {i:03}")).collect();
        state.preview = Box::new(|_| FormatPreview {
            text: "12:34:56\nWednesday, December 16, 2026".into(),
            time_problem: Some("time format: 'x' is not a time code".into()),
            date_problem: Some("date format: 'b' is not a date code".into()),
        });
        let mut highest = (0.0, String::new());
        for (tab, _) in TABS {
            for target in [Target::Defaults, Target::Monitor(0), Target::Monitor(1)] {
                state.tab = tab;
                state.target = target;
                let height = needed_height(&ctx, &mut state) * factor;
                // DejaVu Sans is wider than Segoe UI: no factor for the width.
                let width = state.content_right + 8.0;
                eprintln!("{tab:?} {target:?}: {width:.0} x {height:.0}");
                assert!(
                    width <= WINDOW_SIZE[0],
                    "{tab:?} {target:?} needs {width:.0} points width"
                );
                if height > highest.0 {
                    highest = (height, format!("{tab:?} {target:?}"));
                }
            }
        }
        assert!(
            highest.0 <= WINDOW_SIZE[1],
            "{} needs {:.0} points, window is {}",
            highest.1,
            highest.0,
            WINDOW_SIZE[1]
        );
    }

    /// True if a text with these exact words is drawn inside its clip area.
    fn text_shown(output: &egui::FullOutput, words: &str) -> bool {
        output.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(t) => {
                t.galley.text() == words
                    && clipped
                        .clip_rect
                        .intersects(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => false,
        })
    }

    #[test]
    fn font_list_starts_at_the_top() {
        // User decision 2026-12-16: Favorites and In use show at start, also
        // when the selected font is far down in "All fonts".
        let Some(ctx) = context() else {
            return;
        };
        let mut state = state();
        state.fonts = (0..300).map(|i| format!("Font {i:03}")).collect();
        state.config.favorite_fonts = vec!["Font 001".into()];
        state.config.defaults.font = "Font 250".into();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                WINDOW_SIZE.into(),
            )),
            ..Default::default()
        };
        let show = |state: &mut SettingsState| {
            let mut last = None;
            for _ in 0..3 {
                let mut output = ctx.run_ui(input.clone(), |ui| {
                    state.ui(ui);
                });
                output.textures_delta.clear();
                last = Some(output);
            }
            last.unwrap()
        };
        state.tab = Tab::Appearance;
        let output = show(&mut state);
        assert!(text_shown(&output, "Favorites"), "first view");
        // Other tab and back: the list is at the top again.
        state.tab = Tab::Format;
        show(&mut state);
        state.tab = Tab::Appearance;
        let output = show(&mut state);
        assert!(text_shown(&output, "Favorites"), "after a tab change");
        // Reset from outside the list (for example the clock menu).
        state.config.defaults.font = "Font 280".into();
        let output = show(&mut state);
        assert!(
            text_shown(&output, "Favorites"),
            "after a change from outside"
        );
    }

    /// Top edge of the first drawn text with these exact words.
    fn text_top(output: &egui::FullOutput, words: &str) -> Option<f32> {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(t) if t.galley.text() == words => Some(t.pos.y),
                _ => None,
            })
    }

    #[test]
    fn system_tab_shows_general_monitors_about_in_this_order() {
        // User decisions 2026-12-16: General first. Always on top and hide on
        // full-screen per monitor.
        let Some(ctx) = context() else {
            return;
        };
        let mut state = state();
        state.tab = Tab::System;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                WINDOW_SIZE.into(),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input.clone(), |ui| {
            state.ui(ui);
        });
        output.textures_delta.clear();
        let mut output = ctx.run_ui(input, |ui| {
            state.ui(ui);
        });
        output.textures_delta.clear();
        let top = |words| text_top(&output, words).unwrap_or_else(|| panic!("{words} not shown"));
        assert!(top("Start at sign-in") > top("General"));
        assert!(top("Check for updates weekly") > top("Start at sign-in"));
        assert!(top("Developer logs") > top("Check for updates weekly"));
        assert!(top("Remove SideClock...") >= top("Start at sign-in") - 4.0);
        assert!(top("Initial setup...") >= top("Monitors") - 4.0);
        assert!(top("General") < top("Monitors"));
        assert!(top("Monitors") < top("About"));
        assert!(top("Always on top") > top("Monitors"));
        assert!(top("Hide on full-screen") > top("Always on top"));
        for (text, _) in ABOUT_LINKS {
            assert!(top(text) > top("About"));
        }
    }

    #[test]
    fn window_grows_at_start_for_more_monitors() {
        let Some(ctx) = context() else {
            return;
        };
        let mut state = state();
        state.tab = Tab::System;
        state.monitors = many_monitors(4);
        let four = needed_height(&ctx, &mut state);
        assert_eq!(start_height(four, 1440.0), None);
        let mut six = many_monitors(4);
        for i in 0..2 {
            let mut extra = six[1].clone();
            extra.instance = format!("x{i}");
            six.push(extra);
        }
        state.monitors = six;
        let six = needed_height(&ctx, &mut state);
        assert!(six > WINDOW_SIZE[1]);
        assert_eq!(start_height(six, 1440.0), Some(six));
        // Never higher than the screen allows.
        assert_eq!(start_height(six, 720.0), Some(640.0));
        assert_eq!(start_height(900.0, 1000.0), Some(900.0));
        assert_eq!(start_height(2000.0, 1080.0), Some(1000.0));
        // Small screen (for example 1080p at 150 %): lower than the default.
        assert_eq!(start_height(600.0, 700.0), Some(620.0));
        assert_eq!(start_height(600.0, 100.0), Some(MIN_WINDOW_SIZE[1]));
    }

    #[test]
    fn sign_in_checkbox_shows_task_manager_state() {
        let Some(ctx) = context() else {
            return;
        };
        let mut state = state();
        state.tab = Tab::System;
        state.set_start_at_sign_in(StartAtSignIn::OffInTaskManager);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            state.ui(ui);
        });
        output.textures_delta.clear();
        assert!(text_top(&output, "Start at sign-in (turned off in Task Manager)").is_some());
        assert_eq!(state.take_sign_in_request(), None);
    }

    #[test]
    fn tab_order_is_system_format_appearance_position() {
        let order: Vec<Tab> = TABS.iter().map(|(tab, _)| *tab).collect();
        assert_eq!(
            order,
            [Tab::System, Tab::Format, Tab::Appearance, Tab::Position]
        );
        let buttons: Vec<Tab> = EDIT_BUTTONS.iter().map(|(tab, _)| *tab).collect();
        assert_eq!(buttons, order[1..]);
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
