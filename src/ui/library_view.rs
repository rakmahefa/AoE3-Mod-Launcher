//! The Library tab: the profile list, the port's counterpart of the
//! Windows launcher's mod list (M5).
//!
//! Pure rendering + intentions: the view never mutates the config — it
//! reports a [`LibraryAction`] and the app performs it through
//! [`crate::mods`] / [`crate::launcher`]. Each row shows the profile's
//! status at a glance: the issue marker (blocking / warning / clean, or
//! the running mark), the startup-default mark, and when it last ran.

use eframe::egui;

use crate::config::{Config, ValidationIssue};
use crate::ui::strings;

/// What the user asked for through the Library.
#[derive(Debug, PartialEq, Eq)]
pub enum LibraryAction {
    Nothing,
    /// Open the profile in the Settings editor.
    OpenInEditor(String),
    /// Launch straight from the list (one launch at a time, M4 contract).
    Launch(String),
    /// Make this the profile the launcher opens at startup.
    MakeDefault(String),
    Clone(String),
    /// Ask for confirmation (opens the remove dialog).
    Remove(String),
    NewProfile,
    ImportFolder,
}

/// Shows the Library. `running_id` is the profile id with a live
/// (non-`Done`) launch, if any — the row marker becomes a running
/// indicator and every Launch button is inert while a launch is up.
pub fn show(
    ui: &mut egui::Ui,
    config: &Config,
    issues: &[ValidationIssue],
    running_id: Option<&str>,
    config_error: Option<&str>,
    action_error: Option<&str>,
) -> LibraryAction {
    let mut action = LibraryAction::Nothing;

    ui.heading(strings::TAB_LIBRARY);
    ui.add_space(8.0);

    if let Some(err) = config_error {
        ui.colored_label(egui::Color32::RED, strings::config_error(err));
        ui.add_space(4.0);
    }
    if let Some(err) = action_error {
        ui.colored_label(egui::Color32::RED, strings::action_error(err));
        ui.add_space(4.0);
    }

    ui.label(strings::profile_count(config.profiles.len()));
    ui.add_space(4.0);

    // The M5 flow hangs off these two buttons.
    ui.horizontal(|ui| {
        if ui.button(strings::BTN_NEW_PROFILE).clicked() {
            action = LibraryAction::NewProfile;
        }
        if ui.button(strings::BTN_IMPORT_FOLDER).clicked() {
            action = LibraryAction::ImportFolder;
        }
    });
    ui.add_space(6.0);

    let active = config.active_profile_id();
    let now = crate::mods::now_unix();
    let busy = running_id.is_some();

    for (id, profile) in &config.profiles {
        let name = if profile.display_name.is_empty() {
            id.as_str()
        } else {
            profile.display_name.as_str()
        };
        let running = running_id == Some(id.as_str());

        let blocking = issues
            .iter()
            .any(|i| i.is_blocking() && i.profile.as_deref() == Some(id.as_str()));
        let warning = !blocking
            && issues
                .iter()
                .any(|i| i.profile.as_deref() == Some(id.as_str()));

        let (marker, color) = if running {
            (strings::MARK_RUNNING, egui::Color32::GREEN)
        } else if blocking {
            (strings::MARK_BLOCKING, egui::Color32::RED)
        } else if warning {
            (strings::MARK_WARNINGS, egui::Color32::YELLOW)
        } else {
            (strings::MARK_CLEAN, egui::Color32::GREEN)
        };

        ui.horizontal(|ui| {
            // Status marker, sized to be readable at a glance — a plain
            // 12 px "!" on this dark background was nearly invisible.
            ui.colored_label(color, egui::RichText::new(marker).strong().size(16.0));
            let line = strings::profile_line(name, id, Some(id) == active.as_ref());
            if ui.selectable_label(false, line).clicked() {
                action = LibraryAction::OpenInEditor(id.clone());
            }
            // Row buttons, packed against the right edge (right_to_left
            // places the first widget added at the far right).
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button(strings::BTN_REMOVE).clicked() {
                    action = LibraryAction::Remove(id.clone());
                }
                if ui.small_button(strings::BTN_CLONE).clicked() {
                    action = LibraryAction::Clone(id.clone());
                }
                if Some(id) != active.as_ref()
                    && ui.small_button(strings::BTN_MAKE_DEFAULT).clicked()
                {
                    action = LibraryAction::MakeDefault(id.clone());
                }
                if ui
                    .add_enabled(!busy, egui::Button::new(strings::BTN_LAUNCH).small())
                    .clicked()
                {
                    action = LibraryAction::Launch(id.clone());
                }
            });
        });

        // Status line: when did this profile last run? Indented so it
        // sits under the profile name, not under the status marker.
        let last = match profile.last_launched {
            Some(secs) => strings::last_launched(now, secs),
            None => strings::NEVER_LAUNCHED.to_owned(),
        };
        ui.indent(egui::Id::unique((id.as_str(), "last_launched")), |ui| {
            ui.label(egui::RichText::new(last).weak());
        });
        ui.add_space(4.0);
    }

    if !config.profiles.is_empty() {
        ui.add_space(2.0);
        ui.label(strings::NOTE_LIBRARY_CLICK);
    }

    action
}
