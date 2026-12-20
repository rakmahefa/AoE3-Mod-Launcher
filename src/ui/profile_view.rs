//! The four settings entries, editable — one profile at a time.
//!
//! Sections follow [docs/CONFIGURATION.md](../../docs/CONFIGURATION.md)
//! exactly: **game** (executable), **wine** (prefix), **wrappers**,
//! **environment** (the `KEY=VALUE` table). Above them sits the M5 name
//! field (renaming = editing `display_name`; the profile id never
//! changes). Each section renders its own slice of the validation
//! snapshot right below the fields, so feedback is live. Everything is
//! plain immediate-mode editing of the in-memory [`Profile`]; the
//! caller (app) persists on change (write-through).

use eframe::egui;

use crate::config::{Profile, ValidationIssue, ValidationKind, WineArch};
use crate::ui::strings;

/// Shows the four sections for one profile. Returns `true` when anything
/// changed — the caller then saves (write-through) and revalidates.
pub fn show(
    ui: &mut egui::Ui,
    profile_id: &str,
    profile: &mut Profile,
    issues: &[ValidationIssue],
) -> bool {
    let mut dirty = false;

    dirty |= name_section(ui, profile_id, profile);
    dirty |= game_section(ui, profile, issues);
    dirty |= wine_section(ui, profile, issues);
    dirty |= wrappers_section(ui, profile);
    dirty |= environment_section(ui, profile);

    dirty
}

// ---------------------------------------------------------------------------
// Section 0 — display name (M5 rename)
// ---------------------------------------------------------------------------

fn name_section(ui: &mut egui::Ui, profile_id: &str, profile: &mut Profile) -> bool {
    let mut dirty = false;

    // The Library name — the only thing "rename" ever changes.
    let mut name = profile.display_name.clone();
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_DISPLAY_NAME);
        ui.add(
            egui::TextEdit::singleline(&mut name)
                .hint_text(strings::HINT_DISPLAY_NAME)
                .desired_width(ui.available_width()),
        );
    });
    if name != profile.display_name {
        profile.display_name = name;
        dirty = true;
    }
    ui.label(egui::RichText::new(strings::note_display_name(profile_id)).weak());

    dirty
}

// ---------------------------------------------------------------------------
// Section 1 — game (executable)
// ---------------------------------------------------------------------------

fn game_section(ui: &mut egui::Ui, profile: &mut Profile, issues: &[ValidationIssue]) -> bool {
    let mut dirty = false;

    ui.add_space(6.0);
    ui.heading(strings::SECTION_GAME);
    ui.add_space(4.0);

    // Executable path (entry 1). PathBuf ↔ String around the TextEdit.
    let mut exe = profile.game.executable.display().to_string();
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_EXECUTABLE);
        ui.add(
            egui::TextEdit::singleline(&mut exe)
                .hint_text(strings::HINT_EXECUTABLE)
                .desired_width(ui.available_width()),
        );
    });
    if exe != profile.game.executable.display().to_string() {
        profile.game.executable = exe.into();
        dirty = true;
    }

    // Extra CLI args: one space-separated line (AoE3 flags have no spaces).
    let args_line = profile.game.args.join(" ");
    let mut args = args_line.clone();
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_ARGS);
        ui.add(
            egui::TextEdit::singleline(&mut args)
                .hint_text(strings::HINT_ARGS)
                .desired_width(ui.available_width()),
        );
    });
    if args != args_line {
        profile.game.args = args.split_whitespace().map(str::to_owned).collect();
        dirty = true;
    }

    section_issues(ui, issues, &|kind| {
        matches!(
            kind,
            ValidationKind::MissingExecutable | ValidationKind::ExecutableNotFound { .. }
        )
    });

    dirty
}

// ---------------------------------------------------------------------------
// Section 2 — wine prefix
// ---------------------------------------------------------------------------

fn wine_section(ui: &mut egui::Ui, profile: &mut Profile, issues: &[ValidationIssue]) -> bool {
    let mut dirty = false;

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(2.0);
    ui.heading(strings::SECTION_WINE);
    ui.add_space(4.0);

    // Wine binary: "auto" | command name | absolute path.
    let mut binary = profile.wine.binary.clone();
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_BINARY);
        ui.add(
            egui::TextEdit::singleline(&mut binary)
                .hint_text(strings::HINT_BINARY)
                .desired_width(ui.available_width()),
        );
    });
    if binary != profile.wine.binary {
        profile.wine.binary = binary;
        dirty = true;
    }

    // WINEPREFIX path.
    let mut prefix = profile.wine.prefix.display().to_string();
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_PREFIX);
        ui.add(
            egui::TextEdit::singleline(&mut prefix)
                .hint_text(strings::HINT_PREFIX)
                .desired_width(ui.available_width()),
        );
    });
    if prefix != profile.wine.prefix.display().to_string() {
        profile.wine.prefix = prefix.into();
        dirty = true;
    }

    // Architecture (used when the prefix is created) + auto-create toggle.
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_ARCH);
        let selected = profile.wine.arch;
        egui::ComboBox::from_id_salt("wine_arch")
            .selected_text(selected.to_string())
            .show_ui(ui, |ui| {
                ui.selectable_value(
                    &mut profile.wine.arch,
                    WineArch::Win64,
                    WineArch::Win64.to_string(),
                );
                ui.selectable_value(
                    &mut profile.wine.arch,
                    WineArch::Win32,
                    WineArch::Win32.to_string(),
                );
            });
        if profile.wine.arch != selected {
            dirty = true;
        }
    });
    if ui
        .checkbox(
            &mut profile.wine.auto_create_prefix,
            strings::LABEL_AUTO_CREATE,
        )
        .changed()
    {
        dirty = true;
    }

    section_issues(ui, issues, &|kind| {
        matches!(
            kind,
            ValidationKind::MissingPrefix | ValidationKind::PrefixNotFound { .. }
        )
    });

    dirty
}

// ---------------------------------------------------------------------------
// Section 3 — wrappers
// ---------------------------------------------------------------------------

fn wrappers_section(ui: &mut egui::Ui, profile: &mut Profile) -> bool {
    let mut dirty = false;

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(2.0);
    ui.heading(strings::SECTION_WRAPPERS);
    ui.add_space(4.0);

    if ui
        .checkbox(&mut profile.wrappers.mangohud, strings::LABEL_MANGOHUD)
        .changed()
    {
        dirty = true;
    }
    if ui
        .checkbox(&mut profile.wrappers.gamemode, strings::LABEL_GAMEMODE)
        .changed()
    {
        dirty = true;
    }
    if ui
        .checkbox(&mut profile.wrappers.gamescope, strings::LABEL_GAMESCOPE)
        .changed()
    {
        dirty = true;
    }
    if ui
        .checkbox(&mut profile.wrappers.vkbasalt, strings::LABEL_VKBASALT)
        .changed()
    {
        dirty = true;
    }

    // gamescope args (only meaningful when gamescope is on, but always
    // visible so the setting is discoverable).
    let mut args = profile.wrappers.gamescope_args.clone();
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_GAMESCOPE_ARGS);
        ui.add(
            egui::TextEdit::singleline(&mut args)
                .hint_text(strings::HINT_GAMESCOPE_ARGS)
                .desired_width(ui.available_width()),
        );
    });
    if args != profile.wrappers.gamescope_args {
        profile.wrappers.gamescope_args = args;
        dirty = true;
    }

    dirty
}

// ---------------------------------------------------------------------------
// Section 4 — environment variables
// ---------------------------------------------------------------------------

fn environment_section(ui: &mut egui::Ui, profile: &mut Profile) -> bool {
    let mut dirty = false;

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(2.0);
    ui.heading(strings::SECTION_ENV);
    ui.add_space(2.0);
    ui.label(strings::NOTE_ENV_ORDER);
    ui.add_space(4.0);

    // Rows are rebuilt from the BTreeMap each frame; editing a key removes
    // the old entry and inserts the new one (a duplicate key collapses —
    // the same thing would happen on the next save anyway).
    let rows: Vec<(String, String)> = profile
        .environment
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    for (key, value) in rows {
        let mut new_key = key.clone();
        let mut new_value = value.clone();
        let mut remove = false;

        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut new_key)
                    .hint_text(strings::HINT_ENV_KEY)
                    .desired_width(240.0),
            );
            ui.label("=");
            // Leave room for the Remove button: in this non-wrapping
            // horizontal, a value field sized to the full remainder
            // pushes the button past the edge (it silently vanished).
            let value_width = (ui.available_width() - 92.0).max(140.0);
            ui.add(
                egui::TextEdit::singleline(&mut new_value)
                    .hint_text(strings::HINT_ENV_VALUE)
                    .desired_width(value_width),
            );
            if ui.small_button(strings::BTN_REMOVE).clicked() {
                remove = true;
            }
        });

        if remove {
            profile.environment.remove(&key);
            dirty = true;
        } else if new_key != key || new_value != value {
            profile.environment.remove(&key);
            profile.environment.insert(new_key, new_value);
            dirty = true;
        }
    }

    if ui.button(strings::BTN_ADD_ENV).clicked() {
        let mut candidate = "NEW_KEY".to_owned();
        let mut suffix = 1;
        while profile.environment.contains_key(&candidate) {
            candidate = format!("NEW_KEY_{suffix}");
            suffix += 1;
        }
        profile.environment.insert(candidate, String::new());
        dirty = true;
    }

    dirty
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Renders the validation issues matching `predicate` for one section, in
/// the issue's own severity color — the "red path" live feedback.
fn section_issues(
    ui: &mut egui::Ui,
    issues: &[ValidationIssue],
    predicate: &dyn Fn(&ValidationKind) -> bool,
) {
    for issue in issues.iter().filter(|i| predicate(&i.kind)) {
        let color = if issue.is_blocking() {
            egui::Color32::RED
        } else {
            egui::Color32::YELLOW
        };
        ui.colored_label(color, issue.to_string());
    }
}
