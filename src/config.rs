//! The launcher configuration: the four entries, as data.
//!
//! Everything the launcher exists to expose lives in one TOML file:
//!
//! 1. **the executable** (`Profile::game`) — which Windows `.exe` to run;
//! 2. **the Wine prefix** (`Profile::wine`) — `WINEPREFIX`, wine binary, arch;
//! 3. **the wrappers** (`Profile::wrappers`) — MangoHud / GameMode /
//!    gamescope / vkBasalt toggles;
//! 4. **the environment variables** (`Profile::environment`) — free
//!    `KEY=VALUE` table, injected last so it always wins.
//!
//! One profile = one mod (or the stock game). The schema implemented here is
//! documented in `docs/CONFIGURATION.md`; this module is its reference
//! implementation. The file is autosaved atomically and reloaded when it
//! changes on disk (see [`LoadedConfig`]).

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde::{Deserialize, Serialize};

use crate::paths;

// ---------------------------------------------------------------------------
// Data model
// ---------------------------------------------------------------------------

/// Root of `config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Config {
    /// Profile opened at startup. `None`/unknown → first profile (sorted).
    pub default_profile: Option<String>,
    /// UI-level knobs (not per-profile).
    pub ui: UiSettings,
    /// Profile id → profile. The id is the stable key (`[a-z0-9_-]+`).
    pub profiles: BTreeMap<String, Profile>,
}

/// `[ui]` — window-level settings. Manual `Default`: `log_lines` is 2000,
/// not the derived 0 (documented default).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// Max lines kept in the live output pane (older lines are dropped).
    pub log_lines: usize,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self { log_lines: 2000 }
    }
}

/// One mod (or the stock game) and its four entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// Human-friendly name shown in the UI. Empty → the UI shows the id.
    /// Renaming (M5) changes only this, never the id/key.
    #[serde(default)]
    pub display_name: String,
    /// Launcher-managed bookkeeping (M5): unix seconds of the last
    /// successful Launch of this profile. `None`/absent = never launched;
    /// written by the launch flow, never meant for hand editing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_launched: Option<u64>,
    /// Entry 1 — the executable.
    pub game: GameSettings,
    /// Entry 2 — the Wine prefix.
    pub wine: WineSettings,
    /// Entry 3 — the wrappers.
    #[serde(default)]
    pub wrappers: WrapperSettings,
    /// Entry 4 — environment variables injected into the game process,
    /// applied last (they win over everything, including `WINEPREFIX`).
    #[serde(default)]
    pub environment: BTreeMap<String, String>,
}

/// `[profiles.<id>.game]` — the executable entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSettings {
    /// Windows `.exe` run through Wine. Unix path, absolute or `~`-relative.
    /// Empty = profile not configured yet (validation error at launch).
    pub executable: PathBuf,
    /// Extra CLI arguments passed to the game, verbatim.
    #[serde(default)]
    pub args: Vec<String>,
}

/// `[profiles.<id>.wine]` — the Wine prefix entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WineSettings {
    /// `"auto"` (pick `wine64` then `wine` from `PATH`), or a command name /
    /// absolute path (custom builds, Wine-GE, …).
    #[serde(default = "default_wine_binary")]
    pub binary: String,
    /// `WINEPREFIX` for this profile. One prefix per profile is the
    /// recommended setup. Empty = not configured yet.
    pub prefix: PathBuf,
    /// `WINEARCH` used only when the prefix is created (`wineboot -i`).
    #[serde(default)]
    pub arch: WineArch,
    /// Whether the launcher may run `wineboot -i` when the prefix is
    /// missing. If false, a missing prefix is a launch error.
    #[serde(default = "default_true")]
    pub auto_create_prefix: bool,
}

fn default_wine_binary() -> String {
    "auto".to_owned()
}

fn default_true() -> bool {
    true
}

/// Wine architecture, written lowercase in TOML as documented.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum WineArch {
    #[default]
    Win64,
    Win32,
}

impl WineArch {
    /// Value exported as `WINEARCH` when creating a prefix.
    pub fn as_env(self) -> &'static str {
        match self {
            WineArch::Win64 => "win64",
            WineArch::Win32 => "win32",
        }
    }
}

impl fmt::Display for WineArch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_env())
    }
}

/// `[profiles.<id>.wrappers]` — the wrappers entry.
///
/// All toggles default to off; detection is a `PATH` lookup at plan time
/// (M4) and an enabled-but-missing wrapper is a launch error, never a
/// silent skip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WrapperSettings {
    /// Wrap with the `mangohud` command.
    pub mangohud: bool,
    /// Wrap with `gamemoderun` (needs the GameMode daemon).
    pub gamemode: bool,
    /// Wrap with `gamescope <gamescope_args> --` (outermost wrapper).
    pub gamescope: bool,
    /// Free-form arguments passed verbatim after `gamescope`.
    pub gamescope_args: String,
    /// vkBasalt post-processing — applied as `ENABLE_VKBASALT=1`, not a
    /// command.
    pub vkbasalt: bool,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Typed failure of the configuration engine (no panics, no anyhow).
#[derive(Debug)]
pub enum ConfigError {
    /// Reading or writing the file (including "not found" — callers decide
    /// whether that means first run).
    Io(std::io::Error),
    /// The TOML did not parse / did not match the schema.
    Parse(toml::de::Error),
    /// The config could not be serialized back to TOML (should never happen:
    /// the model only produces serializable values).
    Serialize(toml::ser::Error),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Io(e) => write!(f, "config I/O error: {e}"),
            ConfigError::Parse(e) => write!(f, "config parse error: {e}"),
            ConfigError::Serialize(e) => write!(f, "config serialize error: {e}"),
        }
    }
}

impl std::error::Error for ConfigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ConfigError::Io(e) => Some(e),
            ConfigError::Parse(e) => Some(e),
            ConfigError::Serialize(e) => Some(e),
        }
    }
}

impl From<std::io::Error> for ConfigError {
    fn from(e: std::io::Error) -> Self {
        ConfigError::Io(e)
    }
}

impl From<toml::de::Error> for ConfigError {
    fn from(e: toml::de::Error) -> Self {
        ConfigError::Parse(e)
    }
}

impl From<toml::ser::Error> for ConfigError {
    fn from(e: toml::ser::Error) -> Self {
        ConfigError::Serialize(e)
    }
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

/// How serious a [`ValidationIssue`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Blocks launching the profile (missing required entry).
    Error,
    /// Shown (yellow) but does not block (e.g. path not found yet).
    Warning,
}

/// One problem found by [`Config::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    /// Profile id the issue belongs to; `None` = config-level.
    pub profile: Option<String>,
    /// What is wrong.
    pub kind: ValidationKind,
}

impl ValidationIssue {
    pub fn severity(&self) -> Severity {
        self.kind.severity()
    }

    /// Errors block the launch of the profile they belong to.
    pub fn is_blocking(&self) -> bool {
        self.severity() == Severity::Error
    }
}

/// The catalog of config problems the launcher can describe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationKind {
    /// `game.executable` is empty — profile was never configured.
    MissingExecutable,
    /// `wine.prefix` is empty — profile was never configured.
    MissingPrefix,
    /// `game.executable` is set but no file exists there (after `~`
    /// expansion).
    ExecutableNotFound { path: PathBuf },
    /// `wine.prefix` is set but no directory exists there (after `~`
    /// expansion). Not an error: prefix creation (M4) can fix this when
    /// `auto_create_prefix` is on.
    PrefixNotFound { path: PathBuf },
    /// The profile id (TOML key) is not `[a-z0-9_-]+`.
    InvalidProfileId { id: String },
    /// `default_profile` points at a profile that does not exist.
    UnknownDefaultProfile { id: String },
}

impl ValidationKind {
    fn severity(&self) -> Severity {
        match self {
            ValidationKind::MissingExecutable
            | ValidationKind::MissingPrefix
            | ValidationKind::InvalidProfileId { .. } => Severity::Error,
            ValidationKind::ExecutableNotFound { .. }
            | ValidationKind::PrefixNotFound { .. }
            | ValidationKind::UnknownDefaultProfile { .. } => Severity::Warning,
        }
    }
}

impl fmt::Display for ValidationIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ValidationKind::MissingExecutable => write!(
                f,
                "game executable is not set{}",
                with_profile(&self.profile)
            ),
            ValidationKind::MissingPrefix => {
                write!(f, "Wine prefix is not set{}", with_profile(&self.profile))
            }
            ValidationKind::ExecutableNotFound { path } => write!(
                f,
                "executable not found: {}{}",
                path.display(),
                with_profile(&self.profile)
            ),
            ValidationKind::PrefixNotFound { path } => write!(
                f,
                "Wine prefix not found: {}{}",
                path.display(),
                with_profile(&self.profile)
            ),
            ValidationKind::InvalidProfileId { id } => {
                write!(f, "invalid profile id '{id}' (allowed: a-z 0-9 _ -)")
            }
            ValidationKind::UnknownDefaultProfile { id } => {
                write!(f, "default_profile '{id}' does not exist")
            }
        }
    }
}

fn with_profile(profile: &Option<String>) -> String {
    match profile {
        Some(id) => format!(" (profile '{id}')"),
        None => String::new(),
    }
}

/// Profile ids are `[a-z0-9_-]+` (documented rule; also used by M5 when
/// creating/renaming profiles).
pub fn is_valid_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
}
//
// ---------------------------------------------------------------------------
// Load / save / reload
// ---------------------------------------------------------------------------

/// A config plus the disk mtime it was read at — the anchor for
/// reload-on-external-change.
#[derive(Debug, Clone)]
pub struct LoadedConfig {
    pub config: Config,
    /// mtime of the file when loaded. `UNIX_EPOCH` if the platform could not
    /// report one (then staleness checks conservatively answer false).
    pub mtime: SystemTime,
}

impl LoadedConfig {
    /// True when the file on disk is newer than what we loaded — the caller
    /// should reload. Any I/O failure also answers false (never crash the UI
    /// over a stat).
    pub fn is_stale(&self, path: &Path) -> bool {
        match fs::metadata(path).and_then(|m| m.modified()) {
            Ok(mtime) => mtime > self.mtime,
            Err(_) => false,
        }
    }
}

impl Config {
    /// The file written on first run: two example profiles with empty
    /// paths for the user to fill — same philosophy as the Windows
    /// launcher's first run (nothing is auto-detected behind the user's
    /// back).
    pub fn first_run() -> Self {
        let stock = Profile {
            display_name: "Age of Empires III: The Asian Dynasties".to_owned(),
            last_launched: None,
            game: GameSettings {
                executable: PathBuf::new(),
                args: Vec::new(),
            },
            wine: WineSettings {
                binary: default_wine_binary(),
                prefix: PathBuf::new(),
                arch: WineArch::Win64,
                auto_create_prefix: true,
            },
            wrappers: WrapperSettings::default(),
            environment: BTreeMap::new(),
        };
        let wol = Profile {
            display_name: "Wars of Liberty".to_owned(),
            last_launched: None,
            game: GameSettings {
                executable: PathBuf::new(),
                args: Vec::new(),
            },
            wine: WineSettings {
                binary: default_wine_binary(),
                prefix: PathBuf::new(),
                arch: WineArch::Win64,
                auto_create_prefix: true,
            },
            wrappers: WrapperSettings::default(),
            environment: BTreeMap::new(),
        };

        let mut profiles = BTreeMap::new();
        profiles.insert("aoe3-tad".to_owned(), stock);
        profiles.insert("wol".to_owned(), wol);

        Self {
            default_profile: Some("wol".to_owned()),
            ui: UiSettings::default(),
            profiles,
        }
    }

    /// Parses a config from TOML text.
    pub fn from_toml_str(text: &str) -> Result<Self, ConfigError> {
        Ok(toml::from_str(text)?)
    }

    /// Serializes back to TOML, stable key order (struct order + sorted
    /// maps), pretty layout — the file is regenerated, so hand-added
    /// comments do not survive a launcher save (documented tradeoff).
    pub fn to_toml_pretty(&self) -> Result<String, ConfigError> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Reads and parses the file, remembering its mtime for staleness
    /// checks.
    pub fn load(path: &Path) -> Result<LoadedConfig, ConfigError> {
        let text = fs::read_to_string(path)?;
        let config = Self::from_toml_str(&text)?;
        let mtime = fs::metadata(path)
            .and_then(|m| m.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        Ok(LoadedConfig { config, mtime })
    }

    /// Saves the config atomically (temp file + rename, see
    /// [`paths::atomic_write`]).
    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        let text = self.to_toml_pretty()?;
        paths::atomic_write(path, &text)?;
        Ok(())
    }

    /// The profile the UI opens at startup: `default_profile` when it
    /// exists, else the first profile id (sorted), else nothing.
    pub fn active_profile_id(&self) -> Option<String> {
        if let Some(default) = &self.default_profile {
            if self.profiles.contains_key(default) {
                return Some(default.clone());
            }
        }
        self.profiles.keys().next().cloned()
    }

    /// Collects *all* problems (never stops at the first) so the UI can
    /// show them together. Pure function of the config + the filesystem
    /// state of the configured paths.
    pub fn validate(&self) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();

        if let Some(default) = &self.default_profile {
            if !self.profiles.contains_key(default) {
                issues.push(ValidationIssue {
                    profile: None,
                    kind: ValidationKind::UnknownDefaultProfile {
                        id: default.clone(),
                    },
                });
            }
        }

        for (id, profile) in &self.profiles {
            if !is_valid_profile_id(id) {
                issues.push(ValidationIssue {
                    profile: Some(id.clone()),
                    kind: ValidationKind::InvalidProfileId { id: id.clone() },
                });
            }
            if profile.game.executable.as_os_str().is_empty() {
                issues.push(ValidationIssue {
                    profile: Some(id.clone()),
                    kind: ValidationKind::MissingExecutable,
                });
            } else {
                let exe = paths::expand_tilde(&profile.game.executable);
                if !exe.is_file() {
                    issues.push(ValidationIssue {
                        profile: Some(id.clone()),
                        kind: ValidationKind::ExecutableNotFound { path: exe },
                    });
                }
            }
            if profile.wine.prefix.as_os_str().is_empty() {
                issues.push(ValidationIssue {
                    profile: Some(id.clone()),
                    kind: ValidationKind::MissingPrefix,
                });
            } else {
                let prefix = paths::expand_tilde(&profile.wine.prefix);
                if !prefix.is_dir() {
                    issues.push(ValidationIssue {
                        profile: Some(id.clone()),
                        kind: ValidationKind::PrefixNotFound { path: prefix },
                    });
                }
            }
        }

        issues
    }
}

//
// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Wine settings with an empty prefix — mirrors "not configured yet".
    impl WineSettings {
        fn default_with_empty_prefix() -> Self {
            Self {
                binary: default_wine_binary(),
                prefix: PathBuf::new(),
                arch: WineArch::Win64,
                auto_create_prefix: true,
            }
        }
    }

    /// Unique scratch dir per test (no external test crates needed).
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("aoe3ml-config-tests")
            .join(format!("{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn configured_profile() -> Profile {
        Profile {
            display_name: "Wars of Liberty".to_owned(),
            last_launched: None,
            game: GameSettings {
                executable: PathBuf::from("/games/aoe3-wol/age3y.exe"),
                args: vec!["-novsync".to_owned()],
            },
            wine: WineSettings {
                binary: "auto".to_owned(),
                prefix: PathBuf::from("~/.wine-aoe3"),
                arch: WineArch::Win64,
                auto_create_prefix: true,
            },
            wrappers: WrapperSettings {
                mangohud: true,
                gamemode: true,
                gamescope: false,
                gamescope_args: "-w 1920 -h 1080".to_owned(),
                vkbasalt: false,
            },
            environment: BTreeMap::from([
                ("MANGOHUD_CONFIG".to_owned(), "cpu_temp".to_owned()),
                ("__GL_SHADER_DISK_CACHE".to_owned(), "1".to_owned()),
            ]),
        }
    }

    #[test]
    fn first_run_registers_both_documented_profiles() {
        let config = Config::first_run();
        assert_eq!(config.default_profile.as_deref(), Some("wol"));
        assert!(config.profiles.contains_key("aoe3-tad"));
        assert!(config.profiles.contains_key("wol"));
        assert_eq!(config.profiles.len(), 2);
        // Example profiles are empty by design: the user fills the paths.
        for profile in config.profiles.values() {
            assert!(profile.game.executable.as_os_str().is_empty());
            assert!(profile.wine.prefix.as_os_str().is_empty());
        }
    }

    #[test]
    fn round_trip_preserves_everything() {
        let original = Config {
            default_profile: Some("wol".to_owned()),
            ui: UiSettings { log_lines: 500 },
            profiles: BTreeMap::from([("wol".to_owned(), configured_profile())]),
        };
        let text = original.to_toml_pretty().unwrap();
        let parsed = Config::from_toml_str(&text).unwrap();
        assert_eq!(original, parsed);
    }

    #[test]
    fn minimal_toml_gets_documented_defaults() {
        // The strict minimum a hand-written profile needs: display_name is
        // optional, executable + prefix are required *keys* (may be empty).
        let text = r#"
[profiles.wol.game]
executable = "/games/age3y.exe"

[profiles.wol.wine]
prefix = "/prefixes/wol"
"#;
        let config = Config::from_toml_str(text).unwrap();
        let profile = &config.profiles["wol"];
        assert_eq!(profile.display_name, "");
        assert_eq!(profile.last_launched, None);
        assert_eq!(profile.wine.binary, "auto");
        assert_eq!(profile.wine.arch, WineArch::Win64);
        assert!(profile.wine.auto_create_prefix);
        assert_eq!(
            profile.wrappers,
            WrapperSettings {
                mangohud: false,
                gamemode: false,
                gamescope: false,
                gamescope_args: String::new(),
                vkbasalt: false,
            }
        );
        assert!(profile.environment.is_empty());
        assert!(profile.game.args.is_empty());
        assert_eq!(config.ui.log_lines, 2000);
    }

    #[test]
    fn empty_toml_loads_with_defaults() {
        let config = Config::from_toml_str("").unwrap();
        assert_eq!(config, Config::default());
    }

    #[test]
    fn unknown_and_invalid_types_are_parse_errors() {
        assert!(Config::from_toml_str("[profiles.wol.game]\nexecutable = 42\n").is_err());
        assert!(Config::from_toml_str("nonsense").is_err());
    }

    #[test]
    fn validation_errors_on_empty_required_paths() {
        let config = Config::first_run();
        let issues = config.validate();
        // First-run profiles have empty paths: exactly one Error per entry,
        // per profile (no filesystem warnings on empty paths).
        let blocking: Vec<_> = issues.iter().filter(|i| i.is_blocking()).collect();
        assert_eq!(blocking.len(), 4); // 2 profiles × (executable + prefix)
        for issue in &blocking {
            assert_eq!(issue.severity(), Severity::Error);
        }
        // UnknownDefaultProfile is not among them (wol exists).
        assert!(!issues
            .iter()
            .any(|i| matches!(i.kind, ValidationKind::UnknownDefaultProfile { .. })));
    }

    #[test]
    fn validation_warns_on_missing_paths() {
        let config = Config {
            profiles: BTreeMap::from([
                (
                    "wol".to_owned(),
                    Profile {
                        game: GameSettings {
                            executable: PathBuf::from("/definitely/not/here.exe"),
                            args: Vec::new(),
                        },
                        wine: WineSettings {
                            binary: "auto".to_owned(),
                            prefix: PathBuf::from("/definitely/not/a/prefix"),
                            ..WineSettings::default_with_empty_prefix()
                        },
                        ..configured_profile()
                    },
                ),
                (
                    "aoe3-tad".to_owned(),
                    Profile {
                        game: GameSettings {
                            executable: PathBuf::from("/definitely/not/here.exe"),
                            args: Vec::new(),
                        },
                        wine: WineSettings::default_with_empty_prefix(),
                        ..configured_profile()
                    },
                ),
            ]),
            default_profile: Some("ghost".to_owned()),
            ui: UiSettings::default(),
        };
        let issues = config.validate();
        // Missing paths on disk → Warnings, never blocking.
        assert!(issues.iter().any(
            |i| matches!(&i.kind, ValidationKind::ExecutableNotFound { path }
                if path == &PathBuf::from("/definitely/not/here.exe"))
        ));
        assert!(issues.iter().any(
            |i| matches!(&i.kind, ValidationKind::PrefixNotFound { path }
                if path == &PathBuf::from("/definitely/not/a/prefix"))
        ));
        assert!(issues.iter().any(
            |i| matches!(&i.kind, ValidationKind::UnknownDefaultProfile { id } if id == "ghost")
        ));
    }

    #[test]
    fn validation_rejects_bad_profile_ids() {
        let config = Config {
            profiles: BTreeMap::from([(
                "Bad Id!".to_owned(),
                Profile {
                    game: GameSettings {
                        executable: PathBuf::from("/x/y.exe"),
                        args: Vec::new(),
                    },
                    wine: WineSettings {
                        prefix: PathBuf::from("/p"),
                        ..WineSettings::default_with_empty_prefix()
                    },
                    ..configured_profile()
                },
            )]),
            ..Config::default()
        };
        let issues = config.validate();
        assert!(issues.iter().any(|i| matches!(
            &i.kind,
            ValidationKind::InvalidProfileId { id } if id == "Bad Id!"
        )));
    }

    #[test]
    fn active_profile_prefers_default_then_first_sorted() {
        let mut config = Config::first_run();
        assert_eq!(config.active_profile_id().as_deref(), Some("wol"));

        config.default_profile = Some("missing".to_owned());
        // BTreeMap order → "aoe3-tad" sorts before "wol".
        assert_eq!(config.active_profile_id().as_deref(), Some("aoe3-tad"));

        config.profiles.clear();
        assert_eq!(config.active_profile_id(), None);
    }

    #[test]
    fn save_then_load_round_trips_on_disk() {
        let dir = scratch("round-trip");
        let path = dir.join("config.toml");

        let original = Config {
            default_profile: Some("wol".to_owned()),
            ui: UiSettings { log_lines: 300 },
            profiles: BTreeMap::from([("wol".to_owned(), configured_profile())]),
        };
        original.save(&path).unwrap();

        let loaded = Config::load(&path).unwrap();
        assert_eq!(loaded.config, original);
    }

    #[test]
    fn loaded_config_detects_external_change() {
        let dir = scratch("stale");
        let path = dir.join("config.toml");

        Config::first_run().save(&path).unwrap();
        let loaded = Config::load(&path).unwrap();
        assert!(!loaded.is_stale(&path), "freshly loaded file is not stale");

        // External edit (hand edit in an editor) after our load.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let edited = Config {
            default_profile: Some("aoe3-tad".to_owned()),
            ..Config::first_run()
        };
        edited.save(&path).unwrap();

        assert!(loaded.is_stale(&path), "rewritten file is stale");
        let reloaded = Config::load(&path).unwrap();
        assert!(!reloaded.is_stale(&path));
        assert_eq!(reloaded.config.default_profile.as_deref(), Some("aoe3-tad"));
    }

    #[test]
    fn last_launched_round_trips_and_stays_absent_when_none() {
        // `None` → the key is not written at all: files written before M5
        // (and first-run examples) stay byte-identical.
        let text = Config::first_run().to_toml_pretty().unwrap();
        assert!(!text.contains("last_launched"));

        // `Some(unix seconds)` survives a save → parse round-trip.
        let mut config = Config::default();
        let mut profile = configured_profile();
        profile.last_launched = Some(1_735_000_000);
        config.profiles.insert("wol".to_owned(), profile);
        let text = config.to_toml_pretty().unwrap();
        assert!(text.contains("last_launched = 1735000000"));
        assert_eq!(
            Config::from_toml_str(&text).unwrap().profiles["wol"].last_launched,
            Some(1_735_000_000)
        );
    }

    #[test]
    fn toml_output_is_pretty_and_sorted() {
        let text = Config::first_run().to_toml_pretty().unwrap();
        assert!(text.contains("[profiles.aoe3-tad.game]"));
        assert!(text.contains("[profiles.wol.game]"));
        assert!(text.contains("log_lines = 2000"));
        assert!(text.contains("binary = \"auto\""));
        assert!(text.contains("arch = \"win64\""));
    }
}
