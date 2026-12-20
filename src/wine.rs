//! Wine binary resolution and prefix lifecycle.
//!
//! Resolution follows [docs/CONFIGURATION.md](../docs/CONFIGURATION.md):
//! `"auto"` picks `wine64` then `wine` from `PATH`; an explicit value is a
//! command name or an absolute path (custom builds, Wine-GE, …). A missing
//! binary is a typed error naming everything that was tried — a player must
//! never wonder *what* was not found.
//!
//! Prefixes: the launcher creates a missing prefix with `wineboot -i` when
//! the profile allows it, and **never** deletes or downgrades one
//! (`wineboot -u` is not implemented, on purpose — user-data safety).

use std::ffi::OsStr;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::config::WineSettings;
use crate::paths::expand_tilde;
use crate::wrappers::{find_command, is_executable_file};

/// Typed failure of the wine resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WineError {
    /// None of the candidate commands exists as an executable.
    NotFound { tried: Vec<String> },
    /// The explicit binary path exists but is not executable.
    NotExecutable { path: PathBuf },
}

impl fmt::Display for WineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WineError::NotFound { tried } => {
                write!(f, "Wine binary not found (tried: {})", tried.join(", "))
            }
            WineError::NotExecutable { path } => {
                write!(f, "Wine binary is not executable: {}", path.display())
            }
        }
    }
}

impl std::error::Error for WineError {}

/// Resolves the wine binary for one profile.
///
/// `"auto"` tries `wine64` then `wine`; an explicit value containing a path
/// separator is checked directly; a bare name is looked up in `PATH`
/// (`path` = `None` uses the process `PATH`; tests pass a fixture dir).
/// Returns the **absolute** path so the launch does not depend on the
/// child's `PATH`.
pub fn resolve_wine(wine: &WineSettings, path: Option<&OsStr>) -> Result<PathBuf, WineError> {
    if wine.binary != "auto" {
        let explicit_path = wine.binary.contains(std::path::MAIN_SEPARATOR) || wine.binary == ".";
        if explicit_path {
            let expanded = expand_tilde(Path::new(&wine.binary));
            if !expanded.exists() {
                return Err(WineError::NotFound {
                    tried: vec![expanded.display().to_string()],
                });
            }
            if !is_executable_file(&expanded) {
                return Err(WineError::NotExecutable { path: expanded });
            }
            return Ok(expanded);
        }
        return match find_command(&wine.binary, path) {
            Some(hit) => Ok(hit),
            None => Err(WineError::NotFound {
                tried: vec![wine.binary.clone()],
            }),
        };
    }

    // "auto": wine64 first, then wine — a modern single-binary Wine ships
    // both names; either works.
    for name in ["wine64", "wine"] {
        if let Some(hit) = find_command(name, path) {
            return Ok(hit);
        }
    }
    Err(WineError::NotFound {
        tried: vec!["wine64".to_owned(), "wine".to_owned()],
    })
}

/// The `wineboot` companion of a resolved wine binary: the sibling
/// `wineboot` next to a custom build (Wine-GE layout), else `wineboot`
/// from `PATH`.
pub fn resolve_wineboot(wine_path: &Path, path: Option<&OsStr>) -> Option<PathBuf> {
    let sibling = wine_path.with_file_name("wineboot");
    if is_executable_file(&sibling) {
        return Some(sibling);
    }
    find_command("wineboot", path)
}

/// The `wineboot -i` invocation that creates a prefix: argv + env overlay
/// (`WINEPREFIX` + `WINEARCH`, per docs/WINE-INTEGRATION.md). One source of
/// truth for the docs, the engine and the tests; the caller
/// ([`crate::launcher`]) decides how it runs and streams it.
pub fn prefix_init_invocation(
    wineboot_path: &Path,
    wine: &WineSettings,
    prefix: &Path,
) -> (
    Vec<std::ffi::OsString>,
    std::collections::BTreeMap<String, String>,
) {
    (
        vec![
            wineboot_path.as_os_str().to_owned(),
            std::ffi::OsString::from("-i"),
        ],
        std::collections::BTreeMap::from([
            ("WINEPREFIX".to_owned(), prefix.display().to_string()),
            ("WINEARCH".to_owned(), wine.arch.as_env().to_owned()),
        ]),
    )
}

// `GAMEMODERUN_COMMAND` ("gamemoderun", not "gamemode") lives in
// `wrappers.rs` — a classic trap worth restating here: the toggle is called
// gamemode, the command the launch runs is `gamemoderun`.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::WineArch;
    use std::os::unix::fs::PermissionsExt;

    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("aoe3ml-wine-tests").join(format!(
            "{}-{}",
            std::process::id(),
            name
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_exec(path: &Path, content: &str) {
        std::fs::write(path, content).unwrap();
        let mut perms = std::fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(path, perms).unwrap();
    }

    fn wine_settings(binary: &str) -> WineSettings {
        WineSettings {
            binary: binary.to_owned(),
            prefix: "/tmp/irrelevant-prefix".into(),
            arch: WineArch::Win64,
            auto_create_prefix: true,
        }
    }

    #[test]
    fn auto_prefers_wine64_then_wine() {
        let dir = fixture("auto-order");
        make_exec(&dir.join("wine"), "#!/bin/sh\nexit 0\n");
        let path: &OsStr = dir.as_os_str();

        // Only `wine` present → wine.
        let resolved = resolve_wine(&wine_settings("auto"), Some(path)).unwrap();
        assert_eq!(resolved, dir.join("wine"));

        // Both present → wine64 wins.
        make_exec(&dir.join("wine64"), "#!/bin/sh\nexit 0\n");
        let resolved = resolve_wine(&wine_settings("auto"), Some(path)).unwrap();
        assert_eq!(resolved, dir.join("wine64"));
    }

    #[test]
    fn auto_with_nothing_found_names_everything_tried() {
        let err =
            resolve_wine(&wine_settings("auto"), Some(OsStr::new("/nonexistent"))).unwrap_err();
        assert_eq!(
            err,
            WineError::NotFound {
                tried: vec!["wine64".to_owned(), "wine".to_owned()],
            }
        );
        assert!(err.to_string().contains("wine64"));
        assert!(err.to_string().contains("wine"));
    }

    #[test]
    fn explicit_absolute_path_is_used_verbatim() {
        let dir = fixture("explicit");
        let custom = dir.join("wine-ge");
        make_exec(&custom, "#!/bin/sh\nexit 0\n");

        let settings = wine_settings(custom.to_str().unwrap());
        let resolved = resolve_wine(&settings, Some(OsStr::new("/nonexistent"))).unwrap();
        assert_eq!(resolved, custom);
    }

    #[test]
    fn explicit_missing_path_and_non_executable_are_typed_errors() {
        let settings = wine_settings("/nowhere/wine-ge");
        assert_eq!(
            resolve_wine(&settings, None),
            Err(WineError::NotFound {
                tried: vec!["/nowhere/wine-ge".to_owned()],
            })
        );

        let dir = fixture("notexec");
        let plain = dir.join("wine-plain");
        std::fs::write(&plain, "data").unwrap(); // no +x
        let settings = wine_settings(plain.to_str().unwrap());
        assert!(matches!(
            resolve_wine(&settings, None),
            Err(WineError::NotExecutable { .. })
        ));
    }

    #[test]
    fn wineboot_resolves_as_sibling_then_path() {
        let dir = fixture("wineboot");
        let wine_bin = dir.join("wine64");
        make_exec(&wine_bin, "#!/bin/sh\nexit 0\n");

        // No sibling, not on the provided PATH → None.
        assert_eq!(
            resolve_wineboot(&wine_bin, Some(OsStr::new("/nonexistent"))),
            None
        );

        // Sibling wins.
        make_exec(&dir.join("wineboot"), "#!/bin/sh\nexit 0\n");
        assert_eq!(
            resolve_wineboot(&wine_bin, Some(OsStr::new("/nonexistent"))),
            Some(dir.join("wineboot"))
        );
    }

    #[test]
    fn prefix_init_invocation_carries_prefix_and_arch() {
        let dir = fixture("initcmd");
        let wineboot = dir.join("wineboot");
        let wine = wine_settings("auto");
        let prefix = dir.join("prefixes").join("wol");
        let (argv, env) = prefix_init_invocation(&wineboot, &wine, &prefix);
        assert_eq!(argv, vec![wineboot.into_os_string(), "-i".into()]);
        assert_eq!(env["WINEPREFIX"], prefix.display().to_string());
        assert_eq!(env["WINEARCH"], "win64");
    }
}
