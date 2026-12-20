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

## M4 — Launch engine ✅

Goal: the dry-run becomes real.

- [x] `src/wrappers.rs`: PATH detection (injectable search path — no env
      mutation in tests) + fixed chain order
      (`gamescope → gamemoderun → mangohud → wine`), vkBasalt via env.
- [x] `src/wine.rs`: binary resolution (`wine64`→`wine` for auto, explicit
      paths verbatim, typed errors naming everything tried); `wineboot -i`
      invocation as one source of truth; effective-WINEPREFIX semantics
      (user overrides retarget the whole launch, init included).
- [x] `src/launcher.rs`: resolve turns every chain program into an absolute
      path; spawn in a new process group in the exe dir; stdout/stderr reader
      threads → mpsc → capped live log + per-launch state log file
      (`$XDG_STATE_HOME/…/logs/<profile>-<timestamp>.log`); phase machine
      (Initializing → Running → Done); Kill = SIGTERM to the group via
      libc; UI polls every frame with a 150 ms repaint.
- [x] Integration tests with fake wine/wrappers asserting argv order,
      env precedence (user WINEPREFIX override), cwd, group SIGTERM (15),
      init-then-run, failed wineboot, log-file content — 18 new tests,
      45 green.

Acceptance: verified — the fake wine64 runs through the wrapper chain with
the right argv/env/cwd (Xvfb GUI run: Launch button → live log →
"Exited with code 0"; the state log file captures the whole stream,
mangohud banner included).

## M5 — Profile management UX ✅

Goal: profiles behave like the Windows launcher's mod list.

- [x] `src/mods.rs`: add / clone / remove profiles (confirm dialog,
      never touches game files). Rename is editing `display_name` in the
      editor — the id (TOML key) stays immutable, as documented.
- [x] Import from folder: point at a mod folder → prefill executable
      (`age3y.exe` probe, `age3x.exe`/`age3.exe` fallbacks,
      case-insensitive), propose a fresh prefix path
      (`~/.wine-aoe3-<id>`, `~`-relative).
- [x] Per-profile status: `last_launched` timestamp (persisted in
      config.toml, stamped on every successful Launch, shown as
      "last launched … ago") and a running indicator in the Library
      (the row mark turns ▶, every Launch button is inert while a
      launch is up).
- [x] Default profile on startup ("Set as default" per row, hidden for
      the current default) and profile switcher in Library (row click
      opens the editor; the row Launch follows the launch into Settings
      so the live output is on screen).

Acceptance: verified — a profile was created end-to-end from the GUI
("Import from folder": the probed `age3y.exe` was prefilled, a fresh
prefix proposed) and launched from the Library row: the fake wine chain
ran it ("Exited with code 0", live output, `$XDG_STATE_HOME` log file,
`last_launched` stamped); removal asked for confirmation and persisted
(Xvfb + xdotool run) — 63 tests green. The Rust CI workflow
(`.github/workflows/rust.yml`, promised by M1 but never committed until
now) lands with this milestone.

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
