//! Launch button + dry-run plan preview.
//!
//! The preview is rebuilt every frame from the current profile state
//! ([`crate::launcher::build_plan`] is pure), so the exact command is always
//! in step with the editor. In M3 clicking **Launch** confirms the dry-run
//! build; the launch engine (M4) will execute this exact plan.

use eframe::egui;

use crate::config::Profile;
use crate::launcher;
use crate::ui::strings;

/// Shows the launch area for one profile. Returns `true` when the Launch
/// button was clicked (M3: the dry-run note; M4: spawn the plan).
pub fn show(ui: &mut egui::Ui, profile_id: &str, profile: &Profile) -> bool {
    let mut clicked = false;

    ui.add_space(12.0);
    ui.separator();
    ui.add_space(2.0);
    ui.heading(strings::LAUNCH_HEADING);
    ui.add_space(6.0);

    match launcher::build_plan(profile_id, profile) {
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

            // Missing prefix + auto_create → M4 will run wineboot -i first.
            if plan.init_prefix {
                ui.colored_label(egui::Color32::YELLOW, strings::NOTE_INIT_PREFIX);
            }

            let button = egui::Button::new(strings::BTN_LAUNCH);
            if ui.add_sized([ui.available_width(), 34.0], button).clicked() {
                clicked = true;
            }
        }
        Err(error) => {
            // The plan cannot even be drawn: unconfigured required entries.
            ui.colored_label(egui::Color32::RED, error.to_string());
        }
    }

    clicked
}
