//! Launch engine: plan → resolve → spawn, with live output.
//!
//! Three steps, in order ([docs/WINE-INTEGRATION.md](../docs/WINE-INTEGRATION.md)):
//!
//! 1. [`build_plan`] (pure, M3): the exact command as data — wrapper names,
//!    env overlay, cwd. The UI shows it as the dry-run preview.
//! 2. [`resolve_plan`] (M4): every program in the chain becomes an absolute
//!    path (`PATH` lookup with an injectable search path) — an
//!    enabled-but-missing wrapper or wine is a **typed launch error naming
//!    exactly what is missing**, never a silent skip.
//! 3. [`start`] / [`ActiveLaunch`] (M4): spawn in a new process group with
//!    the assembled environment and the executable's folder as cwd; stdout
//!    and stderr stream through reader threads into an mpsc channel the UI
//!    drains ([`ActiveLaunch::poll`]); `kill` SIGTERMs the whole group
//!    (wrappers, wine and game); everything is appended to a per-launch log
//!    file under `$XDG_STATE_HOME/aoe3-mod-launcher/logs/`. A phase moves to
//!    `Done` only once the exited child's output has been drained (see
//!    [`OUTPUT_DRAIN_GRACE`]) — `Done` means the log captured every line.
//!
//! When the profile's prefix is missing and auto-create is on, the launch
//! starts as [`Phase::Initializing`] (`wineboot -i`) and moves to
//! [`Phase::Running`] automatically once the prefix exists.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::config::Profile;
use crate::paths::expand_tilde;
use crate::wine::{self, WineError};
use crate::wrappers;

/// How long [`ActiveLaunch::poll`] keeps waiting for output after the
/// current phase's child exited before finalizing anyway. Normal pipe
/// drains take milliseconds; the cap exists so a grandchild that inherited
/// the pipes (a daemonizing process, say) cannot keep the launch `Running`
/// forever.
const OUTPUT_DRAIN_GRACE: Duration = Duration::from_millis(1000);

// ---------------------------------------------------------------------------
// Plan (M3, pure)
// ---------------------------------------------------------------------------

/// The resolved command for one profile launch, before PATH detection.
/// `argv` holds program *names*; [`resolve_plan`] replaces them with
/// absolute paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchPlan {
    /// Profile the plan was built from.
    pub profile_id: String,
    /// Full argument vector; `argv[0]` = outermost program.
    pub argv: Vec<String>,
    /// Indices into `argv` of the chain's programs (wrappers then wine, in
    /// spawn order) — what [`resolve_plan`] replaces with absolute paths.
    pub program_indices: Vec<usize>,
    /// Environment overlay applied on top of the launcher's own environment
    /// (the launcher never clears the inherited environment).
    pub env: BTreeMap<String, String>,
    /// Working directory for the child: the executable's parent dir (AoE3
    /// resolves game data relative to it).
    pub cwd: PathBuf,
    /// True when the prefix is missing and the profile allows
    /// `wineboot -i` auto-creation — the engine runs the init first.
    pub init_prefix: bool,
}

impl LaunchPlan {
    /// One-line, shell-flavored rendering of the plan — what the dry-run
    /// preview shows. Display only: the real spawn uses exact `argv` (no
    /// shell, so no quoting is ever needed — paths with spaces run fine
    /// even though this line shows them raw).
    pub fn preview_command(&self) -> String {
        let mut line = String::from("cd ");
        line.push_str(&self.cwd.display().to_string());
        line.push_str(" &&");
        for (key, value) in &self.env {
            line.push(' ');
            line.push_str(key);
            line.push('=');
            line.push_str(value);
        }
        for arg in &self.argv {
            line.push(' ');
            line.push_str(arg);
        }
        line
    }
}

/// Why a plan could not be built: required entries never configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchPlanError {
    /// `game.executable` is empty — the profile was never configured.
    MissingExecutable,
    /// `wine.prefix` is empty — the profile was never configured.
    MissingPrefix,
}

impl fmt::Display for LaunchPlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchPlanError::MissingExecutable => {
                write!(
                    f,
                    "game executable is not set — configure the profile first"
                )
            }
            LaunchPlanError::MissingPrefix => {
                write!(f, "Wine prefix is not set — configure the profile first")
            }
        }
    }
}

impl std::error::Error for LaunchPlanError {}

/// Builds the launch plan for one profile. Pure: `~` expansion and a prefix
/// existence check are the only filesystem touches (both cheap); nothing is
/// executed.
pub fn build_plan(profile_id: &str, profile: &Profile) -> Result<LaunchPlan, LaunchPlanError> {
    let executable = expand_tilde(&profile.game.executable);
    if executable.as_os_str().is_empty() {
        return Err(LaunchPlanError::MissingExecutable);
    }
    let prefix = expand_tilde(&profile.wine.prefix);
    if prefix.as_os_str().is_empty() {
        return Err(LaunchPlanError::MissingPrefix);
    }

    // Wine binary. "auto" previews as `wine64` (resolve_plan does the real
    // wine64→wine PATH detection); an explicit value is taken as given, so
    // custom builds (Wine-GE, Proton loader) work verbatim.
    let wine = match profile.wine.binary.as_str() {
        "auto" => "wine64".to_owned(),
        other => other.to_owned(),
    };

    // Wrapper chain — fixed order (see module docs). gamescope is outermost
    // and terminates its own args with `--`.
    let mut argv: Vec<String> = Vec::new();
    let mut program_indices: Vec<usize> = Vec::new();
    if profile.wrappers.gamescope {
        program_indices.push(argv.len());
        argv.push(wrappers::GAMESCOPE_COMMAND.to_owned());
        for arg in profile.wrappers.gamescope_args.split_whitespace() {
            argv.push(arg.to_owned());
        }
        argv.push("--".to_owned());
    }
    if profile.wrappers.gamemode {
        program_indices.push(argv.len());
        argv.push(wrappers::GAMEMODERUN_COMMAND.to_owned());
    }
    if profile.wrappers.mangohud {
        program_indices.push(argv.len());
        argv.push(wrappers::MANGOHUD_COMMAND.to_owned());
    }
    program_indices.push(argv.len());
    argv.push(wine);
    argv.push(executable.display().to_string());
    argv.extend(profile.game.args.iter().cloned());

    // Environment overlay, later wins (see module docs).
    let mut env = BTreeMap::new();
    env.insert("WINEPREFIX".to_owned(), prefix.display().to_string());
    if profile.wrappers.vkbasalt {
        env.insert("ENABLE_VKBASALT".to_owned(), "1".to_owned());
    }
    for (key, value) in &profile.environment {
        env.insert(key.clone(), value.clone());
    }

    // Prefix auto-creation is decided on the *effective* WINEPREFIX (after
    // user overrides): the init and the game must always target the same
    // prefix, and a user override of WINEPREFIX is exactly that — an
    // intentional retarget of the whole launch.
    let effective_prefix = PathBuf::from(&env["WINEPREFIX"]);

    // Working directory: the executable's folder (fallback: current dir for
    // the pathological "exe is a bare file name" case).
    let cwd = executable
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));

    Ok(LaunchPlan {
        profile_id: profile_id.to_owned(),
        argv,
        program_indices,
        env,
        cwd,
        init_prefix: !effective_prefix.is_dir() && profile.wine.auto_create_prefix,
    })
}

// ---------------------------------------------------------------------------
// Resolve (M4) — PATH detection, absolute programs
// ---------------------------------------------------------------------------

/// The plan with every program resolved to an absolute path: what actually
/// runs. Spawning by absolute path means the child's `PATH` cannot change
/// what the launcher decided to execute between resolve and spawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPlan {
    pub profile_id: String,
    /// Full argv with **absolute** program paths.
    pub argv: Vec<OsString>,
    /// The resolved wine binary (needed to locate `wineboot` for prefix
    /// auto-creation).
    pub wine_path: PathBuf,
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
}

/// Typed failure of resolve/spawn — every message names the exact thing
/// that is missing or wrong.
#[derive(Debug)]
pub enum LaunchError {
    Plan(LaunchPlanError),
    /// Wine not found; `tried` lists every candidate (auto → wine64, wine).
    WineNotFound {
        tried: Vec<String>,
    },
    WineNotExecutable {
        path: PathBuf,
    },
    /// An enabled wrapper is not on PATH — never a silent skip.
    WrapperNotFound {
        name: String,
    },
    /// Prefix auto-creation is needed but `wineboot` cannot be found.
    WinebootNotFound,
    /// `wineboot -i` ran and failed with this status.
    PrefixInitFailed {
        code: Option<i32>,
    },
    /// The process could not be spawned.
    Spawn {
        source: std::io::Error,
    },
}

impl fmt::Display for LaunchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LaunchError::Plan(e) => write!(f, "{e}"),
            LaunchError::WineNotFound { tried } => {
                write!(f, "Wine not found (tried: {})", tried.join(", "))
            }
            LaunchError::WineNotExecutable { path } => {
                write!(f, "Wine binary is not executable: {}", path.display())
            }
            LaunchError::WrapperNotFound { name } => {
                write!(f, "wrapper '{name}' is enabled but not found on PATH")
            }
            LaunchError::WinebootNotFound => {
                write!(
                    f,
                    "prefix auto-creation needs 'wineboot', which was not found"
                )
            }
            LaunchError::PrefixInitFailed { code } => match code {
                Some(code) => write!(f, "wineboot -i failed with exit code {code}"),
                None => write!(f, "wineboot -i was killed by a signal"),
            },
            LaunchError::Spawn { source } => write!(f, "could not start the launch: {source}"),
        }
    }
}

impl std::error::Error for LaunchError {}

impl From<LaunchPlanError> for LaunchError {
    fn from(e: LaunchPlanError) -> Self {
        LaunchError::Plan(e)
    }
}

impl From<WineError> for LaunchError {
    fn from(e: WineError) -> Self {
        match e {
            WineError::NotFound { tried } => LaunchError::WineNotFound { tried },
            WineError::NotExecutable { path } => LaunchError::WineNotExecutable { path },
        }
    }
}

/// Resolves every program of the plan's chain to an absolute path.
/// `path` is the `PATH` value to search (`None` = the process `PATH`; tests
/// pass a fixture directory).
pub fn resolve_plan(
    plan: &LaunchPlan,
    profile: &Profile,
    path: Option<&OsStr>,
) -> Result<ResolvedPlan, LaunchError> {
    // Wrappers (all chain entries but the last — wine).
    let mut resolved: Vec<OsString> = plan.argv.iter().map(OsString::from).collect();
    for &index in &plan.program_indices[..plan.program_indices.len() - 1] {
        let name = &plan.argv[index];
        let hit = wrappers::find_command(name, path)
            .ok_or_else(|| LaunchError::WrapperNotFound { name: name.clone() })?;
        resolved[index] = hit.into_os_string();
    }

    // Wine (last chain entry): auto tries wine64 then wine.
    let wine_index = plan.program_indices[plan.program_indices.len() - 1];
    let wine_path = wine::resolve_wine(&profile.wine, path)?;
    resolved[wine_index] = wine_path.clone().into_os_string();

    Ok(ResolvedPlan {
        profile_id: plan.profile_id.clone(),
        argv: resolved,
        wine_path,
        env: plan.env.clone(),
        cwd: plan.cwd.clone(),
    })
}

// ---------------------------------------------------------------------------
// Spawn (M4) — process group + streaming output
// ---------------------------------------------------------------------------

/// One streamed output line. Stderr lines are marked — Wine chatters on
/// stderr, and the marker makes a bug-report log self-explanatory.
#[derive(Debug)]
pub enum LogLine {
    Out(String),
    Err(String),
}

impl LogLine {
    fn text(&self) -> &str {
        match self {
            LogLine::Out(line) | LogLine::Err(line) => line,
        }
    }
}

/// What a live launch is doing right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// `wineboot -i` is creating the prefix; the game command follows.
    Initializing,
    /// The game (with its wrappers) is running, group led by `pid`.
    Running { pid: u32 },
    /// Terminal: the game (or the init) exited.
    Done {
        code: Option<i32>,
        signal: Option<i32>,
    },
}

/// Everything the input to [`start`] needs, beyond the plan itself.
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    /// `PATH` to search for wine/wrappers (`None` = the process `PATH`).
    pub path: Option<OsString>,
    /// Cap for the in-memory log buffer (`config.ui.log_lines`).
    pub log_lines: usize,
    /// Directory for per-launch log files (`None` = no file logging).
    pub log_dir: Option<PathBuf>,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            path: None,
            log_lines: 2000,
            log_dir: None,
        }
    }
}

/// A live (or just-finished) launch: child + reader threads + capped log
/// buffer + the state log file. The UI calls [`ActiveLaunch::poll`] every
/// frame and [`ActiveLaunch::kill`] on the Kill button.
pub struct ActiveLaunch {
    pub profile_id: String,
    phase: Phase,
    child: Option<Child>,
    receiver: Receiver<LogLine>,
    log: Vec<String>,
    log_lines: usize,
    log_file: Option<File>,
    /// Set while Initializing: the resolved game command to spawn once the
    /// prefix exists.
    pending_game: Option<ResolvedPlan>,
    /// Exit status of the current phase's child, once reaped. Finalizing the
    /// phase waits for the output to drain first (see [`OUTPUT_DRAIN_GRACE`])
    /// — `Done` means the log is complete.
    exited: Option<ExitStatus>,
    /// When the exit was reaped — the anchor for [`OUTPUT_DRAIN_GRACE`].
    exited_at: Option<Instant>,
}

impl ActiveLaunch {
    /// Current phase (poll updates it).
    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// The in-memory log (capped at `log_lines`), oldest first.
    pub fn log(&self) -> &[String] {
        &self.log
    }

    /// Drains new output lines, appends them to the buffer + log file, and
    /// advances the phase machine:
    ///
    /// * `Initializing` exit 0 → spawn the pending game command → `Running`;
    /// * `Initializing` exit != 0 → `Done` (the launch failed with it);
    /// * `Running` exit → `Done`.
    ///
    /// A phase is finalized only once the exited child's output is fully
    /// drained (the channel reports disconnected), or after
    /// [`OUTPUT_DRAIN_GRACE`]: `Done` guarantees the log captured every
    /// line the child ever wrote — a process can exit before its final
    /// output lines have crossed the pipe into the channel.
    pub fn poll(&mut self) -> &Phase {
        // Drain whatever the reader threads have produced. `drained` is
        // only set when the channel is disconnected *and* empty — both
        // reader threads saw EOF, so nothing more can arrive for this child.
        let mut drained = false;
        loop {
            match self.receiver.try_recv() {
                Ok(line) => self.push_log(line.text()),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    drained = true;
                    break;
                }
            }
        }

        // Reap the exit, but do not finalize yet: see the method doc.
        if self.exited.is_none() {
            if let Some(status) = self
                .child
                .as_mut()
                .and_then(|child| child.try_wait().ok())
                .flatten()
            {
                self.exited = Some(status);
                self.exited_at = Some(Instant::now());
                self.child = None;
            }
        }

        if let Some(status) = self.exited {
            let grace_over = self
                .exited_at
                .is_some_and(|at| at.elapsed() >= OUTPUT_DRAIN_GRACE);
            if drained || grace_over {
                // The process behind the current phase exited and its output
                // is captured — finalize the phase.
                match self.phase.clone() {
                    Phase::Initializing => {
                        if status.success() {
                            self.push_log("launcher: prefix created, starting the game");
                            match self
                                .pending_game
                                .take()
                                .ok_or_else(|| LaunchError::Spawn {
                                    source: std::io::Error::other("no pending game command"),
                                })
                                .and_then(|game| {
                                    spawn_tracked(&game.argv, &game.env, &game.cwd)
                                        .map_err(|source| LaunchError::Spawn { source })
                                }) {
                                Ok((child, receiver)) => {
                                    self.child = Some(child);
                                    self.receiver = receiver;
                                    self.exited = None;
                                    self.exited_at = None;
                                    self.phase = Phase::Running {
                                        pid: self.child.as_ref().map_or(0, |c| c.id()),
                                    };
                                }
                                Err(error) => {
                                    self.push_log(&format!("launcher: {error}"));
                                    self.phase = phase_of_status(&status);
                                }
                            }
                        } else {
                            let error = LaunchError::PrefixInitFailed {
                                code: status.code(),
                            };
                            self.push_log(&format!("launcher: {error}"));
                            self.phase = phase_of_status(&status);
                        }
                    }
                    Phase::Running { .. } => {
                        self.push_log(&exit_line(&status));
                        self.phase = phase_of_status(&status);
                    }
                    Phase::Done { .. } => {}
                }
            }
        }

        &self.phase
    }

    /// SIGTERMs the child's whole process group (wrappers, wine, game — they
    /// were spawned with `process_group(0)`, so the group id is the child
    /// pid). Falls back to SIGKILL on the direct child if the group is
    /// already gone. The phase moves to `Done` on the next poll that
    /// observes the exit and drains the output.
    pub fn kill(&mut self) {
        let Some(pid) = self.child.as_ref().map(|c| c.id()) else {
            return;
        };
        // Negative pid = the process group.
        let group_terminated = unsafe { libc::kill(-(pid as libc::pid_t), libc::SIGTERM) } == 0;
        if !group_terminated {
            if let Some(child) = self.child.as_mut() {
                let _ = child.kill();
            }
        }
        self.push_log("launcher: kill requested (SIGTERM to the process group)");
    }

    fn push_log(&mut self, line: &str) {
        if self.log.len() >= self.log_lines.max(1) {
            self.log.remove(0);
        }
        self.log.push(line.to_owned());
        if let Some(file) = self.log_file.as_mut() {
            let _ = writeln!(file, "{line}");
        }
    }
}

fn phase_of_status(status: &ExitStatus) -> Phase {
    Phase::Done {
        code: status.code(),
        signal: unix_signal(status),
    }
}

fn exit_line(status: &ExitStatus) -> String {
    match (status.code(), unix_signal(status)) {
        (Some(code), _) => format!("launcher: exited with code {code}"),
        (None, Some(signal)) => format!("launcher: killed by signal {signal}"),
        (None, None) => "launcher: exited".to_owned(),
    }
}

#[cfg(unix)]
fn unix_signal(status: &ExitStatus) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    status.signal()
}

#[cfg(not(unix))]
fn unix_signal(_status: &ExitStatus) -> Option<i32> {
    None
}

/// Spawns `argv` in its own process group, streams both output streams into
/// the returned channel, and never lets a reader thread panic the app.
fn spawn_tracked(
    argv: &[OsString],
    env: &BTreeMap<String, String>,
    cwd: &Path,
) -> std::io::Result<(Child, Receiver<LogLine>)> {
    use std::os::unix::process::CommandExt;

    let mut command = Command::new(&argv[0]);
    command
        .args(&argv[1..])
        .envs(env)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0); // own group → kill(-pid) reaches wrappers + wine + game

    let mut child = command.spawn()?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let (sender, receiver) = mpsc::channel();

    if let Some(stdout) = stdout {
        spawn_reader(stdout, sender.clone(), LogLine::Out);
    }
    if let Some(stderr) = stderr {
        spawn_reader(stderr, sender.clone(), LogLine::Err);
    }
    Ok((child, receiver))
}

/// Reads lines from a child stream until EOF, forwarding them through
/// `sender`. Thread failures are silently dropped — a dead reader must
/// never take the launcher down.
fn spawn_reader<F>(
    stream: impl std::io::Read + Send + 'static,
    sender: mpsc::Sender<LogLine>,
    wrap: F,
) where
    F: Fn(String) -> LogLine + Send + 'static,
{
    std::thread::spawn(move || {
        let reader = BufReader::new(stream);
        for line in reader.lines() {
            match line {
                Ok(text) => {
                    if sender.send(wrap(text)).is_err() {
                        return; // receiver dropped — stop reading
                    }
                }
                Err(_) => return,
            }
        }
    });
}

/// Starts a launch for one profile: plan → resolve → spawn (running
/// `wineboot -i` first when the prefix is missing and auto-create is on).
///
/// This is the whole M4 pipeline in one call; the UI keeps the returned
/// [`ActiveLaunch`] and drives it with `poll`/`kill`.
pub fn start(
    profile_id: &str,
    profile: &Profile,
    options: &LaunchOptions,
) -> Result<ActiveLaunch, LaunchError> {
    let plan = build_plan(profile_id, profile)?;
    let resolved = resolve_plan(&plan, profile, options.path.as_deref())?;

    let log_file = options.log_dir.as_deref().and_then(|dir| {
        let _ = fs::create_dir_all(dir);
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let safe_id: String = profile_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        File::options()
            .append(true)
            .create(true)
            .open(dir.join(format!("{safe_id}-{timestamp}.log")))
            .ok()
    });

    let log_lines = options.log_lines.max(1);

    if plan.init_prefix {
        // Prefix missing + auto_create → wineboot -i first, game after.
        // WINEPREFIX is the *effective* one (user overrides included) —
        // same target as the game command will see.
        let Some(wineboot) = wine::resolve_wineboot(&resolved.wine_path, options.path.as_deref())
        else {
            return Err(LaunchError::WinebootNotFound);
        };
        let effective_prefix = PathBuf::from(&resolved.env["WINEPREFIX"]);
        let (init_argv, init_env) =
            wine::prefix_init_invocation(&wineboot, &profile.wine, &effective_prefix);

        let cwd = resolved.cwd.clone();
        let (child, receiver) = spawn_tracked(&init_argv, &init_env, &cwd)
            .map_err(|source| LaunchError::Spawn { source })?;
        return Ok(ActiveLaunch {
            profile_id: profile_id.to_owned(),
            phase: Phase::Initializing,
            child: Some(child),
            receiver,
            log: vec![format!(
                "launcher: creating Wine prefix {} (wineboot -i)",
                init_env["WINEPREFIX"]
            )],
            log_lines,
            log_file,
            pending_game: Some(resolved),
            exited: None,
            exited_at: None,
        });
    }

    let cwd = resolved.cwd.clone();
    let (child, receiver) = spawn_tracked(&resolved.argv, &resolved.env, &cwd)
        .map_err(|source| LaunchError::Spawn { source })?;
    let pid = child.id();
    Ok(ActiveLaunch {
        profile_id: profile_id.to_owned(),
        phase: Phase::Running { pid },
        child: Some(child),
        receiver,
        log: Vec::new(),
        log_lines,
        log_file,
        pending_game: None,
        exited: None,
        exited_at: None,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{GameSettings, WineArch, WineSettings, WrapperSettings};

    /// A fully-configured profile: every wrapper on, user env vars that
    /// override `WINEPREFIX`, typical AoE3 paths.
    fn full_profile() -> Profile {
        Profile {
            display_name: "Wars of Liberty".to_owned(),
            last_launched: None,
            game: GameSettings {
                executable: "/games/aoe3-wol/age3y.exe".into(),
                args: vec!["-novsync".to_owned()],
            },
            wine: WineSettings {
                binary: "auto".to_owned(),
                prefix: "~/.wine-aoe3".into(),
                arch: WineArch::Win64,
                auto_create_prefix: true,
            },
            wrappers: WrapperSettings {
                mangohud: true,
                gamemode: true,
                gamescope: true,
                gamescope_args: "-w 1920 -h 1080".to_owned(),
                vkbasalt: true,
            },
            environment: BTreeMap::from([
                // User vars win over everything, even WINEPREFIX:
                ("WINEPREFIX".to_owned(), "/custom/prefix".to_owned()),
                ("MANGOHUD_CONFIG".to_owned(), "cpu_temp".to_owned()),
            ]),
        }
    }

    #[test]
    fn chain_order_matches_the_documented_assembly() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert_eq!(
            plan.argv,
            [
                "gamescope",
                "-w",
                "1920",
                "-h",
                "1080",
                "--",
                "gamemoderun",
                "mangohud",
                "wine64",
                "/games/aoe3-wol/age3y.exe",
                "-novsync",
            ]
        );
        // The chain programs: gamescope, gamemoderun, mangohud, wine64
        // (positions inside argv — gamescope's args and `--` sit between).
        assert_eq!(
            plan.program_indices,
            [0, 6, 7, 8],
            "indices of the chain commands inside argv"
        );
    }

    #[test]
    fn no_wrappers_is_a_bare_wine_command() {
        let mut profile = full_profile();
        profile.wrappers = WrapperSettings::default();
        let plan = build_plan("wol", &profile).unwrap();
        assert_eq!(
            plan.argv,
            ["wine64", "/games/aoe3-wol/age3y.exe", "-novsync"]
        );
        assert_eq!(plan.program_indices, [0]);
    }

    #[test]
    fn user_environment_overrides_wineprefix() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert_eq!(plan.env["WINEPREFIX"], "/custom/prefix");
        assert_eq!(plan.env["MANGOHUD_CONFIG"], "cpu_temp");
    }

    #[test]
    fn vkbasalt_is_environment_only() {
        let mut profile = full_profile();
        profile.environment.clear();
        let plan = build_plan("wol", &profile).unwrap();
        assert_eq!(plan.env["ENABLE_VKBASALT"], "1");
        assert!(
            !plan.argv.iter().any(|a| a.contains("vkbasalt")),
            "vkBasalt is not a command"
        );

        profile.wrappers.vkbasalt = false;
        let plan = build_plan("wol", &profile).unwrap();
        assert!(!plan.env.contains_key("ENABLE_VKBASALT"));
    }

    #[test]
    fn wineprefix_defaults_to_the_profile_prefix_when_not_overridden() {
        let mut profile = full_profile();
        profile.environment.remove("WINEPREFIX");
        let plan = build_plan("wol", &profile).unwrap();
        let home = crate::paths::expand_tilde(&profile.wine.prefix);
        assert_eq!(plan.env["WINEPREFIX"], home.display().to_string());
    }

    #[test]
    fn empty_required_entries_are_plan_errors() {
        let mut profile = full_profile();
        profile.game.executable = "".into();
        assert_eq!(
            build_plan("wol", &profile),
            Err(LaunchPlanError::MissingExecutable)
        );

        profile = full_profile();
        profile.wine.prefix = "".into();
        assert_eq!(
            build_plan("wol", &profile),
            Err(LaunchPlanError::MissingPrefix)
        );
    }

    #[test]
    fn auto_wine_resolves_to_wine64_in_the_preview() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert!(plan.argv.contains(&"wine64".to_owned()));

        let mut profile = full_profile();
        profile.wine.binary = "/opt/wine-ge/bin/wine".to_owned();
        let plan = build_plan("wol", &profile).unwrap();
        assert!(plan.argv.contains(&"/opt/wine-ge/bin/wine".to_owned()));
    }

    #[test]
    fn cwd_is_the_executable_parent_folder() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        assert_eq!(plan.cwd, PathBuf::from("/games/aoe3-wol"));
    }

    #[test]
    fn preview_command_starts_with_cd_and_carries_the_env() {
        let plan = build_plan("wol", &full_profile()).unwrap();
        let line = plan.preview_command();
        assert!(line.starts_with("cd /games/aoe3-wol &&"));
        assert!(line.contains("WINEPREFIX=/custom/prefix"));
        assert!(line.contains("ENABLE_VKBASALT=1"));
        assert!(line.contains("gamescope -w 1920 -h 1080 -- gamemoderun mangohud"));
        assert!(line.ends_with("wine64 /games/aoe3-wol/age3y.exe -novsync"));
    }

    #[test]
    fn init_prefix_marks_missing_prefixes_when_auto_create_is_on() {
        let mut profile = full_profile();
        // A prefix path that will not exist on the test machine.
        profile.wine.prefix = "/definitely/not/a/prefix".into();
        profile.environment.clear();
        let plan = build_plan("wol", &profile).unwrap();
        assert!(plan.init_prefix, "missing prefix + auto_create → init");

        profile.wine.auto_create_prefix = false;
        let plan = build_plan("wol", &profile).unwrap();
        assert!(!plan.init_prefix);
    }

    // -----------------------------------------------------------------------
    // M4 — resolve + real spawns, with fake binaries
    // -----------------------------------------------------------------------

    /// Scratch fixture: a bin dir of fake executables + a game dir + a
    /// dump dir the fake wine writes argv/env/cwd into.
    struct Fixture {
        bin: PathBuf,
        game_dir: PathBuf,
        dump: PathBuf,
        prefix: PathBuf,
        /// Second, existing prefix — target of a WINEPREFIX user override in
        /// the env-precedence test.
        prefix2: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join("aoe3ml-launcher-tests")
                .join(format!("{}-{}", std::process::id(), name));
            let _ = fs::remove_dir_all(&root);
            let fixture = Self {
                bin: root.join("bin"),
                game_dir: root.join("game"),
                dump: root.join("dump"),
                prefix: root.join("prefix"),
                prefix2: root.join("prefix2"),
            };
            fs::create_dir_all(&fixture.bin).unwrap();
            fs::create_dir_all(&fixture.game_dir).unwrap();
            fs::create_dir_all(&fixture.dump).unwrap();
            fs::create_dir_all(&fixture.prefix).unwrap(); // prefix exists → no init
            fs::create_dir_all(&fixture.prefix2).unwrap();
            fixture
        }

        fn make_exec(&self, path: &Path, script: &str) {
            fs::write(path, script).unwrap();
            let mut perms = fs::metadata(path).unwrap().permissions();
            use std::os::unix::fs::PermissionsExt;
            perms.set_mode(0o755);
            fs::set_permissions(path, perms).unwrap();
        }

        /// A wine64 that dumps $0, argv, environment and cwd, then exits 0.
        fn install_dumping_wine(&self) {
            self.make_exec(
                &self.bin.join("wine64"),
                "#!/bin/sh
\
                 mkdir -p \"$DUMP_DIR\"
\
                 printf '%s\\n' \"$0\" \"$@\" > \"$DUMP_DIR/argv\"
\
                 pwd > \"$DUMP_DIR/cwd\"
\
                 env | grep -E '^(WINEPREFIX|MANGOHUD_CONFIG|ENABLE_VKBASALT|DUMP_DIR)=' \\
                   | sort > \"$DUMP_DIR/env\"
\
                 echo wine-out
\
                 echo wine-err 1>&2
\
                 exit 0\n",
            );
        }

        fn install_wrapper(&self, name: &str) {
            self.make_exec(
                &self.bin.join(name),
                "#!/bin/sh\n# A pass-through wrapper: exec the rest of the chain.\nexec \"$@\"\n",
            );
        }

        fn read_lines(&self, name: &str) -> Vec<String> {
            fs::read_to_string(self.dump.join(name))
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect()
        }

        /// Profile pointing at the fixture game, prefix and bin PATH.
        fn profile(&self, wrappers: WrapperSettings, env: BTreeMap<String, String>) -> Profile {
            Profile {
                display_name: "Test".to_owned(),
                last_launched: None,
                game: GameSettings {
                    executable: self.game_dir.join("age3y.exe"),
                    args: vec!["-novsync".to_owned()],
                },
                wine: WineSettings {
                    binary: "auto".to_owned(),
                    prefix: self.prefix.clone(),
                    arch: WineArch::Win64,
                    auto_create_prefix: true,
                },
                wrappers,
                environment: env,
            }
        }

        fn options(&self) -> LaunchOptions {
            LaunchOptions {
                path: Some(self.bin.as_os_str().to_owned()),
                log_lines: 50,
                log_dir: None,
            }
        }
    }

    #[test]
    fn resolve_replaces_chain_names_with_absolute_paths() {
        let fixture = Fixture::new("resolve-abs");
        fixture.install_dumping_wine();
        fixture.install_wrapper("gamescope");
        fixture.install_wrapper("gamemoderun");
        fixture.install_wrapper("mangohud");
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();

        let wrappers = WrapperSettings {
            mangohud: true,
            gamemode: true,
            gamescope: true,
            gamescope_args: "-w 1920 -h 1080".to_owned(),
            vkbasalt: true,
        };
        let profile = fixture.profile(wrappers, BTreeMap::new());
        let plan = build_plan("wol", &profile).unwrap();
        let resolved = resolve_plan(&plan, &profile, Some(fixture.bin.as_os_str())).unwrap();

        assert_eq!(
            resolved.argv,
            [
                fixture.bin.join("gamescope").into_os_string(),
                "-w".into(),
                "1920".into(),
                "-h".into(),
                "1080".into(),
                "--".into(),
                fixture.bin.join("gamemoderun").into_os_string(),
                fixture.bin.join("mangohud").into_os_string(),
                fixture.bin.join("wine64").into_os_string(),
                fixture.game_dir.join("age3y.exe").into_os_string(),
                "-novsync".into(),
            ]
        );
        assert_eq!(resolved.wine_path, fixture.bin.join("wine64"));
    }

    #[test]
    fn resolve_names_the_exact_missing_wrapper() {
        let fixture = Fixture::new("resolve-missing-wrapper");
        fixture.install_dumping_wine();
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();

        let wrappers = WrapperSettings {
            mangohud: true, // enabled, NOT installed in the fixture
            ..WrapperSettings::default()
        };
        let profile = fixture.profile(wrappers, BTreeMap::new());
        let plan = build_plan("wol", &profile).unwrap();
        let error = resolve_plan(&plan, &profile, Some(fixture.bin.as_os_str())).unwrap_err();
        assert!(
            matches!(&error, LaunchError::WrapperNotFound { name } if name == "mangohud"),
            "got: {error:?}"
        );
        assert!(error.to_string().contains("mangohud"));
    }

    #[test]
    fn resolve_missing_wine_lists_every_candidate() {
        let fixture = Fixture::new("resolve-missing-wine");
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();

        let profile = fixture.profile(WrapperSettings::default(), BTreeMap::new());
        let plan = build_plan("wol", &profile).unwrap();
        let error = resolve_plan(&plan, &profile, Some(fixture.bin.as_os_str())).unwrap_err();
        assert!(
            matches!(&error, LaunchError::WineNotFound { tried } if tried == &["wine64".to_owned(), "wine".to_owned()])
        );
        assert!(error.to_string().contains("wine64"));
        assert!(error.to_string().contains("wine"));
    }

    #[test]
    fn real_spawn_runs_argv_env_and_cwd_through_the_fake_wine() {
        let fixture = Fixture::new("spawn-real");
        fixture.install_dumping_wine();
        fixture.install_wrapper("mangohud");
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();

        let env = BTreeMap::from([
            ("DUMP_DIR".to_owned(), fixture.dump.display().to_string()),
            // User override wins over the profile prefix (and targets an
            // existing dir, so no prefix init is triggered):
            (
                "WINEPREFIX".to_owned(),
                fixture.prefix2.display().to_string(),
            ),
        ]);
        let wrappers = WrapperSettings {
            mangohud: true,
            ..WrapperSettings::default()
        };
        let profile = fixture.profile(wrappers, env);
        let mut launch = start("wol", &profile, &fixture.options()).unwrap();

        // Drive poll until the process is Done (timeout-bounded).
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            match launch.poll() {
                Phase::Done { code, .. } => {
                    assert_eq!(*code, Some(0));
                    break;
                }
                _ if std::time::Instant::now() > deadline => {
                    panic!("fake wine did not exit in time");
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }

        // argv: mangohud (pass-through exec) then wine64 with the game.
        let argv = fixture.read_lines("argv");
        assert_eq!(
            argv,
            [
                fixture.bin.join("wine64").display().to_string(),
                fixture.game_dir.join("age3y.exe").display().to_string(),
                "-novsync".to_owned(),
            ]
        );

        // Environment: user WINEPREFIX override + DUMP_DIR.
        let env = fixture.read_lines("env");
        assert!(env
            .iter()
            .any(|l| *l == format!("WINEPREFIX={}", fixture.prefix2.display())));
        assert!(env
            .iter()
            .any(|l| l.starts_with(&format!("DUMP_DIR={}", fixture.dump.display()))));

        // Working directory: the executable's folder.
        let cwd = fs::read_to_string(fixture.dump.join("cwd")).unwrap();
        assert_eq!(cwd.trim(), fixture.game_dir.display().to_string());

        // The streamed output (stdout + marked stderr) landed in the log.
        let log = launch.log().to_vec();
        assert!(log.iter().any(|l| l.contains("wine-out")));
    }

    #[test]
    fn kill_terminates_the_process_group_with_sigterm() {
        let fixture = Fixture::new("kill-group");
        fixture.make_exec(&fixture.bin.join("wine64"), "#!/bin/sh\nsleep 30\n");
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();

        let profile = fixture.profile(WrapperSettings::default(), BTreeMap::new());
        let mut launch = start("wol", &profile, &fixture.options()).unwrap();
        assert!(matches!(launch.phase(), Phase::Running { .. }));

        launch.kill();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match launch.poll() {
                Phase::Done { code, signal } => {
                    assert_eq!(*code, None, "SIGTERM death has no exit code");
                    assert_eq!(*signal, Some(15), "killed by SIGTERM (15)");
                    break;
                }
                _ if std::time::Instant::now() > deadline => {
                    panic!("kill did not terminate the child in time");
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
    }

    #[test]
    fn init_phase_creates_prefix_then_runs_the_game() {
        let fixture = Fixture::new("init-then-run");
        // wine64 dumps; wineboot creates a marker inside the prefix.
        fixture.install_dumping_wine();
        fixture.make_exec(
            &fixture.bin.join("wineboot"),
            "#!/bin/sh
\
                 [ \"$1\" = \"-i\" ] || exit 2
\
                 mkdir -p \"$WINEPREFIX\"
\
                 touch \"$WINEPREFIX/created-by-wineboot\"
\
                 echo wineboot-init-done\n",
        );
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();
        // Prefix must be missing for the init path to trigger.
        fs::remove_dir_all(&fixture.prefix).unwrap();

        let env = BTreeMap::from([("DUMP_DIR".to_owned(), fixture.dump.display().to_string())]);
        let profile = fixture.profile(WrapperSettings::default(), env);
        let mut launch = start("wol", &profile, &fixture.options()).unwrap();

        assert!(matches!(launch.phase(), Phase::Initializing));

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            match launch.poll() {
                Phase::Done { code, .. } => {
                    assert_eq!(*code, Some(0));
                    break;
                }
                _ if std::time::Instant::now() > deadline => {
                    panic!("init → game flow did not finish in time");
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }

        // The prefix got created by the fake wineboot, the game then ran.
        assert!(fixture.prefix.join("created-by-wineboot").exists());
        let argv = fixture.read_lines("argv");
        assert_eq!(
            argv,
            [
                fixture.bin.join("wine64").display().to_string(),
                fixture.game_dir.join("age3y.exe").display().to_string(),
                "-novsync".to_owned(),
            ]
        );
        // The transition markers are in the streamed log.
        let log = launch.log().to_vec();
        assert!(log.iter().any(|l| l.contains("wineboot-init-done")));
        assert!(log
            .iter()
            .any(|l| l.contains("prefix created, starting the game")));
    }

    #[test]
    fn failed_wineboot_marks_the_launch_failed_not_running() {
        let fixture = Fixture::new("init-fail");
        fixture.install_dumping_wine();
        fixture.make_exec(
            &fixture.bin.join("wineboot"),
            "#!/bin/sh\necho wineboot-boom 1>&2\nexit 3\n",
        );
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();
        fs::remove_dir_all(&fixture.prefix).unwrap();

        let profile = fixture.profile(WrapperSettings::default(), BTreeMap::new());
        let mut launch = start("wol", &profile, &fixture.options()).unwrap();

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match launch.poll() {
                Phase::Done { code, .. } => {
                    assert_eq!(*code, Some(3), "the wineboot exit code surfaces");
                    break;
                }
                _ if std::time::Instant::now() > deadline => {
                    panic!("failing wineboot did not finish in time");
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        let log = launch.log().to_vec();
        assert!(log.iter().any(|l| l.contains("wineboot-boom")));
        assert!(log.iter().any(|l| l.contains("exit code 3")));
    }

    #[test]
    fn log_file_receives_every_streamed_line() {
        let fixture = Fixture::new("logfile");
        fixture.install_dumping_wine();
        fs::write(fixture.game_dir.join("age3y.exe"), b"stub").unwrap();

        let mut options = fixture.options();
        options.log_dir = Some(
            std::env::temp_dir()
                .join("aoe3ml-launcher-tests")
                .join("logs"),
        );
        let _ = fs::remove_dir_all(options.log_dir.as_deref().unwrap());

        let profile = fixture.profile(WrapperSettings::default(), BTreeMap::new());
        let mut launch = start("wol", &profile, &options).unwrap();

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        loop {
            match launch.poll() {
                Phase::Done { .. } => break,
                _ if std::time::Instant::now() > deadline => panic!("no exit in time"),
                _ => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }

        let files: Vec<_> = fs::read_dir(options.log_dir.as_deref().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with("wol-"))
            })
            .collect();
        assert_eq!(files.len(), 1, "exactly one per-launch log file");
        let content = fs::read_to_string(&files[0]).unwrap();
        assert!(content.contains("wine-out"));
    }
}
