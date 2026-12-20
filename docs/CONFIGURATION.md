# Configuration — `config.toml`

The Linux launcher keeps everything in **one TOML file**:

```
~/.config/aoe3-mod-launcher/config.toml      (or $XDG_CONFIG_HOME/aoe3-mod-launcher/config.toml)
```

The file is human-editable. The launcher autosaves it (atomic write +
rename) and reloads it when it changes on disk — hand edits in an editor
are picked up live. On save the file is **regenerated** from the in-memory
model: values survive, hand-added comments and unknown keys do not
(serde round-trip; a documented tradeoff of this port).

## Top-level shape

```toml
default_profile = "wol"        # profile opened at startup

[ui]
log_lines = 2000                # max lines kept in the live output pane

[profiles.wol]                 # "wol" = the profile id (stable key)
display_name = "Wars of Liberty"  # shown in the UI; empty → the id is shown
# --- entry 1: executable -----------------------------------------------
[profiles.wol.game]
executable = "/home/user/Games/AoE3-WoL/age3y.exe"
args       = []                # optional extra CLI args

# --- entry 2: wine prefix ----------------------------------------------
[profiles.wol.wine]
binary    = "auto"             # "auto" | "wine" | "wine64" | absolute path
prefix    = "/home/user/.wine-aoe3"
arch      = "win64"            # "win32" | "win64" — used for `wineboot -i`
auto_create_prefix = true      # run `wineboot -i` when the prefix is missing

# --- entry 3: wrappers --------------------------------------------------
[profiles.wol.wrappers]
mangohud        = true
gamemode        = true
gamescope       = false
gamescope_args  = "-w 1920 -h 1080"    # passed verbatim after `gamescope`
vkbasalt        = false

# --- entry 4: environment variables --------------------------------------
[profiles.wol.environment]
MANGOHUD_CONFIG      = "cpu_temp,gpu_temp,position=top-right"
__GL_SHADER_DISK_CACHE = "1"
```

A profile needs at least `game.executable` and `wine.prefix` to launch;
everything else has a default.

## Reference

### `[profiles.<id>]` — the profile

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `display_name` | string | `""` | Human-friendly name shown in the UI. Empty → the UI displays the profile id. Renaming (M5) changes only this, never the id/key |
| `last_launched` | integer (unix seconds) | *(absent)* | Launcher-managed bookkeeping (M5): stamped on every successful Launch, shown in the Library as "last launched … ago". Absent = never launched. Not meant for hand editing — hand-set values are overwritten by the next Launch |

Profile ids (the `[profiles.<id>]` keys) are `[a-z0-9_-]+`, unique, immutable
once created — the id is the stable key.

### `[profiles.<id>.game]` — the executable entry

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `executable` | path | *(required)* | Windows `.exe` to run through Wine — e.g. the mod's cloned `age3y.exe` or the stock game's exe. Unix path, absolute or `~`-relative |
| `args` | string list | `[]` | Extra arguments passed to the game, e.g. `["-novsync"]` |

The working directory of the child process is always the executable's parent
directory (AoE3 resolves files relative to it).

### `[profiles.<id>.wine]` — the Wine prefix entry

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `binary` | string | `"auto"` | `"auto"` picks `wine64` then `wine` from `PATH`; otherwise a command name or absolute path (custom builds, Wine-GE, …) |
| `prefix` | path | *(required)* | `WINEPREFIX` for this profile. One prefix per profile is the recommended setup |
| `arch` | `"win32"` \| `"win64"` | `"win64"` | `WINEARCH` used only when the prefix is created (`wineboot -i`) |
| `auto_create_prefix` | bool | `true` | Missing prefix → the launcher creates it first (asked-for via the Launch button, output streamed). If `false`, a missing prefix is an error |

Prefixes are **never** deleted or modified beyond creation; uninstalling a
mod remains a manual, user-owned action.

### `[profiles.<id>.wrappers]` — the wrappers entry

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `mangohud` | bool | `false` | Wrap with the `mangohud` command (Vulkan layer is not forced — the command form is used) |
| `gamemode` | bool | `false` | Wrap with `gamemoderun` (needs the GameMode daemon) |
| `gamescope` | bool | `false` | Wrap with `gamescope <gamescope_args> --` (outermost wrapper) |
| `gamescope_args` | string | `""` | Free-form arguments, passed verbatim |
| `vkbasalt` | bool | `false` | vkBasalt post-processing — applied as `ENABLE_VKBASALT=1`, not a command |

Detection is a `PATH` lookup when the plan is built. An enabled-but-missing
wrapper is a **launch error with the exact name**, not a silent skip —
silent skips are how settings seem "on" but nothing happens.

### `[profiles.<id>.environment]` — the environment variables entry

A free-form TOML table of `KEY = "VALUE"` entries injected into the game
process. Ordering rules (later wins):

1. The launcher's own environment is inherited.
2. `WINEPREFIX` is set from `wine.prefix`.
3. Wrapper variables are added (`ENABLE_VKBASALT=1` when vkBasalt is on).
4. **User `environment` keys are applied last — they always win**, including
   over `WINEPREFIX` (which is how a Proton experiment would be done).

Values must be strings; quotes around keys that look like numbers are the
user's responsibility (TOML rules apply — `[profiles.wol.environment."1234"]`
style keys stay literal).

## Validation rules

- `game.executable` empty → **error** (profile never configured); set but
  no file exists there (after `~` expansion) → warning (yellow path text
  in the UI), launch-time error.
- `wine.prefix` empty → **error**; set but no directory exists → warning
  (prefix creation in M4 can fix this when `auto_create_prefix` is on).
- `default_profile` pointing at a profile that does not exist → warning
  (the UI falls back to the first profile, sorted by id).
- The active profile is never deleted without a confirm dialog; deleting
  removes the profile (and its settings) but never any game files.

## Migration / interop

- The Windows launcher's `launcher-config.json` is **not** read. Linux
  profiles are created from scratch (or imported from a folder in a later
  milestone).
- The default first-run file registers two example profiles, `aoe3-tad`
  (stock game, detect-only) and `wol`, with empty paths for the user to fill
  — the same philosophy as the Windows launcher's first run.
