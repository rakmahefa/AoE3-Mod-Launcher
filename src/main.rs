//! AoE3 Mod Launcher — Linux port (`port-rust` branch).
//!
//! Entry point: bootstrap the configuration (first run creates it), then
//! open the eframe/egui window. Everything user-configurable (executable,
//! Wine prefix, wrappers, environment variables) is edited in the GUI (M3)
//! on top of the engine built in M2 — see [MILESTONES.md](../MILESTONES.md).

mod app;
mod config;
mod launcher;
mod mods;
mod paths;
mod ui;
mod wine;
mod wrappers;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1060.0, 720.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };

    // First-run bootstrap: make sure our XDG dirs exist. Failure is not
    // fatal — the launcher still runs without persistence, and says so.
    if let Err(e) = paths::ensure_dirs() {
        eprintln!("warning: could not create config/log directories: {e}");
    }

    let (config_path, loaded, error) = load_or_bootstrap();
    if let Some(err) = &error {
        eprintln!("warning: {err}");
    }

    eframe::run_native(
        ui::strings::APP_TITLE,
        options,
        Box::new(move |_cc| Ok(Box::new(app::LauncherApp::new(config_path, loaded, error)))),
    )
}

/// Loads `config.toml`, or bootstraps it from [`config::Config::first_run`]
/// when the file does not exist yet. Never panics: a broken/missing config
/// starts the launcher with the error reported in the UI (and on stderr —
/// diagnostic logs stay English).
fn load_or_bootstrap() -> (
    Option<PathBuf>,
    Option<config::LoadedConfig>,
    Option<String>,
) {
    let Some(path) = paths::config_file() else {
        return (
            None,
            None,
            Some("no config directory on this platform".to_owned()),
        );
    };

    match config::Config::load(&path) {
        Ok(loaded) => (Some(path), Some(loaded), None),
        Err(config::ConfigError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => {
            // First launch: write the documented example file, then load it
            // back so the app state is identical in both cases.
            match config::Config::first_run().save(&path) {
                Ok(()) => match config::Config::load(&path) {
                    Ok(loaded) => (Some(path), Some(loaded), None),
                    Err(e) => (Some(path), None, Some(e.to_string())),
                },
                Err(e) => (Some(path), None, Some(e.to_string())),
            }
        }
        Err(e) => (Some(path), None, Some(e.to_string())),
    }
}
