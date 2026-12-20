# Wine & wrappers integration

How the launcher turns a profile into a running game process. The reference
implementation is `src/wine.rs`, `src/wrappers.rs` and `src/launcher.rs`
(see [ARCHITECTURE.md](ARCHITECTURE.md#launch-pipeline)).

## The assembled command

For a profile with every wrapper enabled, the launcher executes:

```bash
WINEPREFIX=~/.wine-aoe3 \
ENABLE_VKBASALT=1 \
<user env vars, applied last> \
gamescope -w 1920 -h 1080 -- \
    gamemoderun \
        mangohud \
            wine64 /home/user/Games/AoE3-WoL/age3y.exe -novsync
```

with the **current directory set to the executable's folder** (AoE3 resolves
game data relative to its working directory; Wine does not emulate this).

### Wrapper chain order (fixed, not configurable)

```
gamescope  →  gamemoderun  →  mangohud  →  wine
```

- **gamescope** is a nested compositor — it must own the whole process tree,
  so it is always outermost and receives `gamescope_args` verbatim.
- **gamemoderun** is a thin supervisor that requests the GameMode daemon's
  CPU-governor/priority tweaks for itself and its children.
- **mangohud** layers the HUD over the Vulkan/GL context of its child.
- **vkBasalt is not a command** — it is a Vulkan layer activated with
  `ENABLE_VKBASALT=1` in the environment (exported `0` disables it even if
  the system default enables it; the launcher sets `1` only when toggled on).
- **DXVK is not a wrapper either** — it lives as `d3d9.dll`/`dxgi.dll` inside
  the prefix. The launcher never installs it (that is the user's choice,
  e.g. via winetricks or a protonup prefix), but passes through whatever
  `DXVK_*` variables are in the profile's environment table
  (`DXVK_HUD=1` is a common one).

## Prefix lifecycle

- `WINEPREFIX` is always set explicitly per launch — two profiles never
  share state unless the user points them at the same prefix on purpose.
- If the prefix directory does not exist and `auto_create_prefix` is on,
  the launcher first runs, in the same visual pipeline:

  ```bash
  WINEPREFIX=<prefix> WINEARCH=win64 wineboot -i
  ```

  blocking until completion, with its output streamed to the log pane. Only
  then is the game command spawned.
- If `auto_create_prefix` is off, a missing prefix is a launch error.
- The launcher **never deletes** a prefix and never runs `wineboot -u`
  (uninstall). Uninstalling a mod remains a manual, user-owned action — the
  same user-data-safety rule as the Windows launcher.

## Wine binary resolution

`wine.binary = "auto"` checks `wine64` first, then `wine`, on `PATH`; an
explicit value (command name or absolute path) is used as given. A missing
binary is a launch error with the tried names. Custom builds (Wine-GE, …)
are therefore supported by absolute path.

Proton is **not** special-cased in the first milestones: running a Proton
build directly requires its Steam compat environment. Users experimenting
with this can point `wine.binary` at the Proton `wine` loader inside
`files/bin/` and set the required `STEAM_COMPAT_*` variables in the
profile's environment table — which exists precisely for such cases.

## Environment assembly (precedence)

```
1.  inherited from the launcher process
2.  WINEPREFIX = profile.wine.prefix
3.  ENABLE_VKBASALT = 1              (only when vkbasalt is on)
4.  every key in profile.environment  (last — always wins)
```

Because user variables are applied last, a profile can override even
`WINEPREFIX` for exotic setups. The environment is **not** cleared before
launch (players often rely on distro session variables like
`__GL_SHADER_DISK_CACHE`), but wrapper-supplied variables never override
user choices.

## Log capture

`stdout` and `stderr` of the outermost wrapper (and of `wineboot` during
prefix creation) are piped by a reader thread into an mpsc channel; the UI
drains it every frame into the live output pane and appends to
`$XDG_STATE_HOME/aoe3-mod-launcher/logs/<profile>-<UTC timestamp>.log`.
Wine's own chatter is prefixed by Wine, so the log doubles as a first-line
diagnostics bundle a player can attach to a bug report.

The **Kill** button terminates the wrapper's process group (SIGTERM), which
takes Wine and the game down; the exit status is recorded in the UI.

## Known AoE3-under-Wine notes

- Classic AoE3 / TAD is **Direct3D 9** — under plain Wine that means WineD3D
  (GL or Vulkan via `-d3dvulkan` on recent Wine); for the smoothest path,
  most players install **DXVK** into the prefix (d3d9 → Vulkan).
- First-run media/registry quirks: AoE3 stores its install path in the
  prefix's registry; running from the cloned mod folder with the correct
  `cwd` (launcher behavior) has worked without registry surgery in testing.
- Multiplayer over Radmin VPN/LAN is *not* wired in the first milestones;
  the multiplayer stack is Windows-side for now.

## Wrapper cheat-sheet (what each toggle needs)

| Toggle | Package provides | Needs running |
| --- | --- | --- |
| MangoHud | `mangohud` (command + Vulkan layer) | — |
| GameMode | `gamemode` + `gamemoderun` | `gamemoded` systemd user service |
| gamescope | `gamescope` (needs Vulkan) | a session with a Vulkan driver |
| vkBasalt | `vkbasalt` (layer) + config in `~/.config/vkBasalt` | Vulkan driver |
| DXVK | installed into the prefix | Vulkan driver |
