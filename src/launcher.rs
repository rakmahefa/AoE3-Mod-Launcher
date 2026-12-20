//! `LaunchPlan` — the exact command the launcher will run, built without
//! running anything.
//!
//! `build_plan` is a *pure* construction: it resolves the wrapper chain
//! (fixed order, per [docs/WINE-INTEGRATION.md](../docs/WINE-INTEGRATION.md)),
//! assembles the environment overlay with the documented precedence, and
//! picks the working directory. No PATH detection, no spawning — those arrive
//! with the launch engine (M4), which turns an `Ok(plan)` into a real child
//! process. The UI (M3) shows the plan as a dry-run preview.
//!
//! Wrapper chain order (fixed, not configurable):
//!
//! ```text
//! gamescope  →  gamemoderun  →  mangohud  →  wine
//! ```
//!
//! vkBasalt is **not** a command — it is activated with `ENABLE_VKBASALT=1`
//! in the environment. Environment precedence (later wins):
//!
//! 1. `WINEPREFIX` from the profile;
//! 2. wrapper variables (`ENABLE_VKBASALT=1`);
//! 3. **every user `environment` key — they always win**, including over
//!    `WINEPREFIX`.

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

use crate::config::Profile;
use crate::paths::expand_tilde;

/// The resolved command for one profile launch. `argv` is the full argument
/// vector — `argv[0]` is the outermost wrapper (or the wine binary when no
/// wrapper is enabled) and the game executable is the last-but-N element;
/// wrappers exec their tail, so a single `Command::new(argv[0]).args(rest)`
/// runs the whole chain (that is what M4 does).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// Profile the plan was built from.
    pub profile_id: String,
    /// Full argument vector; `argv[0]` = outermost program.
    pub argv: Vec<String>,
    /// Environment overlay applied on top of the launcher's own environment
    /// (the launcher never clears the inherited environment).
    pub env: BTreeMap<String, String>,
    /// Working directory for the child: the executable's parent dir (AoE3
    /// resolves game data relative to it).
    pub cwd: PathBuf,
    /// True when the prefix is missing and the profile allows
    /// `wineboot -i` auto-creation — M4 runs the init first, then the plan.
    pub init_prefix: bool,
}

impl LaunchPlan {
    /// One-line, shell-flavored rendering of the plan — what the dry-run
    /// preview shows and what M4 will actually execute. Display only: the
    /// real spawn uses exact `argv` (no shell, so no quoting is ever needed
    /// — paths with spaces run fine even though this line shows them raw).
    pub fn preview_command(&self) -> String {
        let mut line = String::from("cd ");
        line.push_str(&self.cwd.display().to_string());
        line.push_str(" &&");
        for (key, value) in &self.env {
            line.push(' ');
            line.push_str(key);
            line.push('=');
            line.push_str(value);
        }
        for arg in &self.argv {
            line.push(' ');
            line.push_str(arg);
        }
        line
    }
}

/// Why a plan could not be built. PATH-detection failures (missing wine,
/// missing wrapper) are *launch-time* errors that arrive with M4 — the
/// plan itself only fails on unconfigured required entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchPlanError {
    /// `game.executable` is empty — the profile was never configured.
    MissingExecutable,
    /// `wine.prefix` is empty — the profile was never configured.
    MissingPrefix,
}

impl fmt::Display for LaunchPlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchPlanError::MissingExecutable => {
                write!(
                    f,
                    "game executable is not set — configure the profile first"
                )
            }
            LaunchPlanError::MissingPrefix => {
                write!(f, "Wine prefix is not set — configure the profile first")
            }
        }
    }
}

impl std::error::Error for LaunchPlanError {}

/// Builds the launch plan for one profile. Pure: `~` expansion and a prefix
/// existence check are the only filesystem touches (both cheap); nothing is
/// executed.
pub fn build_plan(profile_id: &str, profile: &Profile) -> Result<LaunchPlan, LaunchPlanError> {
    let executable = expand_tilde(&profile.game.executable);
    if executable.as_os_str().is_empty() {
        return Err(LaunchPlanError::MissingExecutable);
    }
    let prefix = expand_tilde(&profile.wine.prefix);
    if prefix.as_os_str().is_empty() {
        return Err(LaunchPlanError::MissingPrefix);
    }

    // Wine binary. "auto" tries `wine64` first (M4 does the actual PATH
    // detection and falls back to `wine`); an explicit value is taken as
    // given, so custom builds (Wine-GE, Proton loader) work verbatim.
    let wine = match profile.wine.binary.as_str() {
        "auto" => "wine64".to_owned(),
        other => other.to_owned(),
    };

    // Wrapper chain — fixed order (see module docs). gamescope is outermost
    // and terminates its own args with `--`.
    let mut argv: Vec<String> = Vec::new();
    if profile.wrappers.gamescope {
        argv.push("gamescope".to_owned());
        for arg in profile.wrappers.gamescope_args.split_whitespace() {
            argv.push(arg.to_owned());
        }
        argv.push("--".to_owned());
    }
    if profile.wrappers.gamemode {
        argv.push("gamemoderun".to_owned());
    }
    if profile.wrappers.mangohud {
        argv.push("mangohud".to_owned());
    }
    argv.push(wine);
    argv.push(executable.display().to_string());
    argv.extend(profile.game.args.iter().cloned());

    // Environment overlay, later wins (see module docs).
    let mut env = BTreeMap::new();
    env.insert("WINEPREFIX".to_owned(), prefix.display().to_string());
    if profile.wrappers.vkbasalt {
        env.insert("ENABLE_VKBASALT".to_owned(), "1".to_owned());
    }
    for (key, value) in &profile.environment {
        env.insert(key.clone(), value.clone());
    }

    // Working directory: the executable's folder (fallback: current dir for
    // the pathological "exe is a bare file name" case).
    let cwd = executable
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    Ok(LaunchPlan {
        profile_id: profile_id.to_owned(),
        argv,
        env,
        cwd,
        init_prefix: !prefix.is_dir() && profile.wine.auto_create_prefix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{GameSettings, WineSettings, WrapperSettings};

    /// A fully-configured profile: every wrapper on, user env vars that
    /// override `WINEPREFIX`, typical AoE3 paths.
    fn full_profile() -> Profile {
        Profile {
            display_name: "Wars of Liberty".to_owned(),
            game: GameSettings {
                executable: "/games/aoe3-wol/age3y.exe".into(),
                args: vec!["-novsync".to_owned()],
            },
            wine: WineSettings {
                binary: "auto".to_owned(),
                prefix: "~/.wine-aoe3".into(),
                arch: crate::config::WineArch::Win64,
                auto_create_prefix: true,
            },
            wrappers: WrapperSettings {
                mangohud: true,
                gamemode: true,
                gamescope: true,
                gamescope_args: "-w 1920 -h 1080".to_owned(),
                vkbasalt: true,
            },
            environment: BTreeMap::from([
                // User vars win over everything, even WINEPREFIX:
                ("WINEPREFIX".to_owned(), "/custom/prefix".to_owned()),
                ("MANGOHUD_CONFIG".to_owned(), "cpu_temp".to_owned()),
            ]),
        }
    }

    #[test]
    fn chain_order_matches_the_documented_assembly() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert_eq!(
            plan.argv,
            [
                "gamescope",
                "-w",
                "1920",
                "-h",
                "1080",
                "--",
                "gamemoderun",
                "mangohud",
                "wine64",
                "/games/aoe3-wol/age3y.exe",
                "-novsync",
            ]
        );
    }

    #[test]
    fn no_wrappers_is_a_bare_wine_command() {
        let mut profile = full_profile();
        profile.wrappers = WrapperSettings::default();
        let plan = build_plan("wol", &profile).unwrap();
        assert_eq!(
            plan.argv,
            ["wine64", "/games/aoe3-wol/age3y.exe", "-novsync"]
        );
    }

    #[test]
    fn user_environment_overrides_wineprefix() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert_eq!(plan.env["WINEPREFIX"], "/custom/prefix");
        assert_eq!(plan.env["MANGOHUD_CONFIG"], "cpu_temp");
    }

    #[test]
    fn vkbasalt_is_environment_only() {
        let mut profile = full_profile();
        profile.environment.clear();
        let plan = build_plan("wol", &profile).unwrap();
        assert_eq!(plan.env["ENABLE_VKBASALT"], "1");
        assert!(
            !plan.argv.iter().any(|a| a.contains("vkbasalt")),
            "vkBasalt is not a command"
        );

        profile.wrappers.vkbasalt = false;
        let plan = build_plan("wol", &profile).unwrap();
        assert!(!plan.env.contains_key("ENABLE_VKBASALT"));
    }

    #[test]
    fn wineprefix_defaults_to_the_profile_prefix_when_not_overridden() {
        let mut profile = full_profile();
        profile.environment.remove("WINEPREFIX");
        let plan = build_plan("wol", &profile).unwrap();
        let home = crate::paths::expand_tilde(&profile.wine.prefix);
        assert_eq!(plan.env["WINEPREFIX"], home.display().to_string());
    }

    #[test]
    fn empty_required_entries_are_plan_errors() {
        let mut profile = full_profile();
        profile.game.executable = "".into();
        assert_eq!(
            build_plan("wol", &profile),
            Err(LaunchPlanError::MissingExecutable)
        );

        profile = full_profile();
        profile.wine.prefix = "".into();
        assert_eq!(
            build_plan("wol", &profile),
            Err(LaunchPlanError::MissingPrefix)
        );
    }

    #[test]
    fn auto_wine_resolves_to_wine64_in_the_preview() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert!(plan.argv.contains(&"wine64".to_owned()));

        let mut profile = full_profile();
        profile.wine.binary = "/opt/wine-ge/bin/wine".to_owned();
        let plan = build_plan("wol", &profile).unwrap();
        assert!(plan.argv.contains(&"/opt/wine-ge/bin/wine".to_owned()));
    }

    #[test]
    fn cwd_is_the_executable_parent_folder() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert_eq!(plan.cwd, PathBuf::from("/games/aoe3-wol"));
    }

    #[test]
    fn preview_command_starts_with_cd_and_carries_the_env() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        let line = plan.preview_command();
        assert!(line.starts_with("cd /games/aoe3-wol &&"));
        assert!(line.contains("WINEPREFIX=/custom/prefix"));
        assert!(line.contains("ENABLE_VKBASALT=1"));
        assert!(line.contains("gamescope -w 1920 -h 1080 -- gamemoderun mangohud"));
        assert!(line.ends_with("wine64 /games/aoe3-wol/age3y.exe -novsync"));
    }

    #[test]
    fn init_prefix_marks_missing_prefixes_when_auto_create_is_on() {
        let mut profile = full_profile();
        // A prefix path that will not exist on the test machine.
        profile.wine.prefix = "/definitely/not/a/prefix".into();
        profile.environment.clear();
        let plan = build_plan("wol", &profile).unwrap();
        assert!(plan.init_prefix, "missing prefix + auto_create → init");

        profile.wine.auto_create_prefix = false;
        let plan = build_plan("wol", &profile).unwrap();
        assert!(!plan.init_prefix);
    }
}
