# Architecture — Linux port (Rust + egui)

This document describes the architecture of the launcher that lives on the
`port-rust` branch. It is the authoritative design reference for the port; the
Windows launcher on `main` is a separate codebase (see `main`'s own
`docs/ARCHITECTURE.md`).

## Stack

| Layer | Choice |
| --- | --- |
| Language | Rust (edition 2021) |
| GUI | `eframe`/`egui` (immediate mode, winit + glow underneath) |
| Config | `serde` + `toml`, file at `$XDG_CONFIG_HOME/aoe3-mod-launcher/config.toml` |
| Process control | `std::process::Command`, `std::sync::mpsc`, threads for log capture |
| State / logs | `$XDG_STATE_HOME/aoe3-mod-launcher/` |

One binary crate, `aoe3-mod-launcher`. Dependencies are kept deliberately
minimal; anything that can be done with `std` is done with `std`.

## Module map

```
src/
├── main.rs        entry point: load config, run eframe
├── app.rs         LauncherApp: egui state, top-level layout, tabs
├── config.rs      Config + Profile + the four settings groups; load/save/validate
├── paths.rs       XDG directories (config, state, logs); first-run creation
├── wine.rs        wine binary discovery, prefix inspection, `wineboot -i` init
├── wrappers.rs    wrapper discovery (PATH lookup) + chain-order rules
├── launcher.rs    LaunchPlan: env assembly, command build, spawn, log pump, kill
├── mods.rs        profile management: add/edit/clone/remove/import-from-folder
└── ui/
    ├── mod.rs            shared widgets, styling
    ├── profile_view.rs   the four settings groups editor (exe, prefix, wrappers, env)
    └── launch_view.rs    launch button, status line, live output pane
```

Rules:

- **UI modules never spawn processes; `launcher.rs` never touches egui.**
  `ui/` builds widgets over plain structs and calls into `launcher::` /
  `mods::` services. This keeps the whole non-UI core testable headless
  (`cargo test`), which is how CI runs it.
- Errors are `thiserror`-style enums per module (a small hand-rolled `Error`
  type; no `anyhow` in library code), rendered as red text + the log pane in
  the UI, never as panics.

## The four configurable entries

The whole configuration is organized around the four settings the launcher
exists to expose — each **per profile** (a profile = a mod or the stock game):

1. **Executable** (`profile.game.executable`) — the Windows `.exe` to run
   (the mod's `age3y.exe` clone folder, or the stock game's exe). Optional
   launch arguments. Working directory defaults to the executable's folder.
2. **Wine prefix** (`profile.wine.*`) — `WINEPREFIX` path, wine binary
   (auto-detected or explicit), `WINEARCH`, and whether the launcher may
   create the prefix automatically with `wineboot -i`.
3. **Wrappers** (`profile.wrappers.*`) — independent toggles for MangoHud,
   GameMode, gamescope (with free-form args) and vkBasalt. Detection is by
   `PATH` lookup; missing wrappers are reported, never silently skipped.
4. **Environment variables** (`profile.environment.*`) — a free `KEY=VALUE`
   table injected into the game process.

The full schema, defaults and precedence rules are specified in
[CONFIGURATION.md](CONFIGURATION.md).

## Launch pipeline

`launcher::build_plan(profile, config) -> LaunchPlan` is a pure function:
given the profile it produces the exact command line, environment map and
working directory — without executing anything. `launcher::execute(plan)`
then runs it. Splitting the two is what makes the pipeline unit-testable
(fake `wine`/wrapper scripts) and lets the UI show an exact preview of what
will be run.

```
build_plan:
  1. resolve wine binary       (auto: `wine64` then `wine` on PATH, else explicit path; must exist)
  2. resolve prefix            (must exist, or auto_create → mark for `wineboot -i`)
  3. resolve wrappers          (each enabled wrapper must be found on PATH → else error)
  4. order the wrapper chain   gamescope -- gamemoderun -- mangohud -- wine
                               (vkBasalt is env-only: ENABLE_VKBASALT=1)
  5. assemble the environment  inherit → WINEPREFIX → wrapper vars → user vars (last wins)
  6. resolve cwd               (executable's parent dir)
  → LaunchPlan { program-chain, args, env, cwd, init_prefix_first: bool }
```

`execute`:

```
  1. if plan.init_prefix_first: run `WINEPREFIX=… WINEARCH=… wineboot -i` first
     (blocking, output streamed to the log pane)
  2. spawn the outermost wrapper with the assembled env
  3. pump stdout/stderr through a reader thread into an mpsc channel
  4. UI polls the channel each frame, appends to the log pane + state log file
  5. record exit status; expose a Kill button (child group kill via SIGTERM to
     the process group)
```

## Data flow

```
config.toml ──load──▶ Config ──egui edits──▶ Config (dirty) ──save──▶ config.toml
                          │
                          ▼ (Launch pressed)
                     LaunchPlan ──execute──▶ child process ──mpsc──▶ log pane
```

- Config is loaded at startup, autosaved on change (write-through, atomic
  rename) and human-editable; the launcher reloads it if the file changes on
  disk are newer than in-memory state.
- One profile is *active* in the UI at a time; launching always uses the
  active profile's plan.

## Testing strategy

| Layer | How |
| --- | --- |
| Config | round-trip (TOML→struct→TOML), defaults, validation errors, unknown-key tolerance |
| Wrappers | chain order, missing-binary errors, gamescope arg passing — with fixture `PATH` dirs containing fake executables |
| Launcher | env assembly precedence (user var beats wrapper var beats WINEPREFIX), full command build, spawn with fake wine script that dumps `env` and argv (integration test in `tests/`) |
| GUI | not unit-tested; smoke-run manually + screenshot (see [BUILDING.md](BUILDING.md)) |
| CI | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo build`, `cargo test` on every push to `port-rust` |

## Scope vs the Windows launcher

| Windows launcher feature | Linux port |
| --- | --- |
| Mod profiles, launching, mod-specific settings | **In scope** (the port's core) |
| Wine / prefix / wrapper / env-var management | **In scope** — Linux-specific, no Windows equivalent |
| Install / update pipeline (`UpdateInfo.xml`, `.tar.xz`, CRC32 patches) | Out of initial scope; later milestone |
| Multiplayer (Discord auth, lobby backend, Radmin assistant) | Out of initial scope |
| ELO / tournaments / replays / achievements | Out of initial scope |
| Translations (en/es) | Later milestone; egui + fluent-rs is the intended path |
| Self-update | Later milestone (GitHub Releases + SHA-256 verified download) |
| Notifications, news, Workshop catalog | Later milestone |

The port is additive: profiles registered on Linux live in their own
`config.toml` and do not read the Windows `launcher-config.json`. The stock
game stays *detect-only*, exactly as on Windows: the launcher locates and
runs it, never installs/updates/uninstalls it.

## Porting notes

- The Windows app is retained XAML; egui is immediate mode. Screens are
  reimplemented, not translated — keep the launcher's *information
  architecture* (profiles → settings → launch) and drop platform chrome.
- Never claim a fix that was not built and tested; the CI on this branch is
  the build of record for every milestone (see [MILESTONES.md](../MILESTONES.md)).
