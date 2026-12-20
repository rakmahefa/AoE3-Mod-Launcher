# Building the Linux launcher

## Prerequisites

- **Rust** — stable toolchain (rustup recommended):

  ```bash
  curl -o /tmp/rustup-init https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
  chmod +x /tmp/rustup-init && /tmp/rustup-init -y --profile minimal
  ```

  `cargo`, `rustc`, `rustfmt` and `clippy` come with the default profile.

- **System libraries** (for the GUI stack to link against):

  ```bash
  # Debian / Ubuntu
  sudo apt install libxkbcommon-dev libwayland-dev pkg-config
  # Fedora
  sudo dnf install libxkbcommon-devel wayland-devel pkgconf-pkg-config
  ```

  These are needed at **build** time. At **run** time the launcher needs a
  display (X11 or Wayland) and a GL driver — anything a desktop session
  already provides.

- **Wine** — only to actually launch a game (the launcher also builds
  fine without it): `wine` ≥ 9 recommended, `winetricks` optional for game
  prerequisites (`d3dx9` for classic AoE3).

## Commands

Everything runs from the repository root (single binary crate):

```bash
cargo run                # debug build + open the launcher window
cargo build              # debug build
cargo build --release    # optimized build → target/release/aoe3-mod-launcher
cargo test               # all tests (headless, no display needed)
cargo test --release     # same, against the optimized build
cargo fmt                # format (CI enforces --check)
cargo clippy             # lint (CI enforces -D warnings)
```

### Smoke-running without a desktop (CI / containers)

`cargo build` and `cargo test` need no display. To *open the window* on a
headless machine:

```bash
xvfb-run -a cargo run            # needs xvfb + mesa software GL
```

Screenshots for design review can be taken with `import`/`grim` inside the
Xvfb session; manual review is part of the milestone checklist
([MILESTONES.md](../MILESTONES.md)).

## Release build

```bash
cargo build --release
strip target/release/aoe3-mod-launcher
```

The result is a single dynamically-linked-against-glibc binary with no other
runtime dependencies (egui is statically linked). Distribution notes
(`.desktop` entry, icon, tarball, AppImage options) live in
[MILESTONES.md](../MILESTONES.md) milestone **M6**.

## CI

`.github/workflows/rust.yml` runs on every push to `port-rust` and every PR:

1. `cargo fmt --all -- --check`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo build`
4. `cargo test`

CI is the build of record: a milestone is **not** reached until its pushed
commit is green here. The Windows CI (`.github/workflows/tests.yml`) is
scoped to `main` and does not run for this branch.

## Troubleshooting

- **`error: linking with cc failed` / `-lwayland-client not found`** —
  missing `libwayland-dev` (Debian) / `wayland-devel` (Fedora).
- **`Could not find xkbcommon`** — missing `libxkbcommon-dev`.
- **The window opens then dies with "No available rendering API"** — no GL
  driver in the session (common in VMs); install mesa and retry.
- **`wine: command not found` at launch time** — Wine is a runtime
  requirement of profiles, not of the build; install it or point
  `wine.binary` at a custom build.
