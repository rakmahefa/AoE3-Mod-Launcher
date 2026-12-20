# AoE3 Mod Launcher — Linux port (`port-rust` branch)

A native **Linux** launcher for *Age of Empires III* total-conversion mods,
written in **Rust** with **egui/eframe**, running the Windows game and its mods
through **Wine**.

This branch is a from-scratch port of the Windows WPF launcher that lives on
`main`. It reuses the same *mod-as-a-profile* philosophy but is a separate
codebase: no .NET, no WPF, no Windows-only assumptions. This branch
follows [MILESTONES.md](MILESTONES.md) milestone by milestone.

**Status: in active development.** See [MILESTONES.md](MILESTONES.md) for what is
done and what is next.

---

## What the Linux launcher does

The port focuses on the core job of a mod launcher on Linux:

- **Mod profiles** — each mod (Wars of Liberty, Improvement Mod, stock AoE3…)
  is a profile with its own settings, switchable on the fly.
- **Game launching through Wine** — per-profile executable, per-profile
  `WINEPREFIX`, optional prefix auto-creation (`wineboot -i`), `wine`/`wine64`
  auto-detection.
- **Gaming wrappers** — first-class toggles for **MangoHud**, **GameMode**,
  **gamescope** and **vkBasalt**, plus DXVK-friendly environment handling.
- **Environment variables** — a per-profile `KEY=VALUE` table injected into the
  game process, applied last so it always wins.
- **Live launch feedback** — wrapper/wine/game output streamed into the launcher,
  with a kill switch.

Explicitly out of scope for the first milestones (they stay on `main`): the
install/update pipeline (`UpdateInfo.xml`, `.tar.xz` patches), the multiplayer
tab, tournaments/ELO, translations, self-update. See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#scope-vs-the-windows-launcher).

## Quick start (developers)

Requires a Rust toolchain (see [docs/BUILDING.md](docs/BUILDING.md) for the
full list of system dependencies) and Wine installed to actually launch a game.

```bash
cargo run            # build & open the launcher
cargo test           # unit + integration tests (headless)
cargo clippy         # lint
```

The launcher stores its configuration in
`~/.config/aoe3-mod-launcher/config.toml` — the schema is documented in
[docs/CONFIGURATION.md](docs/CONFIGURATION.md).

## Documentation

- **[MILESTONES.md](MILESTONES.md)** — the plan this branch is executed against,
  with acceptance criteria per milestone.
- **[docs/DECISION-RUST-EGUI.md](docs/DECISION-RUST-EGUI.md)** — why Rust +
  egui was chosen over SDL3 + Dear ImGui for the port.
- **[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)** — modules, launch pipeline,
  data model, testing strategy.
- **[docs/CONFIGURATION.md](docs/CONFIGURATION.md)** — `config.toml` schema:
  executable, Wine prefix, wrappers, environment variables.
- **[docs/WINE-INTEGRATION.md](docs/WINE-INTEGRATION.md)** — how Wine prefixes,
  wrappers (MangoHud / GameMode / gamescope / vkBasalt / DXVK) and env vars are
  assembled into the final command.
- **[docs/BUILDING.md](docs/BUILDING.md)** — toolchain, system packages, build,
  test, release and CI.

## License

Apache License 2.0, same as the Windows launcher — see [`LICENSE`](LICENSE).
*Age of Empires III* is a trademark of Microsoft Corporation; this project is
an unofficial community launcher and is not affiliated with Microsoft or the
mod teams (see [`DISCLAIMER.md`](DISCLAIMER.md) once carried over).
