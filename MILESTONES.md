# MILESTONES — Linux port roadmap (`port-rust`)

This file is the working plan of the port. Work proceeds top-down; **each
milestone lands as exactly one DCO-signed commit** on `port-rust` (message
prefixed `M<n>:`), pushed after its acceptance criteria are met. Status is
kept current in this file — the milestone commit itself checks its box.

A milestone is **not done** until: `cargo fmt --check`, `cargo clippy -D
warnings`, `cargo build` and `cargo test` pass locally *and* CI is green on
the pushed commit.

---

## M0 — Branch bootstrap: docs & plan ✅

- [x] Branch `port-rust` created.
- [x] Decision record: [docs/DECISION-RUST-EGUI.md](docs/DECISION-RUST-EGUI.md).
- [x] Architecture: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
- [x] Config schema: [docs/CONFIGURATION.md](docs/CONFIGURATION.md).
- [x] Build guide: [docs/BUILDING.md](docs/BUILDING.md).
- [x] Wine/wrappers spec: [docs/WINE-INTEGRATION.md](docs/WINE-INTEGRATION.md).
- [x] Port-specific CLAUDE.md.
- [x] This file.

## M1 — Project scaffold ✅

Goal: a runnable eframe shell under Cargo, with CI.

- [x] `Cargo.toml` (binary `aoe3-mod-launcher`, edition 2021, rust-version
      pinned). `Cargo.lock` is intentionally **not** committed during the
      API-driven milestone phase — see docs/BUILDING.md for the one-command
      restore when the maintainer takes over.
- [x] `src/main.rs` + `src/app.rs`: window opens with the launcher title,
      placeholder layout with the future tabs.
- [x] Rust `.gitignore`.
- [x] `.github/workflows/rust.yml`: fmt + clippy + build + test on pushes to
      `port-rust` and PRs.
- [x] CI green on the pushed commit.

Acceptance: `cargo run` opens the window on a Linux desktop; `cargo test`
passes (even if trivial); CI green.

## M2 — Configuration engine ✅

Goal: the four entries, as data, fully working.

- [x] `src/config.rs`: `Config`, `Profile`, `GameSettings`, `WineSettings`,
      `WrapperSettings`, env table — serde structs per
      [docs/CONFIGURATION.md](docs/CONFIGURATION.md).
- [x] `src/paths.rs`: XDG config/state/log dirs, first-run creation, atomic
      save (temp + rename).
- [x] Validation (required executable/prefix, profile-id rules) with typed
      errors — collect-all `validate()` with `Severity` levels.
- [x] Default first-run file with `aoe3-tad` + `wol` example profiles.
- [x] Unit tests: round-trip, defaults, validation, reload on external change
      (17 tests, all green).
- [x] Reload-on-external-change wired into the app (stat per repaint, no
      per-frame fs checks beyond the stat).

Acceptance: config persists, survives restart, validates; all tests green.

## M3 — Launcher GUI ✅

Goal: the four entries, editable in egui.

- [x] `src/app.rs`: tab bar — Library (profiles, click-to-edit) / Settings /
      About.
- [x] `src/ui/profile_view.rs`: the four sections as documented —
      executable (+ args), wine prefix (+ binary/arch/auto-create),
      wrappers (4 toggles + gamescope args), env table (add/edit/remove rows).
- [x] Live validation feedback (per-section colored issues; red/yellow
      profile markers in the Library).
- [x] Save/dirty state indicator; write-through save on change
      (`save_and_refresh`), save failures surface as the sticky config error.
- [x] `src/launcher.rs` + `src/ui/launch_view.rs`: big Launch button +
      **dry-run LaunchPlan preview** (exact command, live) — execution comes
      in M4.
- [x] Editor scrollable (four sections exceed the window on small
      screens) — caught by the Xvfb visual check.

Acceptance: verified end-to-end — clicking a field, typing and pressing
Enter round-trips into `config.toml` (Xvfb + xdotool run); the dry-run
preview matches docs/WINE-INTEGRATION assembly (chain order, env
precedence) — 27 tests green.

## M4 — Launch engine 🚧 (in progress)

Goal: the dry-run becomes real.

- [ ] `src/wrappers.rs`: PATH detection + fixed chain order
      (`gamescope → gamemoderun → mangohud → wine`), vkBasalt via env.
- [ ] `src/wine.rs`: binary resolution (`wine64`→`wine`/explicit), prefix
      inspection, `wineboot -i` auto-creation (blocking, streamed).
- [ ] `src/launcher.rs`: env assembly per precedence; spawn in exe dir;
      stdout/stderr reader thread → mpsc → live log pane + state log file;
      exit status; Kill (SIGTERM group).
- [ ] Integration tests with fake `wine`/wrapper scripts asserting argv,
      env precedence and working directory.

Acceptance: a real prefix can be created and a dummy `.exe` (e.g. a
`cmd /c echo` stub) launched with wrappers in the configured order; tests
green.

## M5 — Profile management UX

Goal: profiles behave like the Windows launcher's mod list.

- [ ] `src/mods.rs`: add / rename (display name) / clone / remove profiles
      (confirm dialog, never touches game files).
- [ ] Import from folder: point at a mod folder → prefill executable
      (`age3y.exe` probe), propose a fresh prefix path.
- [ ] Per-profile status: last launched timestamp, running indicator.
- [ ] Default profile on startup; profile switcher in Library.

Acceptance: a new profile can be created end-to-end from the GUI and
launched.

## M6 — Packaging & first release

Goal: something a player downloads.

- [ ] Release profile: `cargo build --release` + `strip`; binary size noted.
- [ ] `dist/aoe3-mod-launcher.desktop`, icon (reuse launcher icon), tarball
      layout documented.
- [ ] README quick start for end users (download → run).
- [ ] Docs pass: MILESTONES/README updated; `M6` closes the initial plan.
- [ ] Optional (stretch): AppImage recipe notes.

Acceptance: a tarball containing the binary + `.desktop` + icon builds
reproducibly from a clean checkout.

---

## Later (backlog, out of the initial plan)

Install/update pipeline for mods (`.tar.xz` + `UpdateInfo.xml`), multiplayer
stack (Discord auth, lobbies, Radmin assistant), translations (fluent-rs),
self-update (GitHub Releases + SHA-256 verified download), notification feed,
Workshop catalog. The backlog stays here so the initial milestones stay
small and shippable.
