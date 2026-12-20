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
use crate::mods;
use crate::ui::dialogs::{self, Dialog, DialogAction};
use crate::ui::launch_view::{self, LaunchAction};
use crate::ui::library_view::{self, LibraryAction};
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
    /// The open profile-management dialog, if any (M5).
    dialog: Dialog,
    /// A refused profile operation (e.g. clone after an external edit) —
    /// red line in the Library until the next successful action.
    action_error: Option<String>,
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
            dialog: Dialog::None,
            action_error: None,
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

        // M5 dialogs (new / import / remove) float above the body. The
        // profile ids are collected first: the dialog validates against
        // them while borrowing `self.dialog` mutably.
        let ids: Vec<String> = self
            .loaded
            .as_ref()
            .map(|loaded| loaded.config.profiles.keys().cloned().collect())
            .unwrap_or_default();
        let action = dialogs::show(ui, &mut self.dialog, &ids);
        self.handle_dialog_action(action);
    }
}

impl LauncherApp {
    /// Library: the profile list (M5 — new / import / clone / remove /
    /// set-default / quick-launch), rendered by [`library_view`]; the
    /// action is handled after rendering so the config borrow ends first.
    fn library(&mut self, ui: &mut egui::Ui) {
        let action = match self.loaded.as_ref() {
            Some(loaded) => {
                let running = self
                    .active_launch
                    .as_ref()
                    .filter(|launch| !matches!(launch.phase(), Phase::Done { .. }))
                    .map(|launch| launch.profile_id.clone());
                library_view::show(
                    ui,
                    &loaded.config,
                    &self.issues,
                    running.as_deref(),
                    self.config_error.as_deref(),
                    self.action_error.as_deref(),
                )
            }
            None => {
                ui.colored_label(egui::Color32::RED, strings::CONFIG_UNAVAILABLE);
                LibraryAction::Nothing
            }
        };
        self.handle_library_action(action);
    }

    /// Starts a launch for `profile_id` — shared by the Settings Launch
    /// button and the Library row button (M5). Returns `true` when the
    /// launch started: the caller then saves, because a successful launch
    /// stamps `last_launched`.
    fn start_launch(&mut self, loaded: &mut LoadedConfig, profile_id: &str) -> bool {
        // One launch at a time (M4 scope); the buttons are inert while a
        // launch is up — belt and braces.
        let busy = self
            .active_launch
            .as_ref()
            .is_some_and(|launch| !matches!(launch.phase(), Phase::Done { .. }));
        if busy {
            return false;
        }
        let Some(profile) = loaded.config.profiles.get(profile_id) else {
            return false;
        };
        let options = LaunchOptions {
            path: None, // real launches use the process PATH
            log_lines: loaded.config.ui.log_lines,
            log_dir: crate::paths::logs_dir(),
        };
        match launcher::start(profile_id, profile, &options) {
            Ok(launch) => {
                self.active_launch = Some(launch);
                self.launch_error = None;
                if let Some(profile) = loaded.config.profiles.get_mut(profile_id) {
                    profile.last_launched = Some(mods::now_unix());
                }
                true
            }
            Err(e) => {
                self.launch_error = Some(e.to_string());
                false
            }
        }
    }

    /// Performs a Library request. Every mutation goes through [`mods`]
    /// (typed errors, never a filesystem touch) and the write-through
    /// save.
    fn handle_library_action(&mut self, action: LibraryAction) {
        match action {
            LibraryAction::Nothing => {}
            LibraryAction::OpenInEditor(id) => {
                self.selected_profile = Some(id);
                self.tab = Tab::Settings;
            }
            LibraryAction::Launch(id) => {
                let mut started = false;
                if let Some(mut loaded) = self.loaded.take() {
                    started = self.start_launch(&mut loaded, &id);
                    self.loaded = Some(loaded);
                }
                if started {
                    self.action_error = None;
                    self.save_and_refresh();
                }
                // Follow the launch: switch to the profile so the live
                // output is on screen.
                self.selected_profile = Some(id);
                self.tab = Tab::Settings;
            }
            LibraryAction::MakeDefault(id) => {
                if let Some(mut loaded) = self.loaded.take() {
                    loaded.config.default_profile = Some(id);
                    self.loaded = Some(loaded);
                    self.action_error = None;
                    self.save_and_refresh();
                }
            }
            LibraryAction::Clone(id) => {
                if let Some(mut loaded) = self.loaded.take() {
                    match mods::clone_profile(&mut loaded.config, &id) {
                        Ok(new_id) => {
                            self.action_error = None;
                            self.selected_profile = Some(new_id);
                            self.tab = Tab::Settings;
                            self.loaded = Some(loaded);
                            self.save_and_refresh();
                        }
                        Err(e) => {
                            self.action_error = Some(e.to_string());
                            self.loaded = Some(loaded);
                        }
                    }
                }
            }
            LibraryAction::Remove(id) => {
                let name = self
                    .loaded
                    .as_ref()
                    .and_then(|loaded| loaded.config.profiles.get(&id))
                    .map(|profile| profile.display_name.clone())
                    .unwrap_or_default();
                self.dialog = Dialog::remove(&id, &name);
            }
            LibraryAction::NewProfile => self.dialog = Dialog::new_profile(),
            LibraryAction::ImportFolder => self.dialog = Dialog::import_folder(),
        }
    }

    /// Performs a dialog request (M5). Create/Remove succeed → the dialog
    /// closes and the config persists; a refusal keeps the dialog open
    /// with the error written back into the form.
    fn handle_dialog_action(&mut self, action: DialogAction) {
        match action {
            DialogAction::Nothing => {}
            DialogAction::Close => self.dialog = Dialog::None,
            DialogAction::Create { id, name, folder } => {
                let Some(mut loaded) = self.loaded.take() else {
                    return;
                };
                let result = match &folder {
                    Some(folder) => {
                        mods::import_from_folder(&mut loaded.config, &id, &name, folder)
                    }
                    None => mods::add_profile(&mut loaded.config, &id, &name),
                };
                match result {
                    Ok(()) => {
                        self.dialog = Dialog::None;
                        self.action_error = None;
                        self.selected_profile = Some(id);
                        self.tab = Tab::Settings;
                        self.loaded = Some(loaded);
                        self.save_and_refresh();
                    }
                    Err(e) => {
                        self.loaded = Some(loaded);
                        self.dialog.set_error(e.to_string());
                    }
                }
            }
            DialogAction::Remove { id } => {
                let Some(mut loaded) = self.loaded.take() else {
                    return;
                };
                match mods::remove_profile(&mut loaded.config, &id) {
                    Ok(()) => {
                        // Stop editing a profile that no longer exists.
                        if self.selected_profile.as_deref() == Some(id.as_str()) {
                            self.selected_profile = None;
                        }
                        self.dialog = Dialog::None;
                        self.action_error = None;
                        self.loaded = Some(loaded);
                        self.save_and_refresh();
                    }
                    Err(e) => {
                        // The profile vanished (external edit) — nothing
                        // to confirm anymore; the Library says what happened.
                        self.dialog = Dialog::None;
                        self.action_error = Some(e.to_string());
                        self.loaded = Some(loaded);
                    }
                }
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
            // The four-section editor is almost always taller than the
            // window — keep the scrollbar visible so the user knows there
            // is more below the fold.
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| match loaded.config.profiles.get_mut(&selected) {
                Some(profile) => {
                    let profile_issues: Vec<ValidationIssue> = self
                        .issues
                        .iter()
                        .filter(|i| i.profile.as_deref() == Some(selected.as_str()))
                        .cloned()
                        .collect();
                    let dirty = profile_view::show(ui, &selected, profile, &profile_issues);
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
        let started = match action {
            LaunchAction::Start => self.start_launch(&mut loaded, &selected),
            LaunchAction::Kill => {
                if let Some(launch) = self.active_launch.as_mut() {
                    launch.kill();
                }
                false
            }
            LaunchAction::Nothing => false,
        };

        self.loaded = Some(loaded);

        // A launch stamps `last_launched` — persist like any edit.
        if dirty || started {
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
