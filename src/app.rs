//! Top-level egui shell: title bar, main tabs, bodies.
//!
//! Since M3 the four entries are editable: the Library lists the profiles
//! (click one to open it in Settings), the Settings tab is the profile
//! editor ([`profile_view`]) plus the launch area ([`launch_view`]), and
//! every change persists through the write-through save ([`Self::save_and_refresh`]).
//!
//! egui 0.38 note: `eframe::App::ui` hands us a root [`egui::Ui`] and panels
//! ([`egui::Panel`], [`egui::CentralPanel`]) are shown *inside* it
//! (`Panel::show(ui, …)`), not on a `Context`.

use std::path::PathBuf;

use eframe::egui;

use crate::config::{Config, LoadedConfig, ValidationIssue};
use crate::launcher::{self, ActiveLaunch, LaunchOptions, Phase};
use crate::ui::launch_view::{self, LaunchAction};
use crate::ui::{profile_view, strings};

/// The selected main tab.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Library,
    Settings,
    About,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Library => strings::TAB_LIBRARY,
            Tab::Settings => strings::TAB_SETTINGS,
            Tab::About => strings::TAB_ABOUT,
        }
    }
}

/// The egui application state.
///
/// The config lives in [`Self::loaded`] as the single source of truth for
/// what the UI shows and edits; changes are saved immediately (write-through)
/// and the file is reloaded when it changes on disk.
pub struct LauncherApp {
    tab: Tab,
    config_path: Option<PathBuf>,
    loaded: Option<LoadedConfig>,
    /// Validation snapshot, recomputed whenever the config is (re)loaded or
    /// saved — not per frame; it touches the filesystem.
    issues: Vec<ValidationIssue>,
    /// Sticky, human-readable config error (load/save failure). Cleared on
    /// the next successful load.
    config_error: Option<String>,
    /// Profile id currently edited in the Settings tab.
    selected_profile: Option<String>,
    /// The live (or just-finished) launch, M4 — one at a time. Kept after
    /// `Done` so the log stays readable until the next launch.
    active_launch: Option<ActiveLaunch>,
    /// Launch-time error (resolve/spawn failure) — red line above the log.
    launch_error: Option<String>,
}

impl LauncherApp {
    pub fn new(
        config_path: Option<PathBuf>,
        loaded: Option<LoadedConfig>,
        error: Option<String>,
    ) -> Self {
        let issues = loaded
            .as_ref()
            .map(|l| l.config.validate())
            .unwrap_or_default();
        Self {
            tab: Tab::Library,
            config_path,
            loaded,
            issues,
            config_error: error,
            selected_profile: None,
            active_launch: None,
            launch_error: None,
        }
    }

    /// Write-through persistence: save, reload (keeps mtime honest so the
    /// stale check does not fight our own writes), revalidate. Save failures
    /// surface as the sticky config error — that is the "dirty" state.
    fn save_and_refresh(&mut self) {
        let Some(path) = self.config_path.clone() else {
            return;
        };
        let Some(config) = self.loaded.as_ref().map(|l| l.config.clone()) else {
            return;
        };
        match config.save(&path) {
            Ok(()) => match Config::load(&path) {
                Ok(fresh) => {
                    self.issues = fresh.config.validate();
                    self.loaded = Some(fresh);
                    self.config_error = None;
                }
                Err(e) => self.config_error = Some(e.to_string()),
            },
            Err(e) => self.config_error = Some(e.to_string()),
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Live launch bookkeeping (M4): drain output lines / advance the
        // phase machine every frame, and keep repainting while it runs so
        // the log pane streams (egui otherwise repaints on input only).
        if let Some(launch) = self.active_launch.as_mut() {
            launch.poll();
            if !matches!(launch.phase(), Phase::Done { .. }) {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(150));
            }
        }

        // Reload on external change: a stat per frame, and egui only
        // repaints on interaction. Our own writes go through
        // save_and_refresh, which refreshes the mtime — no fight.
        let stale = match (&self.config_path, &self.loaded) {
            (Some(path), Some(loaded)) => loaded.is_stale(path),
            _ => false,
        };
        if stale {
            if let Some(path) = &self.config_path {
                match Config::load(path) {
                    Ok(new_loaded) => {
                        self.issues = new_loaded.config.validate();
                        self.loaded = Some(new_loaded);
                        self.config_error = None;
                    }
                    Err(e) => self.config_error = Some(e.to_string()),
                }
            }
        }

        // Title bar: app name on the left, port status on the right.
        egui::Panel::top("top_bar").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(strings::APP_TITLE);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(strings::STATUS_WIP);
                });
            });
            ui.add_space(6.0);
        });

        // Tab strip.
        egui::Panel::top("tabs").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                for tab in [Tab::Library, Tab::Settings, Tab::About] {
                    if ui.selectable_label(self.tab == tab, tab.label()).clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.add_space(4.0);
        });

        // Body per tab.
        egui::CentralPanel::default().show(ui, |ui| match self.tab {
            Tab::Library => self.library(ui),
            Tab::Settings => self.settings(ui),
            Tab::About => self.about(ui),
        });
    }
}

impl LauncherApp {
    /// Library: the profile list — click a row to edit it in Settings.
    fn library(&mut self, ui: &mut egui::Ui) {
        ui.heading(strings::TAB_LIBRARY);
        ui.add_space(8.0);

        if let Some(err) = &self.config_error {
            ui.colored_label(egui::Color32::RED, strings::config_error(err));
            ui.add_space(4.0);
        }

        match &self.loaded {
            Some(loaded) => {
                let active = loaded.config.active_profile_id();
                ui.label(strings::profile_count(loaded.config.profiles.len()));
                ui.add_space(6.0);

                for (id, profile) in &loaded.config.profiles {
                    let name = if profile.display_name.is_empty() {
                        id.as_str()
                    } else {
                        profile.display_name.as_str()
                    };

                    // Issue marker for this profile: blocking > warning > clean.
                    let blocking = self
                        .issues
                        .iter()
                        .any(|i| i.is_blocking() && i.profile.as_deref() == Some(id.as_str()));
                    let warning = !blocking
                        && self
                            .issues
                            .iter()
                            .any(|i| i.profile.as_deref() == Some(id.as_str()));
                    let (marker, color) = if blocking {
                        (strings::MARK_BLOCKING, egui::Color32::RED)
                    } else if warning {
                        (strings::MARK_WARNINGS, egui::Color32::YELLOW)
                    } else {
                        (strings::MARK_CLEAN, egui::Color32::GREEN)
                    };

                    ui.horizontal(|ui| {
                        ui.colored_label(color, marker);
                        let line = strings::profile_line(name, id, Some(id) == active.as_ref());
                        if ui.selectable_label(false, line).clicked() {
                            self.selected_profile = Some(id.clone());
                            self.tab = Tab::Settings;
                        }
                    });
                }

                ui.add_space(6.0);
                ui.label(strings::NOTE_LIBRARY_CLICK);
            }
            None => {
                ui.colored_label(egui::Color32::RED, strings::CONFIG_UNAVAILABLE);
            }
        }
    }

    /// Settings: profile picker + the four-section editor + the launch area.
    ///
    /// The loaded config is taken out of `self` for the duration of the
    /// frame's editing (single mutable owner), put back, and — when anything
    /// changed — persisted through the write-through save.
    fn settings(&mut self, ui: &mut egui::Ui) {
        let Some(mut loaded) = self.loaded.take() else {
            ui.colored_label(egui::Color32::RED, strings::CONFIG_UNAVAILABLE);
            return;
        };

        ui.heading(strings::TAB_SETTINGS);
        ui.add_space(6.0);

        // Keep the selection valid; default to the active profile.
        if self
            .selected_profile
            .as_ref()
            .is_none_or(|id| !loaded.config.profiles.contains_key(id))
        {
            self.selected_profile = loaded.config.active_profile_id();
        }

        // Profile picker (plain locals — no borrow juggling).
        let mut selected = self.selected_profile.clone().unwrap_or_default();
        let ids: Vec<String> = loaded.config.profiles.keys().cloned().collect();
        ui.horizontal(|ui| {
            ui.label(strings::LABEL_PROFILE);
            egui::ComboBox::from_id_salt("profile_picker")
                .selected_text(selected.clone())
                .show_ui(ui, |ui| {
                    for id in &ids {
                        if ui.selectable_label(selected == *id, id.as_str()).clicked() {
                            selected = id.clone();
                        }
                    }
                });
        });
        self.selected_profile = Some(selected.clone());

        ui.add_space(2.0);
        ui.label(strings::NOTE_SETTINGS_EDITING);
        ui.add_space(6.0);

        // The editor (four sections + launch area) is taller than the
        // window on small screens — scroll it, with the picker staying
        // visible above.
        let (dirty, action) = egui::ScrollArea::vertical()
            .id_salt("settings_editor")
            .show(ui, |ui| match loaded.config.profiles.get_mut(&selected) {
                Some(profile) => {
                    let profile_issues: Vec<ValidationIssue> = self
                        .issues
                        .iter()
                        .filter(|i| i.profile.as_deref() == Some(selected.as_str()))
                        .cloned()
                        .collect();
                    let dirty = profile_view::show(ui, profile, &profile_issues);
                    let action =
                        launch_view::show(ui, &selected, profile, self.active_launch.as_ref());
                    (dirty, action)
                }
                None => {
                    ui.label(strings::NOTE_PICK_PROFILE);
                    (false, LaunchAction::Nothing)
                }
            })
            .inner;

        // Handle the launch action while `loaded` is still a local — the
        // engine needs the profile data.
        match action {
            LaunchAction::Start => {
                let busy = self
                    .active_launch
                    .as_ref()
                    .is_some_and(|l| !matches!(l.phase(), Phase::Done { .. }));
                if busy {
                    // The button is disabled while busy; belt and braces.
                } else if let Some(profile) = loaded.config.profiles.get(&selected) {
                    let options = LaunchOptions {
                        path: None, // real launches use the process PATH
                        log_lines: loaded.config.ui.log_lines,
                        log_dir: crate::paths::logs_dir(),
                    };
                    match launcher::start(&selected, profile, &options) {
                        Ok(launch) => {
                            self.active_launch = Some(launch);
                            self.launch_error = None;
                        }
                        Err(e) => self.launch_error = Some(e.to_string()),
                    }
                }
            }
            LaunchAction::Kill => {
                if let Some(launch) = self.active_launch.as_mut() {
                    launch.kill();
                }
            }
            LaunchAction::Nothing => {}
        }

        self.loaded = Some(loaded);

        if dirty {
            self.save_and_refresh();
        }
        if let Some(err) = &self.config_error {
            ui.colored_label(egui::Color32::RED, strings::config_error(err));
        }
        if let Some(err) = &self.launch_error {
            ui.add_space(4.0);
            ui.colored_label(egui::Color32::RED, strings::launch_error(err));
        }
    }

    /// About: what the launcher is, where its configuration lives, and the
    /// validation snapshot of the current config.
    fn about(&self, ui: &mut egui::Ui) {
        ui.heading(strings::TAB_ABOUT);
        ui.add_space(8.0);
        ui.label(strings::PLACEHOLDER_ABOUT);
        ui.add_space(10.0);

        ui.label(strings::CONFIG_FILE_LABEL);
        match &self.config_path {
            Some(path) => {
                ui.monospace(path.display().to_string());
            }
            None => {
                ui.colored_label(egui::Color32::RED, strings::CONFIG_DIR_NONE);
            }
        }

        ui.add_space(8.0);
        ui.label(strings::VALIDATION_LABEL);
        if self.issues.is_empty() {
            ui.label(strings::VALIDATION_OK);
        } else {
            let errors = self.issues.iter().filter(|i| i.is_blocking()).count();
            let warnings = self.issues.len() - errors;
            ui.label(strings::validation_summary(errors, warnings));
            for issue in &self.issues {
                let color = if issue.is_blocking() {
                    egui::Color32::RED
                } else {
                    egui::Color32::YELLOW
                };
                ui.colored_label(color, issue.to_string());
            }
        }
    }
}
