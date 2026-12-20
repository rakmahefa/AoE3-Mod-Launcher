# CLAUDE.md — `port-rust` branch

Guidance for AI coding agents working on the **Linux port**. This file
replaces the Windows-side CLAUDE.md on this branch; everything here applies
to this branch only. `main` keeps its own rules.

## Git synchronization requires explicit permission

Same rules as `main` (they are repo-wide):

- Never run `git pull` without explicit user permission; the maintainer
  handles synchronization in GitHub Desktop.
- Never commit or push without explicit user request. Every commit requires
  **DCO sign-off**: `Signed-off-by: Gorgorito12 <jeisonso1997@gmail.com>` in
  the message body (`git commit -s` locally, or the sign-off line included in
  API commits).

## What this is

A native Linux launcher for *Age of Empires III* total-conversion mods:
**Rust + egui/eframe**, game runs through **Wine** with per-profile
`WINEPREFIX`, gaming wrappers (MangoHud, GameMode, gamescope, vkBasalt) and
a per-profile environment-variable table. One binary crate
(`aoe3-mod-launcher`); no .NET, no Windows code. The plan and status live in
[MILESTONES.md](MILESTONES.md) — work milestone by milestone, one
DCO-signed commit per milestone, push after the milestone's acceptance
criteria pass.

## Done means

| Change | Done when |
| --- | --- |
| Docs only | The doc matches what the code will do; cross-links resolve |
| Logic | `cargo build`, `cargo test`, `cargo clippy --all-targets -- -D warnings` all pass, and a new test pins the behavior |
| GUI | The launcher was actually run (`cargo run`) or `xvfb-run -a cargo run`, and the change was looked at |
| About to commit | `cargo fmt --all` ran once, on the final code |

Never claim a build/test you did not run. CI (`.github/workflows/rust.yml`)
is the build of record for every milestone.

## Conventions

- **No panics in non-test code**: typed `Error` enums per module, surfaced
  in the UI/log pane.
- **UI never spawns processes; `launcher.rs` never touches egui.** The whole
  non-UI core must stay `cargo test`-able headless.
- **LaunchPlan is pure** — build the command without running it; unit tests
  build plans against fixture `PATH`s (fake `wine`/wrapper scripts in
  `tests/fixtures/`).
- Wrappers chain in a fixed order: `gamescope → gamemoderun → mangohud →
  wine`; vkBasalt is env-only (`ENABLE_VKBASALT=1`); user env vars are
  applied last and always win ([docs/WINE-INTEGRATION.md](docs/WINE-INTEGRATION.md)).
- **User-data safety** (repo-wide rule, still applies): the launcher never
  deletes a prefix, a game folder or user data. Uninstall remains a manual,
  user-owned action; the stock game stays detect-only.
- Every user-facing string is a `const` in `src/ui/strings.rs` (English for
  now) — no inline literals scattered through widgets; localization is a
  later milestone.
- Dependencies are minimized: prefer `std` when `std` suffices. Adding a
  crate needs a comment in `Cargo.toml` saying why.
- Rust style: idiomatic, clippy-clean, `rustfmt`-formatted. Doc-comments
  explain *why*, not *what*.

## Milestone workflow

1. Read [MILESTONES.md](MILESTONES.md) for the current milestone's acceptance
   criteria and [docs/](docs/) for the relevant spec.
2. Implement → build → test → fmt → clippy, all green locally.
3. Commit (DCO-signed) with message `M<n>: <what landed>`, push, wait for CI.
4. Update this branch's MILESTONES.md checkboxes in the same commit.
