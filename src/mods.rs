//! Profile management (M5): profiles behave like the Windows launcher's
//! mod list — add, clone, remove, import from a mod folder.
//!
//! Everything here is a **pure transform of [`Config`]**: no process is
//! spawned and no file outside `config.toml` is ever created, deleted or
//! modified — game folders, mods and Wine prefixes stay untouched by
//! design ([CLAUDE.md](../CLAUDE.md) user-data safety; the remove dialog
//! says so too). That keeps the module headless-testable: the app calls
//! one of these, then persists through the normal write-through save.
//!
//! Renaming needs no operation of its own: it is editing
//! [`Profile::display_name`] in the editor — the profile **id** (the TOML
//! key) is immutable once created, exactly as documented in
//! [docs/CONFIGURATION.md](../docs/CONFIGURATION.md).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::{
    is_valid_profile_id, Config, GameSettings, Profile, WineArch, WineSettings, WrapperSettings,
};

/// Why a profile operation was refused — typed, surfaced in the dialogs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModsError {
    /// The dialog's id field is empty.
    MissingId,
    /// The id contains characters outside `[a-z0-9_-]`.
    InvalidId(String),
    /// A profile with this id already exists (the id is the TOML key).
    DuplicateId(String),
    /// Clone/remove/rename target that does not exist (external edit race).
    ProfileNotFound(String),
}

impl fmt::Display for ModsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModsError::MissingId => write!(f, "profile id is required"),
            ModsError::InvalidId(id) => {
                write!(f, "profile id '{id}' may only contain a-z 0-9 _ -")
            }
            ModsError::DuplicateId(id) => {
                write!(f, "a profile named '{id}' already exists")
            }
            ModsError::ProfileNotFound(id) => {
                write!(f, "profile '{id}' does not exist")
            }
        }
    }
}

impl std::error::Error for ModsError {}

// ---------------------------------------------------------------------------
// Add / clone / remove
// ---------------------------------------------------------------------------

/// Checks an id for a profile that is about to be created. `existing` is
/// the list of ids already taken. Public so the dialogs can validate the
/// field live, before anything is created.
pub fn validate_new_id(existing: &[String], id: &str) -> Result<(), ModsError> {
    if id.is_empty() {
        return Err(ModsError::MissingId);
    }
    if !is_valid_profile_id(id) {
        return Err(ModsError::InvalidId(id.to_owned()));
    }
    if existing.iter().any(|taken| taken == id) {
        return Err(ModsError::DuplicateId(id.to_owned()));
    }
    Ok(())
}

/// A brand-new profile: no paths (validation will say "not configured
/// yet"), wine on `auto`, prefix auto-creation on — the user fills the
/// four entries in the editor, exactly like a first-run example profile.
fn empty_profile(display_name: &str) -> Profile {
    Profile {
        display_name: display_name.to_owned(),
        last_launched: None,
        game: GameSettings {
            executable: PathBuf::new(),
            args: Vec::new(),
        },
        wine: WineSettings {
            binary: "auto".to_owned(),
            prefix: PathBuf::new(),
            arch: WineArch::Win64,
            auto_create_prefix: true,
        },
        wrappers: WrapperSettings::default(),
        environment: BTreeMap::new(),
    }
}

/// Adds an empty profile under `id`. Id rules (lowercase, unique) are
/// enforced here too — not only in the dialog — so an external config
/// edit cannot smuggle in a duplicate key between the dialog check and
/// the insert.
pub fn add_profile(config: &mut Config, id: &str, display_name: &str) -> Result<(), ModsError> {
    let ids: Vec<String> = config.profiles.keys().cloned().collect();
    validate_new_id(&ids, id)?;
    config
        .profiles
        .insert(id.to_owned(), empty_profile(display_name));
    Ok(())
}

/// Clones a profile (every entry verbatim) under a fresh id
/// (`<source>-copy`, `-2`, `-3`, … as needed). The display name gets
/// " (copy)"; `last_launched` resets — the copy has not run yet. The
/// prefix is copied as-is: sharing one prefix between two profiles is a
/// legitimate choice (one mod, two entry points); the editor's hint
/// recommends one prefix per profile for those who want isolation.
/// Returns the new id so the caller can open it in the editor.
pub fn clone_profile(config: &mut Config, source_id: &str) -> Result<String, ModsError> {
    let source = config
        .profiles
        .get(source_id)
        .ok_or_else(|| ModsError::ProfileNotFound(source_id.to_owned()))?
        .clone();

    let ids: Vec<String> = config.profiles.keys().cloned().collect();
    let new_id = suggest_id(&ids, &format!("{source_id}-copy"));

    let mut copy = source;
    copy.display_name = if copy.display_name.is_empty() {
        format!("{source_id} (copy)")
    } else {
        format!("{} (copy)", copy.display_name)
    };
    copy.last_launched = None;

    config.profiles.insert(new_id.clone(), copy);
    Ok(new_id)
}

/// Removes a profile from the launcher. Never deletes or moves anything
/// on disk. When the removed profile was the startup default, the
/// default falls back to "first profile (sorted)" by clearing the field.
pub fn remove_profile(config: &mut Config, id: &str) -> Result<(), ModsError> {
    if config.profiles.remove(id).is_none() {
        return Err(ModsError::ProfileNotFound(id.to_owned()));
    }
    if config.default_profile.as_deref() == Some(id) {
        config.default_profile = None;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Import from folder
// ---------------------------------------------------------------------------

/// The executable names probed in a mod folder, in priority order: mods
/// ship a *cloned* `age3y.exe` (The Asian Dynasties binary), older
/// expansions `age3x.exe`, the vanilla game `age3.exe`.
pub const GAME_EXE_CANDIDATES: [&str; 3] = ["age3y.exe", "age3x.exe", "age3.exe"];

/// Looks for a game executable directly inside `folder` (not recursive —
/// a mod's launcher exe sits at the root of its folder). Case-insensitive
/// (the folder may come from a Windows checkout). Returns the best match
/// by [`GAME_EXE_CANDIDATES`] priority.
pub fn probe_game_executable(folder: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(folder).ok()?;
    let mut found: BTreeMap<&str, PathBuf> = BTreeMap::new();
    for entry in entries.flatten() {
        // Only regular files count — a folder named `age3y.exe` is not a
        // game executable.
        let is_file = entry.file_type().map(|t| t.is_file()).unwrap_or(false);
        if !is_file {
            continue;
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        // Skip non-matching files (a mod folder has readmes, art, …).
        let Some(candidate) = GAME_EXE_CANDIDATES.iter().find(|probe| **probe == lower) else {
            continue;
        };
        found.insert(candidate, entry.path());
    }
    GAME_EXE_CANDIDATES
        .iter()
        .find_map(|probe| found.get(probe).cloned())
}

/// The prefix proposed for a new/imported profile: `~/.wine-aoe3-<id>`,
/// `~`-relative (portable in the config file, expanded at use). Fresh by
/// construction, user-editable, and created by `wineboot -i` on first
/// launch when auto-create is on.
pub fn propose_prefix(id: &str) -> PathBuf {
    PathBuf::from(format!("~/.wine-aoe3-{id}"))
}

/// Creates a profile for a mod folder: prefills the executable when one
/// of [`GAME_EXE_CANDIDATES`] is found, and proposes a fresh prefix
/// ([`propose_prefix`]). A folder without a known exe still creates the
/// profile (paths empty) — validation then shows what is missing, and
/// the user can fill it in by hand.
pub fn import_from_folder(
    config: &mut Config,
    id: &str,
    display_name: &str,
    folder: &Path,
) -> Result<(), ModsError> {
    add_profile(config, id, display_name)?;
    if let Some(profile) = config.profiles.get_mut(id) {
        if let Some(executable) = probe_game_executable(folder) {
            profile.game.executable = executable;
        }
        profile.wine.prefix = propose_prefix(id);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Id suggestion + time
// ---------------------------------------------------------------------------

/// Turns a desired name into a legal, unused profile id:
/// lowercase, `a-z 0-9` kept, everything else collapsed to single `-`,
/// edges trimmed; empty result → `profile`. Appends `-2`, `-3`, … until
/// the id is free (`ids` = ids already taken).
pub fn suggest_id(ids: &[String], desired: &str) -> String {
    let mut base = String::with_capacity(desired.len());
    let mut last_was_separator = true; // eat leading separators
    for c in desired.chars() {
        if c.is_ascii_alphanumeric() {
            base.push(c.to_ascii_lowercase());
            last_was_separator = false;
        } else if !last_was_separator {
            base.push('-');
            last_was_separator = true;
        }
    }
    while base.ends_with('-') {
        base.pop();
    }
    if base.is_empty() {
        base.push_str("profile");
    }

    if !ids.contains(&base) {
        return base;
    }
    // `ids` is finite, so this loop terminates.
    let mut suffix = 2;
    loop {
        let candidate = format!("{base}-{suffix}");
        if !ids.contains(&candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

/// Now, in unix seconds — the clock for `last_launched` stamps and the
/// "last launched … ago" display. Never panics on a weird clock.
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

//
// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("aoe3ml-mods-tests").join(format!(
            "{}-{}",
            std::process::id(),
            name
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn add_profile_creates_an_empty_but_configurable_profile() {
        let mut config = Config::first_run();
        add_profile(&mut config, "napoleonic-wars", "Napoleonic Wars").unwrap();

        let profile = &config.profiles["napoleonic-wars"];
        assert_eq!(profile.display_name, "Napoleonic Wars");
        assert_eq!(profile.last_launched, None);
        assert!(profile.game.executable.as_os_str().is_empty());
        assert!(profile.wine.prefix.as_os_str().is_empty());
        assert_eq!(profile.wine.binary, "auto");
        assert!(profile.wine.auto_create_prefix);
        assert_eq!(profile.wrappers, WrapperSettings::default());
        assert!(profile.environment.is_empty());
    }

    #[test]
    fn add_profile_rejects_missing_invalid_and_duplicate_ids() {
        let mut config = Config::first_run();

        assert_eq!(add_profile(&mut config, "", "x"), Err(ModsError::MissingId));
        assert_eq!(
            add_profile(&mut config, "Bad Id", "x"),
            Err(ModsError::InvalidId("Bad Id".to_owned()))
        );
        assert_eq!(
            add_profile(&mut config, "wol", "duplicate"),
            Err(ModsError::DuplicateId("wol".to_owned()))
        );
        assert_eq!(config.profiles.len(), 2, "nothing was inserted on error");
    }

    #[test]
    fn clone_profile_copies_every_entry_and_resets_last_launched() {
        let mut config = Config::first_run();
        let source = config.profiles.get_mut("wol").unwrap();
        source.game.executable = PathBuf::from("/games/aoe3-wol/age3y.exe");
        source.wine.prefix = PathBuf::from("~/.wine-aoe3");
        source
            .environment
            .insert("MANGOHUD_CONFIG".to_owned(), "cpu_temp".to_owned());
        source.last_launched = Some(1_735_000_000);

        let new_id = clone_profile(&mut config, "wol").unwrap();
        assert_eq!(new_id, "wol-copy");

        let copy = &config.profiles[&new_id];
        assert_eq!(copy.display_name, "Wars of Liberty (copy)");
        assert_eq!(
            copy.game.executable,
            PathBuf::from("/games/aoe3-wol/age3y.exe")
        );
        assert_eq!(copy.wine.prefix, PathBuf::from("~/.wine-aoe3"));
        assert_eq!(copy.environment["MANGOHUD_CONFIG"], "cpu_temp");
        assert_eq!(copy.last_launched, None, "the copy has not run yet");
        assert_eq!(config.profiles.len(), 3);

        // The clone is deep: editing it must not touch the source.
        let copy = config.profiles.get_mut(&new_id).unwrap();
        copy.environment
            .insert("MANGOHUD_CONFIG".to_owned(), "gpu_temp".to_owned());
        copy.game.executable = PathBuf::from("/other.exe");
        assert_eq!(
            config.profiles["wol"].environment["MANGOHUD_CONFIG"],
            "cpu_temp"
        );
        assert_eq!(
            config.profiles["wol"].game.executable,
            PathBuf::from("/games/aoe3-wol/age3y.exe")
        );
    }

    #[test]
    fn clone_profile_of_a_missing_id_is_an_error() {
        let mut config = Config::first_run();
        assert_eq!(
            clone_profile(&mut config, "ghost"),
            Err(ModsError::ProfileNotFound("ghost".to_owned()))
        );
    }

    #[test]
    fn clone_profile_appends_suffixes_until_the_id_is_free() {
        let mut config = Config::first_run();
        let first = clone_profile(&mut config, "wol").unwrap();
        assert_eq!(first, "wol-copy");

        add_profile(&mut config, "wol-copy-2", "squatting").unwrap();
        let second = clone_profile(&mut config, "wol").unwrap();
        assert_eq!(second, "wol-copy-3", "-copy and -copy-2 are taken");
    }

    #[test]
    fn remove_profile_never_touches_defaults_it_does_not_own() {
        let mut config = Config::first_run();
        config.default_profile = Some("aoe3-tad".to_owned());

        remove_profile(&mut config, "wol").unwrap();
        assert_eq!(config.profiles.len(), 1);
        assert_eq!(
            config.default_profile.as_deref(),
            Some("aoe3-tad"),
            "an unrelated default stays"
        );

        remove_profile(&mut config, "aoe3-tad").unwrap();
        assert_eq!(
            config.default_profile, None,
            "removing the default falls back to the first profile left"
        );
        assert_eq!(config.active_profile_id(), None, "no profiles left");
    }

    #[test]
    fn remove_profile_of_a_missing_id_is_an_error() {
        let mut config = Config::first_run();
        assert_eq!(
            remove_profile(&mut config, "ghost"),
            Err(ModsError::ProfileNotFound("ghost".to_owned()))
        );
    }

    #[test]
    fn probe_prefers_age3y_then_age3x_then_age3_case_insensitively() {
        let all = scratch("probe-all");
        for name in ["AGE3Y.EXE", "age3x.exe", "age3.exe"] {
            fs::write(all.join(name), "binary").unwrap();
        }
        assert_eq!(
            probe_game_executable(&all),
            Some(all.join("AGE3Y.EXE")),
            "mods ship a cloned age3y.exe — highest priority"
        );

        let older = scratch("probe-older");
        fs::write(older.join("Age3X.exe"), "binary").unwrap();
        assert_eq!(probe_game_executable(&older), Some(older.join("Age3X.exe")));

        let vanilla = scratch("probe-vanilla");
        fs::write(vanilla.join("age3.exe"), "binary").unwrap();
        assert_eq!(
            probe_game_executable(&vanilla),
            Some(vanilla.join("age3.exe"))
        );

        let none = scratch("probe-none");
        assert_eq!(probe_game_executable(&none), None);
        // A folder that does not exist at all is the same as "not found".
        assert_eq!(
            probe_game_executable(&scratch("probe-missing").join("nope")),
            None
        );

        // Sub-folders are not considered: the mod launcher exe sits at the
        // root of the mod folder.
        let nested = scratch("probe-nested");
        fs::create_dir_all(nested.join("bin")).unwrap();
        fs::write(nested.join("bin/age3y.exe"), "binary").unwrap();
        assert_eq!(probe_game_executable(&nested), None);
    }

    #[test]
    fn import_from_folder_prefills_the_probed_exe_and_proposes_a_prefix() {
        let folder = scratch("import-mod");
        fs::write(folder.join("age3y.exe"), "binary").unwrap();

        let mut config = Config::first_run();
        import_from_folder(&mut config, "napoleonic-wars", "Napoleonic Wars", &folder).unwrap();

        let profile = &config.profiles["napoleonic-wars"];
        assert_eq!(profile.game.executable, folder.join("age3y.exe"));
        assert_eq!(
            profile.wine.prefix,
            PathBuf::from("~/.wine-aoe3-napoleonic-wars")
        );
        assert!(
            profile.wine.auto_create_prefix,
            "the proposed prefix is fresh — auto-create builds it"
        );
    }

    #[test]
    fn import_from_folder_without_a_known_exe_leaves_paths_for_the_user() {
        let folder = scratch("import-empty");

        let mut config = Config::first_run();
        import_from_folder(&mut config, "napoleonic-wars", "Napoleonic Wars", &folder).unwrap();

        let profile = &config.profiles["napoleonic-wars"];
        assert!(profile.game.executable.as_os_str().is_empty());
        assert_eq!(
            profile.wine.prefix,
            PathBuf::from("~/.wine-aoe3-napoleonic-wars")
        );
    }

    #[test]
    fn import_from_folder_validates_the_id_like_add() {
        let folder = scratch("import-dup");
        let mut config = Config::first_run();
        assert_eq!(
            import_from_folder(&mut config, "wol", "dup", &folder),
            Err(ModsError::DuplicateId("wol".to_owned()))
        );
    }

    #[test]
    fn suggest_id_normalizes_names() {
        let none: Vec<String> = Vec::new();
        assert_eq!(suggest_id(&none, "Napoleonic Wars"), "napoleonic-wars");
        assert_eq!(
            suggest_id(&none, "  Wars  of  Liberty! "),
            "wars-of-liberty"
        );
        assert_eq!(
            suggest_id(&none, "Knights & Barbarians (2024)"),
            "knights-barbarians-2024"
        );
        assert_eq!(suggest_id(&none, "UPPER_case-42"), "upper-case-42");
        assert_eq!(suggest_id(&none, ""), "profile", "empty → generic base");
        assert_eq!(suggest_id(&none, "!!!"), "profile");
        // An id used as the desired name stays itself.
        assert_eq!(suggest_id(&none, "wol"), "wol");
    }

    #[test]
    fn suggest_id_appends_suffixes_when_taken() {
        assert_eq!(suggest_id(&["wol".to_owned()], "wol"), "wol-2");
        assert_eq!(
            suggest_id(&["wol".to_owned(), "wol-2".to_owned()], "wol"),
            "wol-3"
        );
        // The suffix chain starts at the *taken* state, not blindly at -2.
        assert_eq!(suggest_id(&["profile-3".to_owned()], ""), "profile");
    }

    #[test]
    fn propose_prefix_is_tilde_relative_and_id_scoped() {
        assert_eq!(propose_prefix("wol"), PathBuf::from("~/.wine-aoe3-wol"));
        assert_eq!(
            propose_prefix("napoleonic-wars"),
            PathBuf::from("~/.wine-aoe3-napoleonic-wars")
        );
    }

    #[test]
    fn validate_new_id_matches_the_dialog_rules() {
        assert_eq!(validate_new_id(&[], ""), Err(ModsError::MissingId));
        assert_eq!(
            validate_new_id(&[], "WOL"),
            Err(ModsError::InvalidId("WOL".to_owned()))
        );
        assert_eq!(
            validate_new_id(&["wol".to_owned()], "wol"),
            Err(ModsError::DuplicateId("wol".to_owned()))
        );
        assert!(validate_new_id(&["wol".to_owned()], "tad").is_ok());
    }

    #[test]
    fn now_unix_is_a_sane_recent_timestamp() {
        let now = now_unix();
        // 2024-01-01 .. 2100: not before the feature existed, not absurd.
        assert!(now >= 1_704_067_200, "now_unix={now}");
    }
}
