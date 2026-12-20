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

pub const NOTE_LIBRARY_CLICK: &str =
    "Click a profile to edit its four entries (executable, Wine prefix, wrappers, env vars).";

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
// M3 — profile editor (the four sections)
// ---------------------------------------------------------------------------

pub const LABEL_PROFILE: &str = "Profile:";
pub const NOTE_SETTINGS_EDITING: &str =
    "Changes are saved to config.toml as you type (write-through), and the file reloads if you edit it by hand.";
pub const NOTE_PICK_PROFILE: &str = "No profile to edit.";

pub const SECTION_GAME: &str = "Game";
pub const LABEL_EXECUTABLE: &str = "Executable:";
pub const HINT_EXECUTABLE: &str = "path to the Windows .exe run through Wine";
pub const LABEL_ARGS: &str = "Arguments:";
pub const HINT_ARGS: &str = "space-separated, e.g. -novsync";

pub const SECTION_WINE: &str = "Wine";
pub const LABEL_BINARY: &str = "Wine binary:";
pub const HINT_BINARY: &str = "auto = wine64 then wine from PATH, or an absolute path";
pub const LABEL_PREFIX: &str = "Prefix (WINEPREFIX):";
pub const HINT_PREFIX: &str = "one prefix per profile is recommended";
pub const LABEL_ARCH: &str = "Architecture:";
pub const LABEL_AUTO_CREATE: &str = "Create the prefix automatically (wineboot -i) when missing";

pub const SECTION_WRAPPERS: &str = "Wrappers";
pub const LABEL_MANGOHUD: &str = "MangoHud";
pub const LABEL_GAMEMODE: &str = "GameMode";
pub const LABEL_GAMESCOPE: &str = "gamescope";
pub const LABEL_VKBASALT: &str = "vkBasalt (ENABLE_VKBASALT=1)";
pub const LABEL_GAMESCOPE_ARGS: &str = "gamescope arguments:";
pub const HINT_GAMESCOPE_ARGS: &str = "e.g. -w 1920 -h 1080";

pub const SECTION_ENV: &str = "Environment variables";
pub const NOTE_ENV_ORDER: &str =
    "Injected into the game process last — user variables always win (even over WINEPREFIX).";
pub const HINT_ENV_KEY: &str = "KEY";
pub const HINT_ENV_VALUE: &str = "value";
pub const BTN_REMOVE: &str = "Remove";
pub const BTN_ADD_ENV: &str = "Add variable";

// ---------------------------------------------------------------------------
// M3 — launch view
// ---------------------------------------------------------------------------

pub const LAUNCH_HEADING: &str = "Launch";
pub const LABEL_PLAN: &str = "Dry-run plan (exact command):";
pub const BTN_LAUNCH: &str = "Launch";
pub const NOTE_INIT_PREFIX: &str =
    "Wine prefix missing — it will be created (wineboot -i) before launch.";

// ---------------------------------------------------------------------------
// M4 — live launch
// ---------------------------------------------------------------------------

pub const BTN_KILL: &str = "Kill";
pub const HEADING_OUTPUT: &str = "Live output";
pub const STATUS_INITIALIZING: &str = "Initializing the Wine prefix (wineboot -i)…";
pub const ERR_LAUNCH: &str = "Launch failed:";

// ---------------------------------------------------------------------------
// Library profile rows
// ---------------------------------------------------------------------------

pub const MARK_BLOCKING: &str = "!";
pub const MARK_WARNINGS: &str = "?";
pub const MARK_CLEAN: &str = "•";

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

/// "Running — pid N" — the live status line while the game is up.
pub fn status_running(pid: u32) -> String {
    format!("Running — pid {pid}")
}

/// "<ERR_LAUNCH> <message>" — launch-time failure line.
pub fn launch_error(message: &str) -> String {
    format!("{ERR_LAUNCH} {message}")
}

/// "<ERR_PREFIX> <message>" — sticky config error line.
pub fn config_error(message: &str) -> String {
    format!("{ERR_PREFIX} {message}")
}
