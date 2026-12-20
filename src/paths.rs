//! XDG directory layout, atomic file writes and `~` expansion.
//!
//! The launcher stores:
//!
//! - its configuration at `$XDG_CONFIG_HOME/aoe3-mod-launcher/config.toml`
//! - per-launch logs under `$XDG_STATE_HOME/aoe3-mod-launcher/logs/`
//!
//! Config saves are **atomic**: write to a temp file in the same directory,
//! then rename over the target — a crash mid-write can never destroy an
//! existing config (the docs guarantee this; `docs/CONFIGURATION.md`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Single place (and spelling) for the app's directory name under XDG roots.
const APP_DIR: &str = "aoe3-mod-launcher";

/// `$XDG_CONFIG_HOME/aoe3-mod-launcher` (None when the platform has no
/// convention — never happens on Linux, which is this port's target).
pub fn config_dir() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join(APP_DIR))
}

/// Full path of `config.toml`, if the config directory is known.
pub fn config_file() -> Option<PathBuf> {
    config_dir().map(|d| d.join("config.toml"))
}

/// `$XDG_STATE_HOME/aoe3-mod-launcher`.
pub fn state_dir() -> Option<PathBuf> {
    dirs::state_dir().map(|d| d.join(APP_DIR))
}

/// `$XDG_STATE_HOME/aoe3-mod-launcher/logs` — per-launch log files (M4).
pub fn logs_dir() -> Option<PathBuf> {
    state_dir().map(|d| d.join("logs"))
}

/// Creates the config and logs directories when missing (first run).
/// Idempotent; safe to call at every startup.
pub fn ensure_dirs() -> io::Result<()> {
    if let Some(dir) = config_dir() {
        fs::create_dir_all(dir)?;
    }
    if let Some(dir) = logs_dir() {
        fs::create_dir_all(dir)?;
    }
    Ok(())
}

/// Atomically replaces `path` with `contents`.
///
/// The temp file lives in the *same directory* so the rename cannot cross a
/// filesystem boundary (rename across devices fails; same-dir never does).
pub fn atomic_write(path: &Path, contents: &str) -> io::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let tmp = parent.join(format!(".{file_name}.new"));
    fs::write(&tmp, contents)?;
    fs::rename(&tmp, path)
}

/// Expands a leading `~` (alone or `~/…`) to the user's home directory.
///
/// Paths without a leading `~` are returned unchanged. This is applied to
/// every user-provided path (`game.executable`, `wine.prefix`) before use —
/// the config schema documents `~`-relative paths as legal input.
pub fn expand_tilde(path: &Path) -> PathBuf {
    let Some(s) = path.to_str() else {
        return path.to_path_buf();
    };
    if s == "~" {
        return dirs::home_dir().unwrap_or_default();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unique scratch dir per test (no external test crates needed).
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("aoe3ml-paths-tests")
            .join(format!("{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn atomic_write_creates_and_replaces() {
        let dir = scratch("atomic");
        let file = dir.join("config.toml");

        atomic_write(&file, "first").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "first");

        atomic_write(&file, "second").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "second");

        // The temp file must not linger after the rename.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name())
            .collect();
        assert_eq!(leftovers.len(), 1, "only the final file remains");
    }

    #[test]
    fn atomic_write_creates_missing_parent_dirs() {
        let dir = scratch("parents");
        let file = dir.join("deeply/nested/config.toml");
        atomic_write(&file, "data").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "data");
    }

    #[test]
    fn expand_tilde_leaves_plain_paths_alone() {
        assert_eq!(
            expand_tilde(Path::new("/abs/path")),
            PathBuf::from("/abs/path")
        );
        assert_eq!(
            expand_tilde(Path::new("relative/path")),
            PathBuf::from("relative/path")
        );
        // `~foo` is NOT a home expansion (it is just a weird file name).
        assert_eq!(expand_tilde(Path::new("~foo")), PathBuf::from("~foo"));
    }

    #[test]
    fn expand_tilde_expands_home() {
        let Some(home) = dirs::home_dir() else {
            return; // environment without a home: skip
        };
        assert_eq!(expand_tilde(Path::new("~")), home);
        assert_eq!(
            expand_tilde(Path::new("~/Games/aoe3")),
            home.join("Games/aoe3")
        );
    }

    #[test]
    fn xdg_dirs_are_app_scoped() {
        if let Some(cfg) = config_dir() {
            assert!(cfg.ends_with(APP_DIR));
        }
        if let Some(state) = logs_dir() {
            assert!(state.starts_with(state_dir().unwrap()));
            assert!(state.ends_with("logs"));
        }
    }
}
