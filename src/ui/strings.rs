//! User-facing strings in one place.
//!
//! English only for now; localization is a later milestone (see
//! [MILESTONES.md](../../MILESTONES.md) backlog). Keeping every label and
//! every *sentence built for display* here makes them greppable and
//! swappable, and lets diagnostic logs stay English by construction.

// ---------------------------------------------------------------------------
// Labels (plain)
// ---------------------------------------------------------------------------

pub const APP_TITLE: &str = "AoE3 Mod Launcher";
pub const STATUS_WIP: &str = "Linux port — work in progress";

pub const TAB_LIBRARY: &str = "Library";
pub const TAB_SETTINGS: &str = "Settings";
pub const TAB_ABOUT: &str = "About";

pub const MARK_ACTIVE: &str = "• active";

pub const NOTE_LIBRARY_READONLY: &str =
    "Read-only view in M2 — editing the four entries arrives with the launcher GUI (M3).";

pub const PLACEHOLDER_SETTINGS: &str = "The four profile entries — executable, Wine prefix, \
wrappers, environment variables — will be edited here (M3).";

pub const PLACEHOLDER_ABOUT: &str = "AoE3 Mod Launcher — Linux port.\n\
Rust + egui; the game runs through Wine.\n\
See MILESTONES.md for progress.";

pub const CONFIG_FILE_LABEL: &str = "Configuration file:";
pub const VALIDATION_LABEL: &str = "Validation:";
pub const VALIDATION_OK: &str = "no issues";

pub const CONFIG_UNAVAILABLE: &str =
    "Configuration unavailable — check the console output for the error.";
pub const CONFIG_DIR_NONE: &str = "No config directory on this platform.";

pub const ERR_PREFIX: &str = "Configuration error:";

// ---------------------------------------------------------------------------
// Sentences built at runtime (format strings live here too, not at call sites)
// ---------------------------------------------------------------------------

/// "N profile(s)" — the count shown above the profile list.
pub fn profile_count(count: usize) -> String {
    format!("{count} profile(s)")
}

/// One row of the profile list: "<name> (<id>)" + the active mark.
pub fn profile_line(name: &str, id: &str, active: bool) -> String {
    if active {
        format!("{name} ({id}) {MARK_ACTIVE}")
    } else {
        format!("{name} ({id})")
    }
}

/// "N error(s), M warning(s)" — the validation snapshot headline.
pub fn validation_summary(errors: usize, warnings: usize) -> String {
    format!("{errors} error(s), {warnings} warning(s)")
}

/// "<ERR_PREFIX> <message>" — sticky config error line.
pub fn config_error(message: &str) -> String {
    format!("{ERR_PREFIX} {message}")
}
