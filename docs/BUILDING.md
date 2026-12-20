# Building the Linux launcher

## Prerequisites

- **Rust** — stable toolchain (rustup recommended):

  ```bash
  curl -o /tmp/rustup-init https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
  chmod +x /tmp/rustup-init && /tmp/rustup-init -y --profile minimal
  ```

  `cargo`, `rustc`, `rustfmt` and `clippy` come with the default profile.

- **System libraries — none at build time.** The GUI uses eframe with the
  **x11 backend**, which `dlopen`s its libraries, so `cargo build` works on a
  stock Rust toolchain alone (verified in CI on `ubuntu-latest`).

  At **run** time the launcher needs what any desktop session already has:
  an X11 or XWayland display, a GL driver (mesa or vendor), and
  `libxkbcommon-x11` (keyboard mapping — part of every X11 desktop).

  A native Wayland backend can be re-enabled later by adding the `wayland`
  feature to `eframe` in `Cargo.toml` — that requires `libwayland-dev` +
  `libxkbcommon-dev` at build time (see the comment in `Cargo.toml`; note
  eframe's `accesskit` feature force-enables wayland and is therefore off).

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

## Dependencies / Cargo.lock

`Cargo.lock` is **not committed** during the API-driven milestone phase:
the milestone commits are pushed through the GitHub API, which cannot
guarantee a byte-exact lockfile transfer, and a single wrong checksum in a
lockfile breaks builds harder than no lockfile. CI therefore resolves
dependencies itself on each run.

When you take over the branch locally, restore the standard binary-crate
practice in one command:

```bash
cargo generate-lockfile && git add Cargo.lock && git commit -s
```

(and remove `Cargo.lock` from `.gitignore`).

## Troubleshooting

- **`Library libxkbcommon-x11.so could not be loaded`** at startup — the
  launcher's x11 backend dlopens it; install `libxkbcommon-x11-0`
  (Debian/Ubuntu) / `libxkbcommon-x11` (Fedora). Present on desktops by
  default; minimal containers are not desktops.
- **The window opens then dies with "No available rendering API"** — no GL
  driver in the session (common in VMs); install mesa and retry.
- **`error: linking with cc failed` mentioning wayland** — you enabled the
  `wayland` feature without the `-dev` packages: `sudo apt install
  libwayland-dev libxkbcommon-dev pkg-config`.
- **`wine: command not found` at launch time** — Wine is a runtime
  requirement of profiles, not of the build; install it or point
  `wine.binary` at a custom build.
