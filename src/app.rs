//! Top-level egui shell: title bar, main tabs, bodies.
//!
//! Since M2 the shell is wired to the configuration engine: the config is
//! loaded at startup, reloaded when the file changes on disk, and the
//! Library/About tabs surface what the engine knows. Real editing of the
//! four entries (executable, Wine prefix, wrappers, env vars) arrives with
//! the launcher GUI in M3.
//!
//! egui 0.38 note: `eframe::App::ui` hands us a root [`egui::Ui`] and panels
//! ([`egui::Panel`], [`egui::CentralPanel`]) are shown *inside* it
//! (`Panel::show(ui, …)`), not on a `Context`.

use std::path::PathBuf;

use eframe::egui;

use crate::config::{Config, LoadedConfig, ValidationIssue};
use crate::ui::strings;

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
/// what the UI shows; edits (M3) mutate it and save through
/// [`Config::save`].
pub struct LauncherApp {
    tab: Tab,
    config_path: Option<PathBuf>,
    loaded: Option<LoadedConfig>,
    /// Validation snapshot, recomputed whenever the config is (re)loaded —
    /// not per frame; it touches the filesystem.
    issues: Vec<ValidationIssue>,
    /// Sticky, human-readable config error (load/bootstrap failure, or a
    /// reload that started failing). Cleared on the next successful load.
    config_error: Option<String>,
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
        }
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Reload on external change (M2 acceptance): a stat per frame, and
        // egui only repaints on interaction. Our own future saves (M3)
        // bump the mtime and reload identical content once — harmless.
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
            Tab::Settings => {
                ui.heading(strings::TAB_SETTINGS);
                ui.add_space(8.0);
                ui.label(strings::PLACEHOLDER_SETTINGS);
            }
            Tab::About => self.about(ui),
        });
    }
}

impl LauncherApp {
    /// Library: the profile list from the config (read-only in M2; the
    /// four-entry editor arrives in M3, management in M5).
    fn library(&self, ui: &mut egui::Ui) {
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
                    ui.label(strings::profile_line(name, id, Some(id) == active.as_ref()));
                }

                ui.add_space(6.0);
                ui.label(strings::NOTE_LIBRARY_READONLY);
            }
            None => {
                ui.colored_label(egui::Color32::RED, strings::CONFIG_UNAVAILABLE);
            }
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
