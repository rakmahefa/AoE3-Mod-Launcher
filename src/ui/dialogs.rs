//! Profile-management dialogs (M5): new profile, import from folder,
//! remove confirmation.
//!
//! The dialogs own their form state (typed text, live validation, the
//! executable-probe cache) and are pure UI: they never mutate the
//! config. They report an intention through [`DialogAction`], and the
//! app performs it via [`crate::mods`] — that split is what keeps the
//! whole profile engine headless-testable ([CLAUDE.md](../../CLAUDE.md)).
//!
//! A dialog stays open until the app confirms success: on failure the
//! app writes the error back with [`Dialog::set_error`] and the user
//! can fix the field instead of losing what they typed.

use std::path::{Path, PathBuf};

use eframe::egui;

use crate::mods;
use crate::ui::strings;

/// Which dialog is open (at most one), with its form state.
#[derive(Debug, Default)]
pub enum Dialog {
    #[default]
    None,
    NewProfile {
        name: String,
        id: String,
        /// The user edited the id by hand → stop deriving it from the name.
        id_touched: bool,
        /// Failure reported by the app after a Create was refused.
        error: Option<String>,
    },
    ImportFolder {
        name: String,
        id: String,
        id_touched: bool,
        folder: String,
        /// (folder text, probe result) — the probe re-runs only when the
        /// folder text changed; a read_dir per frame is avoidable, so it
        /// is avoided.
        probe: Option<(String, Option<PathBuf>)>,
        error: Option<String>,
    },
    RemoveConfirm {
        id: String,
        name: String,
    },
}

impl Dialog {
    pub fn new_profile() -> Self {
        Dialog::NewProfile {
            name: String::new(),
            id: String::new(),
            id_touched: false,
            error: None,
        }
    }

    pub fn import_folder() -> Self {
        Dialog::ImportFolder {
            name: String::new(),
            id: String::new(),
            id_touched: false,
            folder: String::new(),
            probe: None,
            error: None,
        }
    }

    pub fn remove(id: &str, name: &str) -> Self {
        Dialog::RemoveConfirm {
            id: id.to_owned(),
            name: name.to_owned(),
        }
    }

    /// Writes an app-side failure into the still-open form, so the user
    /// can fix the field instead of retyping everything.
    pub fn set_error(&mut self, message: String) {
        match self {
            Dialog::NewProfile { error, .. } | Dialog::ImportFolder { error, .. } => {
                *error = Some(message)
            }
            Dialog::None | Dialog::RemoveConfirm { .. } => {}
        }
    }
}

/// What the app should do about the dialog this frame.
#[derive(Debug, PartialEq, Eq)]
pub enum DialogAction {
    /// Nothing was requested — the dialog stays open.
    Nothing,
    /// Create was clicked with a valid form; the app performs the
    /// operation and closes the dialog on success.
    Create {
        id: String,
        name: String,
        /// `Some` = import (probed folder), `None` = plain new profile.
        folder: Option<PathBuf>,
    },
    /// Remove was confirmed.
    Remove { id: String },
    /// The dialog was dismissed (Cancel or the window's ✕).
    Close,
}

/// Shows the open dialog above everything else. `ids` are the existing
/// profile ids, for live validation and id suggestions.
pub fn show(ui: &mut egui::Ui, dialog: &mut Dialog, ids: &[String]) -> DialogAction {
    let mut action = DialogAction::Nothing;

    match dialog {
        Dialog::None => {}
        Dialog::NewProfile {
            name,
            id,
            id_touched,
            error,
        } => {
            let mut open = true;
            egui::Window::new(strings::DLG_NEW_TITLE)
                .id(egui::Id::unique("dlg_new_profile"))
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .default_width(440.0)
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    name_and_id_fields(ui, ids, name, id, id_touched);
                    let id_ok = validation_line(ui, ids, id, error);
                    match create_cancel_buttons(ui, id_ok) {
                        FormOutcome::Create => {
                            action = DialogAction::Create {
                                id: id.clone(),
                                name: name.clone(),
                                folder: None,
                            };
                        }
                        FormOutcome::Cancel => action = DialogAction::Close,
                        FormOutcome::Wait => {}
                    }
                });
            if !open {
                action = DialogAction::Close;
            }
        }
        Dialog::ImportFolder {
            name,
            id,
            id_touched,
            folder,
            probe,
            error,
        } => {
            let mut open = true;
            egui::Window::new(strings::DLG_IMPORT_TITLE)
                .id(egui::Id::unique("dlg_import_folder"))
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .default_width(440.0)
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    name_and_id_fields(ui, ids, name, id, id_touched);
                    let folder_path = folder_field(ui, folder, probe);
                    ui.label(
                        egui::RichText::new(strings::import_prefix_proposal(
                            &mods::propose_prefix(id),
                        ))
                        .weak(),
                    );
                    let id_ok = validation_line(ui, ids, id, error);
                    let folder_ok = !folder.trim().is_empty();
                    if !folder_ok {
                        ui.colored_label(egui::Color32::RED, strings::ERR_EMPTY_FOLDER);
                    }
                    match create_cancel_buttons(ui, id_ok && folder_ok) {
                        FormOutcome::Create => {
                            action = DialogAction::Create {
                                id: id.clone(),
                                name: name.clone(),
                                folder: Some(folder_path),
                            };
                        }
                        FormOutcome::Cancel => action = DialogAction::Close,
                        FormOutcome::Wait => {}
                    }
                });
            if !open {
                action = DialogAction::Close;
            }
        }
        Dialog::RemoveConfirm { id, name } => {
            let mut open = true;
            egui::Window::new(strings::DLG_REMOVE_TITLE)
                .id(egui::Id::unique("dlg_remove_profile"))
                .open(&mut open)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .default_width(440.0)
                .resizable(false)
                .collapsible(false)
                .show(ui.ctx(), |ui| {
                    // The full question lives in the body (it wraps); a
                    // long profile name would otherwise be clipped in the
                    // title bar — hiding the id the user is confirming.
                    ui.label(egui::RichText::new(strings::remove_profile_title(name, id)).strong());
                    ui.add_space(4.0);
                    ui.label(strings::NOTE_REMOVE_SAFE);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(strings::BTN_REMOVE).clicked() {
                            action = DialogAction::Remove { id: id.clone() };
                        }
                        if ui.button(strings::BTN_CANCEL).clicked() {
                            action = DialogAction::Close;
                        }
                    });
                });
            if !open {
                action = DialogAction::Close;
            }
        }
    }

    action
}

// ---------------------------------------------------------------------------
// Shared form pieces
// ---------------------------------------------------------------------------

/// Outcome of the Create/Cancel button row.
enum FormOutcome {
    Wait,
    Create,
    Cancel,
}

/// The name + id pair, shared by both creation dialogs. The id is
/// derived from the name (via [`mods::suggest_id`]) until the user
/// edits it by hand.
fn name_and_id_fields(
    ui: &mut egui::Ui,
    ids: &[String],
    name: &mut String,
    id: &mut String,
    id_touched: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_DISPLAY_NAME);
        ui.add(
            egui::TextEdit::singleline(name)
                .hint_text(strings::HINT_DISPLAY_NAME)
                .desired_width(ui.available_width()),
        );
    });

    if !*id_touched {
        *id = mods::suggest_id(ids, name);
    }
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_PROFILE_ID);
        let response = ui.add(
            egui::TextEdit::singleline(id)
                .hint_text(strings::HINT_PROFILE_ID)
                .desired_width(ui.available_width()),
        );
        if response.changed() {
            *id_touched = true;
        }
    });
}

/// Renders the live validation sentence (id rules, duplicates) and the
/// app-reported failure, if any. Returns whether the form is valid —
/// the Create button is gated on it.
fn validation_line(
    ui: &mut egui::Ui,
    ids: &[String],
    id: &str,
    error: &mut Option<String>,
) -> bool {
    let mut valid = true;
    if let Err(e) = mods::validate_new_id(ids, id) {
        ui.colored_label(egui::Color32::RED, e.to_string());
        valid = false;
    }
    if let Some(message) = error.take() {
        // Show an app-side failure once, then let live validation take
        // over again.
        ui.colored_label(egui::Color32::RED, message);
        valid = false;
    }
    valid
}

/// The mod-folder field with its live probe (new/import dialog),
/// returning the typed path.
fn folder_field(
    ui: &mut egui::Ui,
    folder: &mut String,
    cache: &mut Option<(String, Option<PathBuf>)>,
) -> PathBuf {
    ui.horizontal(|ui| {
        ui.label(strings::LABEL_FOLDER);
        ui.add(
            egui::TextEdit::singleline(folder)
                .hint_text(strings::HINT_FOLDER)
                .desired_width(ui.available_width()),
        );
    });

    let executable = probe_with_cache(folder, cache);
    match executable {
        Some(exe) => {
            ui.colored_label(egui::Color32::GREEN, strings::import_exe_found(&exe));
        }
        None => {
            ui.colored_label(egui::Color32::YELLOW, strings::NOTE_IMPORT_NONE);
        }
    }
    PathBuf::from(folder.trim())
}

/// The Create/Cancel row; Create is inert until `enabled`.
fn create_cancel_buttons(ui: &mut egui::Ui, enabled: bool) -> FormOutcome {
    let mut outcome = FormOutcome::Wait;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(enabled, egui::Button::new(strings::BTN_CREATE))
            .clicked()
        {
            outcome = FormOutcome::Create;
        }
        if ui.button(strings::BTN_CANCEL).clicked() {
            outcome = FormOutcome::Cancel;
        }
    });
    outcome
}

/// Probes `folder_text` for a game executable, caching by text so the
/// filesystem is only touched when the text changed.
fn probe_with_cache(
    folder_text: &str,
    cache: &mut Option<(String, Option<PathBuf>)>,
) -> Option<PathBuf> {
    if let Some((text, hit)) = cache.as_ref() {
        if text == folder_text {
            return hit.clone();
        }
    }
    let hit = if folder_text.trim().is_empty() {
        None
    } else {
        mods::probe_game_executable(Path::new(folder_text.trim()))
    };
    *cache = Some((folder_text.to_owned(), hit.clone()));
    hit
}
