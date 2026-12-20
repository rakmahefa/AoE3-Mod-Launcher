//! Launch button, dry-run preview, and the live launch pane.
//!
//! The preview is rebuilt every frame from the current profile state
//! ([`crate::launcher::build_plan`] is pure). With M4 the button **really
//! launches**: the app feeds the profile into [`crate::launcher::start`]
//! and keeps the resulting [`ActiveLaunch`]; this view then renders its
//! status line, the streamed output and the Kill button, and asks the app
//! to start/kill via the returned [`LaunchAction`].

use eframe::egui;

use crate::config::Profile;
use crate::launcher::{ActiveLaunch, Phase};
use crate::ui::strings;

/// What the user asked for through this view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchAction {
    Nothing,
    /// The big button was clicked while no launch was active.
    Start,
    /// The Kill button was clicked.
    Kill,
}

/// Shows the launch area for one profile. `active` is the launch currently
/// running for *this* profile (if any) — a launch for another profile is
/// ignored here (one launch at a time, per M4 scope).
pub fn show(
    ui: &mut egui::Ui,
    profile_id: &str,
    profile: &Profile,
    active: Option<&ActiveLaunch>,
) -> LaunchAction {
    let mut action = LaunchAction::Nothing;
    let mine = active.filter(|a| a.profile_id == profile_id);

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(2.0);
    ui.heading(strings::LAUNCH_HEADING);
    ui.add_space(6.0);

    match crate::launcher::build_plan(profile_id, profile) {
        Ok(plan) => {
            // The exact command, monospace, one line (clipped rather than
            // wrapped so its shape stays readable).
            ui.label(strings::LABEL_PLAN);
            ui.add(
                egui::TextEdit::multiline(&mut plan.preview_command())
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(2)
                    .desired_width(ui.available_width())
                    .interactive(false),
            );

            // Missing prefix + auto_create → the engine runs wineboot -i first.
            if plan.init_prefix && mine.is_none() {
                ui.colored_label(egui::Color32::YELLOW, strings::NOTE_INIT_PREFIX);
            }

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let busy = mine.is_some_and(|l| !matches!(l.phase(), Phase::Done { .. }));
                let width = (ui.available_width() - 90.0).max(80.0);
                let button = || egui::Button::new(strings::BTN_LAUNCH);
                let response = if busy {
                    // Greyed out (and inert) while a launch is live.
                    ui.add_enabled_ui(false, |ui| ui.add_sized([width, 34.0], button()))
                        .inner
                } else {
                    ui.add_sized([width, 34.0], button())
                };
                if response.clicked() {
                    action = LaunchAction::Start;
                }
                let alive = mine.is_some_and(|l| !matches!(l.phase(), Phase::Done { .. }));
                if alive
                    && ui
                        .add_sized([80.0, 34.0], egui::Button::new(strings::BTN_KILL))
                        .clicked()
                {
                    action = LaunchAction::Kill;
                }
            });
        }
        Err(error) => {
            // The plan cannot even be drawn: unconfigured required entries.
            ui.colored_label(egui::Color32::RED, error.to_string());
        }
    }

    if let Some(launch) = mine {
        ui.add_space(8.0);
        match launch.phase() {
            Phase::Initializing => {
                ui.colored_label(egui::Color32::YELLOW, strings::STATUS_INITIALIZING);
            }
            Phase::Running { pid } => {
                ui.colored_label(egui::Color32::GREEN, strings::status_running(*pid));
            }
            Phase::Done { code, signal } => {
                let line = match (code, signal) {
                    (Some(code), _) => format!("Exited with code {code}"),
                    (None, Some(signal)) => format!("Killed by signal {signal}"),
                    (None, None) => "Exited".to_owned(),
                };
                let color = if code == &Some(0) {
                    egui::Color32::GREEN
                } else {
                    egui::Color32::RED
                };
                ui.colored_label(color, line);
            }
        }

        if !launch.log().is_empty() {
            ui.add_space(4.0);
            ui.label(strings::HEADING_OUTPUT);
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .id_salt("launch_log")
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for line in launch.log() {
                        ui.add(
                            egui::TextEdit::multiline(&mut line.as_str())
                                .font(egui::TextStyle::Monospace)
                                .desired_width(ui.available_width())
                                .interactive(false),
                        );
                    }
                });
        }
    }

    action
}
