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
    "Click a profile to edit its four entries — or use the row buttons to launch, clone, set the startup default or remove it.";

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
// M5 — profile management (Library actions + dialogs)
// ---------------------------------------------------------------------------

pub const BTN_NEW_PROFILE: &str = "New profile";
pub const BTN_IMPORT_FOLDER: &str = "Import from folder";
pub const BTN_CLONE: &str = "Clone";
pub const BTN_MAKE_DEFAULT: &str = "Set as default";
pub const BTN_CREATE: &str = "Create";
pub const BTN_CANCEL: &str = "Cancel";
// BTN_REMOVE ("Remove") already exists — same word, same meaning as here.

pub const MARK_RUNNING: &str = "\u{25b6} running";
pub const NEVER_LAUNCHED: &str = "never launched";

pub const LABEL_DISPLAY_NAME: &str = "Name:";
pub const HINT_DISPLAY_NAME: &str = "shown in the Library";
pub const LABEL_PROFILE_ID: &str = "Profile id:";
pub const HINT_PROFILE_ID: &str = "a-z 0-9 _ - — the TOML key, fixed once created";
pub const LABEL_FOLDER: &str = "Mod folder:";
pub const HINT_FOLDER: &str = "the folder containing the mod's age3y.exe";

pub const DLG_NEW_TITLE: &str = "New profile";
pub const DLG_IMPORT_TITLE: &str = "Import from folder";
/// Short title-bar text: the full "<name> (<id>)?" question goes in the
/// dialog body, where it wraps instead of being clipped.
pub const DLG_REMOVE_TITLE: &str = "Remove profile";
pub const NOTE_REMOVE_SAFE: &str =
    "This removes the profile entry only \u{2014} game files, mods and Wine prefixes are never touched.";
pub const NOTE_IMPORT_NONE: &str =
    "No age3y.exe / age3x.exe / age3.exe found in the folder \u{2014} the executable will be left empty for you to set.";
pub const ERR_EMPTY_FOLDER: &str = "the mod folder is required";
pub const ERR_ACTION: &str = "Action failed:";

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

/// "<ERR_ACTION> <message>" — a profile operation was refused (M5).
pub fn action_error(message: &str) -> String {
    format!("{ERR_ACTION} {message}")
}

/// "Remove profile '<name>' (<id>)?" — the confirm-dialog title (M5).
pub fn remove_profile_title(name: &str, id: &str) -> String {
    format!("Remove profile '{name}' ({id})?")
}

/// "Library name — the profile id '<id>' never changes." — the editor's
/// name-field note (M5 rename).
pub fn note_display_name(id: &str) -> String {
    format!("Library name — the profile id '{id}' never changes.")
}

/// "Executable found: <path>" — the live probe result in the import dialog.
pub fn import_exe_found(path: &std::path::Path) -> String {
    format!("Executable found: {}", path.display())
}

/// "A fresh Wine prefix will be proposed: <path>" — import dialog note.
pub fn import_prefix_proposal(path: &std::path::Path) -> String {
    format!("A fresh Wine prefix will be proposed: {}", path.display())
}

/// "last launched <relative age>" — the Library status line (M5).
/// Clamps clock skew to "just now" rather than going negative.
pub fn last_launched(now: u64, then: u64) -> String {
    let Some(elapsed) = now.checked_sub(then) else {
        return "last launched just now".to_owned();
    };
    let age = if elapsed < 60 {
        "just now".to_owned()
    } else if elapsed < 3600 {
        format!("{} min ago", elapsed / 60)
    } else if elapsed < 86_400 {
        format!("{} h ago", elapsed / 3600)
    } else if elapsed < 30 * 86_400 {
        format!("{} days ago", elapsed / 86_400)
    } else {
        "more than a month ago".to_owned()
    };
    format!("last launched {age}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_launched_wording_covers_the_buckets() {
        let then = 1_000_000;
        assert_eq!(last_launched(then + 30, then), "last launched just now");
        assert_eq!(last_launched(then + 300, then), "last launched 5 min ago");
        assert_eq!(
            last_launched(then + 3 * 3600, then),
            "last launched 3 h ago"
        );
        assert_eq!(
            last_launched(then + 2 * 86_400, then),
            "last launched 2 days ago"
        );
        assert_eq!(
            last_launched(then + 400 * 86_400, then),
            "last launched more than a month ago"
        );
        // Clock skew backwards must not produce a negative age.
        assert_eq!(last_launched(then - 5, then), "last launched just now");
    }
}
