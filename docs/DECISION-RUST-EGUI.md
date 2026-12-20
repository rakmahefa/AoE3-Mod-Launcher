# Decision: Rust + egui over SDL3 + Dear ImGui for the Linux port

- **Status:** accepted
- **Date:** 2026-12-20
- **Branch:** `port-rust`
- **Deciders:** maintainer (rakmahefa)

## Context

The Windows launcher (`main`) is WPF/.NET 8 and cannot be reused on Linux. The
Linux port needs a GUI toolkit that can host a mod launcher: profile lists,
settings forms, log panes, launch buttons. Two candidates were investigated:

- **Option A — SDL3 + Dear ImGui (C/C++):** SDL3 as the platform layer
  (window, events, GPU), Dear ImGui for immediate-mode UI, everything
  manually glued in C or C++.
- **Option B — 100% Rust + egui:** `eframe`/`egui` (which wraps winit + glow),
  one language, one build tool, Cargo dependencies.

The launcher's hard requirements, in priority order:

1. Spawn the game through **Wine** with a custom **WINEPREFIX**.
2. Chain **gaming wrappers** (MangoHud, GameMode, gamescope, vkBasalt, DXVK).
3. Inject **environment variables** into the child process, with the user's
   variables always winning.
4. Ship as a simple, self-contained binary a player can download and run.
5. Stay maintainable by a single maintainer alongside a large C# codebase.

## Comparison

| Criterion | SDL3 + Dear ImGui (C/C++) | Rust + egui (`eframe`) |
| --- | --- | --- |
| UI library maturity | ImGui: extremely mature (industry standard for tools). SDL3: stable API only since Jan 2025; SDL_gpu still settling | egui: mature and actively developed, widely used for tool UIs; immediate mode like ImGui |
| Platform layer | SDL3 (windowing, input) must be wired to ImGui manually | `eframe` does it: winit + glow + clipboard + DPI handled out of the box |
| Language / safety | Manual memory management; a launcher that spawns processes, captures pipes and manipulates env is exactly where C/C++ bugs hurt | Memory + thread safety enforced by the compiler |
| Process spawning & env | `CreateProcess`/`posix_spawn`/`execve` hand-rolled, per-platform #ifdefs | `std::process::Command` with `.envs()`, typed errors, no FFI |
| Capturing game/wine logs | Pipes + threads in C/C++ | `mpsc` channels, `BufReader` on stdout/stderr — a dozen safe lines |
| Build tooling & deps | CMake/Meson, vendored sources or submodules, pkg-config, per-distro quirks | Cargo: one manifest, lockfile, crates.io, reproducible |
| Binary distribution | glibc versioning pain, must bundle .so files | Single static-ish binary (~10–20 MB), `cargo build --release` anywhere |
| CI | Toolchain matrix setup is heavier | `dtolnay/rust-toolchain` + four cargo commands |
| FFI | SDL3 is C (fine), ImGui is C++ → C bindings or C++ build mixing | None — pure Rust |
| Text input & layout | ImGui text input is basic; needs care | egui widgets are complete for forms/tables/logs |
| Redraw behaviour | ImGui redraws only on input if you wire it | egui has on-demand repaint built in since 0.29 |
| Learning curve for a WPF dev | New language + new memory model + new build system | New language, but familiar managed-language feel, patterns close to C# |
| Long-term maintenance | Two build systems in one repo eventually (C# on main, C/C++ here) | One modern toolchain; rust-analyzer/IDE support first-class |

## Analysis

- **The differentiator is not the widget set.** Both ImGui and egui render a
  launcher UI perfectly well; launchers are simple forms plus a log pane. The
  differentiator is everything *around* the widgets: spawning Wine with a
  clean environment, streaming child-process output, staying crash-free.
  That is where `std::process` + channels + the borrow checker pay off
  immediately, and where SDL3+ImGui requires glue code with zero UI value.
- **SDL3 is very new.** Its stable API shipped in January 2025; bug-fix and
  platform-driver churn is still high compared to SDL2, and the launcher would
  have depended on that moving base (plus manual Dear ImGui backend wiring).
  eframe carries that platform burden upstream instead.
- **Distribution matters for a game launcher.** Players download a binary and
  double-click it. Rust produces a single binary with no runtime deps; C/C++
  produces an ELF that can break on another distro's glibc unless bundled.
- **One more language vs one less.** The repo already has a big C# codebase on
  `main`. A C/C++ port adds two more build systems (CMake + MSVC on Windows
  side if ever unified). A Rust port adds exactly one, with the smallest
  ongoing maintenance cost of the options reviewed.

## Risks of the chosen option, and mitigations

- **egui is immediate mode** (like ImGui — no XAML-style retained UI).
  Mitigation: the UI state lives in plain structs; the Windows launcher's
  layout is reimplemented, not translated.
- **Accessibility** is weaker than native toolkits. Acceptable for a launcher;
  reconsider if it ever blocks someone.
- **Ecosystem churn:** egui releases breaking versions regularly. Mitigation:
  Cargo.lock pins the exact version; upgrades are deliberate, one-line edits.

## Consequences

- The port is **100% Rust**, one binary crate, egui via `eframe`.
- No C/C++ toolchain is required to contribute to this branch; `cargo` is the
  only build entry point (see [BUILDING.md](BUILDING.md)).
- The GUI is validated by build + unit tests + manual smoke runs; there is no
  XAML and therefore no XAML test harness to port.
