//! Wrapper discovery — `PATH` lookup with an injectable search path.
//!
//! The plan builder (M3) only writes wrapper *names* into the plan; the
//! resolve step (M4) turns every enabled wrapper into an absolute path
//! **before** anything runs, because an enabled-but-missing wrapper must be
//! a launch error with the exact name — never a silent skip
//! ([docs/WINE-INTEGRATION.md](../docs/WINE-INTEGRATION.md)).
//!
//! `find_command` takes an optional `PATH` value instead of reading the
//! environment directly: production passes `None` (use the process `PATH`),
//! tests pass a fixture directory — no env mutation, no test races.

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The command each toggle wraps with, per [docs/WINE-INTEGRATION.md]
/// (gamemode's runner is `gamemoderun`, not `gamemode`).
pub const MANGOHUD_COMMAND: &str = "mangohud";
pub const GAMEMODERUN_COMMAND: &str = "gamemoderun";
pub const GAMESCOPE_COMMAND: &str = "gamescope";

/// Looks `name` up in `path` (`None` = the process `PATH`), returning the
/// absolute path of the first executable file found. A `name` containing a
/// path separator is checked directly (and made absolute against the cwd
/// when needed) — `PATH` is not consulted, matching shell rules.
///
/// "Executable" = exists as a file with any execute bit set (`x` for owner,
/// group *or* others) — the user will run the launcher as themselves, but a
/// group/others-only execute bit is still a runnable command for them.
pub fn find_command(name: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    let looks_like_path = name.contains(std::path::MAIN_SEPARATOR)
        || name == "."
        || name.starts_with("./")
        || name.starts_with("../");
    if looks_like_path {
        // A path, not a bare command: check it directly.
        let candidate = Path::new(name);
        return is_executable_file(candidate).then(|| {
            if candidate.is_absolute() {
                candidate.to_path_buf()
            } else {
                std::env::current_dir().unwrap_or_default().join(candidate)
            }
        });
    }

    let path_value = match path {
        Some(p) => p.to_os_string(),
        None => std::env::var_os("PATH")?,
    };
    for dir in std::env::split_paths(&path_value) {
        if dir.as_os_str().is_empty() {
            continue;
        }
        let hit = dir.join(name);
        if is_executable_file(&hit) {
            return Some(hit);
        }
    }
    None
}

/// True when `path` is a regular file with at least one execute bit.
pub fn is_executable_file(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(meta) => meta.is_file() && (meta.permissions().mode() & 0o111) != 0,
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a scratch bin dir containing executable (and non-executable)
    /// fake commands, and returns the `PATH` value to use.
    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("aoe3ml-wrappers-tests")
            .join(format!("{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mangohud = dir.join(MANGOHUD_COMMAND);
        std::fs::write(&mangohud, "#!/bin/sh\nexit 0\n").unwrap();
        set_executable(&mangohud);

        let not_exec = dir.join("plainfile");
        std::fs::write(&not_exec, "#!/bin/sh\nexit 0\n").unwrap(); // no +x

        dir
    }

    fn set_executable(path: &Path) {
        let mut perms = std::fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(path, perms).unwrap();
    }

    #[test]
    fn finds_enabled_wrappers_by_exact_name() {
        let dir = fixture("find");
        let path: &OsStr = dir.as_os_str();

        let mangohud = find_command(MANGOHUD_COMMAND, Some(path)).unwrap();
        assert_eq!(mangohud, dir.join(MANGOHUD_COMMAND));

        let gamemoderun = find_command(GAMEMODERUN_COMMAND, Some(path));
        assert_eq!(gamemoderun, None, "gamemoderun not in fixture dir");
    }

    #[test]
    fn plain_files_without_execute_bit_are_not_commands() {
        let dir = fixture("plain");
        let path: &OsStr = dir.as_os_str();
        assert_eq!(find_command("plainfile", Some(path)), None);
    }

    #[test]
    fn explicit_paths_are_checked_directly_not_via_path() {
        let dir = fixture("explicit");
        let exe = dir.join(MANGOHUD_COMMAND);
        let exe_str = exe.to_str().unwrap().to_owned();

        // An absolute path is found even when the provided PATH cannot
        // contain it.
        let found = find_command(&exe_str, Some(OsStr::new("/nonexistent"))).unwrap();
        assert_eq!(found, exe);

        // A relative path is checked against the cwd, never via PATH —
        // and a non-existent one is simply not found.
        assert_eq!(find_command("./definitely/not/here", None), None);
        assert_eq!(find_command("definitely/not/here", None), None);
    }

    #[test]
    fn bare_names_go_through_path_only() {
        // A bare name that happens to exist as a file in the cwd is NOT
        // picked up unless it is on the provided PATH.
        let dir = fixture("bare");
        assert_eq!(
            find_command("mangohud", Some(OsStr::new("/nonexistent"))),
            None
        );
        assert!(find_command("mangohud", Some(dir.as_os_str())).is_some());
    }
}
