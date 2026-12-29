//! Running the roadmap CLI, the only way the GUI reads and writes a roadmap.
//! One runner serves every command; `export` and `write` are thin wrappers.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::Value;
use wait_timeout::ChildExt;

use crate::snapshot::{SCHEMA, Snapshot};

/// How long a command may run before it is killed.
pub const TIMEOUT: Duration = Duration::from_secs(30);

/// How long `--version` may take when the GUI asks why `export` failed.
pub const VERSION_TIMEOUT: Duration = Duration::from_secs(10);

/// The release that added `roadmap export`, the GUI's only way to read a
/// roadmap. Below it nothing loads.
pub const EXPORT_FROM: (u64, u64, u64) = (3, 0, 0);

/// Whether `version` is older than `floor`; one that won't parse is too.
pub fn below(version: &str, floor: (u64, u64, u64)) -> bool {
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|p| p.parse::<u64>().ok());
    let triple = (parts.next().flatten(), parts.next().flatten(), parts.next().flatten());
    match triple {
        (Some(a), Some(b), Some(c)) => (a, b, c) < floor,
        _ => true,
    }
}

/// The parts of the environment that decide which CLI runs, passed in as a
/// value so tests never read or set the process environment.
#[derive(Debug, Clone, Default)]
pub struct Env {
    /// `--cli` on the command line, else `ROADMAP_CLI`.
    pub cli_override: Option<String>,
    /// Whether `cli_override` came from `ROADMAP_CLI`, not `--cli`.
    pub override_from_env: bool,
    pub path: Option<OsString>,
    pub cwd: PathBuf,
}

impl Env {
    pub fn from_process(cli_flag: Option<String>) -> Env {
        let (cli_override, override_from_env) = pick_override(cli_flag, std::env::var("ROADMAP_CLI").ok());
        Env {
            cli_override,
            override_from_env,
            path: std::env::var_os("PATH"),
            cwd: std::env::current_dir().unwrap_or_default(),
        }
    }
}

/// `--cli`, else `ROADMAP_CLI`, a blank one counting as none; and whether
/// it is the variable.
fn pick_override(flag: Option<String>, var: Option<String>) -> (Option<String>, bool) {
    let given = |s: &Option<String>| s.as_ref().is_some_and(|s| !s.trim().is_empty());
    if given(&flag) {
        (flag, false)
    } else if given(&var) {
        (var, true)
    } else {
        (None, false)
    }
}

/// A CLI to run: a program and the arguments that come before the command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// How the status bar names it.
    pub label: String,
    pub found: Found,
}

/// How the CLI was found, for saying so when it doesn't answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// `--cli`.
    Flag,
    /// `ROADMAP_CLI`.
    EnvVar,
    /// `roadmap` on PATH, which hands off to a copy the repo pins.
    Path,
    /// `npx --no -- roadmap`, the nearest copy in a node_modules.
    Npx,
}

/// Which CLI to run: the override; else `roadmap` on PATH, which hands off
/// to a copy the repo pins; else `npx --no -- roadmap`, for a repo that has
/// it as a dev dependency. `Err` lists what was tried.
pub fn resolve(env: &Env) -> Result<Cli, Vec<String>> {
    let find = |name: &str| which::which_in(name, env.path.clone(), &env.cwd).ok();
    if let Some(text) = &env.cli_override {
        let words = split_cli(text, cfg!(windows)).map_err(|e| vec![format!("--cli {text:?}: {e}")])?;
        let (first, rest) = words.split_first().ok_or_else(|| vec!["--cli is empty".to_string()])?;
        let program = if is_path(first, cfg!(windows)) {
            PathBuf::from(first)
        } else {
            find(first).unwrap_or_else(|| first.into())
        };
        return Ok(Cli {
            program,
            args: rest.to_vec(),
            label: text.clone(),
            found: if env.override_from_env {
                Found::EnvVar
            } else {
                Found::Flag
            },
        });
    }
    if let Some(program) = find("roadmap") {
        return Ok(Cli {
            label: "roadmap".into(),
            program,
            args: vec![],
            found: Found::Path,
        });
    }
    if let Some(program) = find("npx") {
        return Ok(Cli {
            label: "npx --no -- roadmap".into(),
            program,
            args: vec!["--no".into(), "--".into(), "roadmap".into()],
            found: Found::Npx,
        });
    }
    Err(vec![
        "roadmap on PATH".into(),
        "npx on PATH, to run npx --no -- roadmap".into(),
    ])
}

/// `--cli`'s words. Shell rules, except on Windows, where a backslash is a
/// path separator and not an escape: `"C:\Program Files\nodejs\node.exe"
/// cli\bin\roadmap.js` is two words, quotes grouping and dropped.
fn split_cli(text: &str, windows: bool) -> Result<Vec<String>, String> {
    if !windows {
        return shell_words::split(text).map_err(|e| e.to_string());
    }
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    for c in text.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.get_or_insert_default().push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (None, c) => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return Err("missing closing quote".into());
    }
    words.extend(word);
    Ok(words)
}

/// Whether `--cli`'s program is a path to run as it is, not a name to find
/// on PATH.
fn is_path(program: &str, windows: bool) -> bool {
    program.contains('/') || windows && (program.contains('\\') || program.as_bytes().get(1) == Some(&b':'))
}

/// What a command printed, kept word for word.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawOutput {
    pub command: String,
    /// None when it was killed or ended by a signal.
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
}

/// Why a command didn't run or didn't answer usefully. Each keeps what the
/// CLI printed so the GUI can show it word for word, and none is a guess.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    /// No CLI was found, or the one named couldn't be started.
    Missing { tried: Vec<String> },
    /// A schema-1 document with `ok: false`. `stderr` is kept for `crash`,
    /// whose stack trace goes there.
    Refused {
        rule: String,
        message: String,
        warnings: Vec<String>,
        stderr: Option<String>,
        /// A refused write's problems, each with the items it names; empty
        /// for any other failure.
        problems: Vec<RefusalProblem>,
    },
    /// A document with a schema this GUI doesn't read.
    UnsupportedSchema { schema: Box<Value>, raw: RawOutput },
    /// stdout isn't one JSON document: a CLI from before the schema, npx
    /// without the package, or a crash before any output. `export` adds
    /// what the same CLI says its version is.
    NoJson { raw: RawOutput, asked: Option<Box<Asked>> },
    /// Killed after the timeout.
    TimedOut { raw: RawOutput, after: Duration },
    /// A schema-1 `ok` document that isn't the snapshot.
    BadSnapshot { error: String, raw: RawOutput },
}

/// What `--version` said when `export` got no JSON, and how that CLI was
/// found.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub found: Found,
    pub label: String,
    /// The version it printed, if it ran and printed one.
    pub version: Option<String>,
    /// `--version`'s own output; None when it couldn't start.
    pub raw: Option<RawOutput>,
}

/// One problem of a refused write, as `rule: "refused"` lists them.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(default)]
pub struct RefusalProblem {
    pub rule: String,
    pub message: String,
    pub path: Option<String>,
    /// The item the problem sits on.
    pub id: Option<String>,
    /// Other items it names.
    pub ids: Vec<String>,
    /// The line in `path`, when the CLI knows it.
    pub line: Option<u32>,
}

/// Run `cli args...` in `cwd`, writing `stdin` to it when given (else stdin
/// is null, so nothing can prompt). stdout
/// and stderr are read on their own threads so a big answer can't fill a
/// pipe; and after `timeout` the whole process tree is killed (see `Tree`), since `npx`
/// or a shell leaves children behind. The readers are then not waited for,
/// because a grandchild may still hold the pipes.
pub fn run(cli: &Cli, args: &[&str], stdin: Option<&str>, cwd: &Path, timeout: Duration) -> Result<RawOutput, Problem> {
    let command = std::iter::once(cli.program.display().to_string())
        .chain(cli.args.iter().cloned())
        .chain(args.iter().map(|a| a.to_string()))
        .map(|w| shell_words::quote(&w).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    let mut cmd = Command::new(&cli.program);
    cmd.args(&cli.args)
        .args(args)
        .current_dir(cwd)
        .stdin(if stdin.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        // The GUI has no console, so each console program it starts (node,
        // npx.cmd, roadmap.cmd) would open a window of its own.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = spawn(&mut cmd).map_err(|e| Problem::Missing {
        tried: vec![format!("{command}: {e}")],
    })?;
    // Held until the run is over: on Windows, closing it ends what is left.
    let tree = Tree::of(&child);
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // From a thread, so a CLI that never reads can't block us; dropping
        // the pipe closes it, which ends the CLI's read.
        let text = text.to_string();
        thread::spawn(move || {
            use std::io::Write;
            let _ = pipe.write_all(text.as_bytes());
        });
    }
    let out = reader(child.stdout.take());
    let err = reader(child.stderr.take());
    let waited = child.wait_timeout(timeout).map_err(|e| Problem::Missing {
        tried: vec![format!("{command}: {e}")],
    })?;
    let (status, timed_out, grace) = match waited {
        Some(status) => (status.code(), false, Duration::from_secs(5)),
        None => {
            tree.kill(&mut child);
            let _ = child.wait();
            (None, true, Duration::from_millis(200))
        }
    };
    Ok(RawOutput {
        command,
        status,
        stdout: out.recv_timeout(grace).unwrap_or_default(),
        stderr: err.recv_timeout(grace).unwrap_or_default(),
        timed_out,
    })
}

/// Spawn, retrying briefly on ETXTBSY ("Text file busy"). Linux refuses to
/// exec a file while any process holds it open for writing, which happens
/// for a moment when the CLI was just written: by npm reinstalling it, or by
/// a test writing a fake CLI while another thread forks a child that
/// inherits the write handle until its own exec.
fn spawn(cmd: &mut Command) -> std::io::Result<std::process::Child> {
    const ETXTBSY: i32 = 26;
    let mut attempts = 0;
    loop {
        match cmd.spawn() {
            Err(e) if e.raw_os_error() == Some(ETXTBSY) && attempts < 20 => {
                attempts += 1;
                thread::sleep(Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

fn reader(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    if let Some(mut pipe) = pipe {
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
        });
    }
    rx
}

/// A CLI run and everything it starts, so a timeout ends all of it: `npx`
/// or a `.cmd` shim leaves `node` behind when only the direct child dies.
/// On Unix that is the child's process group; on Windows a job object,
/// set to end its processes when its last handle closes, so they also end
/// when the GUI exits mid-run.
struct Tree {
    #[cfg(windows)]
    job: Option<job::Job>,
}

impl Tree {
    #[cfg_attr(not(windows), allow(unused_variables))]
    fn of(child: &std::process::Child) -> Tree {
        Tree {
            #[cfg(windows)]
            job: job::Job::of(child),
        }
    }

    fn kill(&self, child: &mut std::process::Child) {
        #[cfg(unix)]
        {
            // The child leads its own group (process_group(0)), so -pid is the group.
            // SAFETY: kill() has no memory effects; a stale pid is at worst ESRCH.
            unsafe {
                libc::kill(-(child.id() as i32), libc::SIGKILL);
            }
        }
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.kill();
        }
        let _ = child.kill();
    }
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject,
        TerminateJobObject,
    };

    /// A job holding one CLI run. A process the child starts joins it, so
    /// ending the job ends the tree. The child is assigned just after it
    /// starts, before a shim has had time to start `node`.
    pub struct Job(HANDLE);

    impl Job {
        pub fn of(child: &std::process::Child) -> Option<Job> {
            // SAFETY: Win32 calls on a job this function creates and owns,
            // and on the child's process handle, which outlives the call;
            // `info` is a zeroed plain-data struct of the size passed.
            unsafe {
                let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                if handle.is_null() {
                    return None;
                }
                let job = Job(handle);
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let set = SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const core::ffi::c_void,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                if set == 0 || AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0 {
                    return None;
                }
                Some(job)
            }
        }

        pub fn kill(&self) {
            // SAFETY: the job handle is open until drop.
            unsafe {
                TerminateJobObject(self.0, 1);
            }
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: closing the handle this Job owns, once. Being the
            // last handle, it ends whatever the run left running.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    // SAFETY: a job handle can be used from any thread.
    unsafe impl Send for Job {}
}

/// The envelope every `--json` answer has, from stdout alone: `Ok` with the
/// document for schema 1 and `ok: true`, else the problem.
pub fn document(raw: RawOutput, timeout: Duration) -> Result<Value, Problem> {
    if raw.timed_out {
        return Err(Problem::TimedOut { raw, after: timeout });
    }
    let doc: Value = match serde_json::from_str(raw.stdout.trim()) {
        Ok(doc @ Value::Object(_)) => doc,
        _ => return Err(Problem::NoJson { raw, asked: None }),
    };
    let Some(schema) = doc.get("schema").cloned() else {
        return Err(Problem::NoJson { raw, asked: None });
    };
    if schema.as_i64() != Some(SCHEMA) {
        return Err(Problem::UnsupportedSchema {
            schema: Box::new(schema),
            raw,
        });
    }
    if doc.get("ok") == Some(&Value::Bool(true)) {
        return Ok(doc);
    }
    let text = |key: &str| doc.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let rule = text("rule");
    let warnings = doc
        .get("warnings")
        .and_then(Value::as_array)
        .map(|w| w.iter().filter_map(|v| v.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let stderr = (rule == "crash").then(|| raw.stderr.clone());
    let problems = doc
        .get("problems")
        .and_then(|p| serde_json::from_value(p.clone()).ok())
        .unwrap_or_default();
    Err(Problem::Refused {
        message: text("message"),
        rule,
        warnings,
        stderr,
        problems,
    })
}

/// `export` for the roadmap at `dir`, run from its parent so that a hand-off
/// to a pinned copy and npx both resolve from the repo.
pub fn export(cli: &Cli, dir: &Path, timeout: Duration) -> Result<Snapshot, Problem> {
    let cwd = dir.parent().unwrap_or(dir);
    let dir_arg = dir.display().to_string();
    let raw = run(cli, &["export", "--dir", &dir_arg], None, cwd, timeout)?;
    let doc = match document(raw.clone(), timeout) {
        Err(Problem::NoJson { raw, .. }) => {
            return Err(Problem::NoJson {
                raw,
                asked: Some(Box::new(ask_version(cli, cwd, VERSION_TIMEOUT))),
            });
        }
        doc => doc?,
    };
    serde_json::from_value(doc).map_err(|e| Problem::BadSnapshot {
        error: e.to_string(),
        raw,
    })
}

/// `cli --version`, run from `cwd` so it reaches the same copy a hand-off
/// or npx did. Any failure only means no version.
fn ask_version(cli: &Cli, cwd: &Path, timeout: Duration) -> Asked {
    let raw = run(cli, &["--version"], None, cwd, timeout).ok();
    Asked {
        found: cli.found,
        label: cli.label.clone(),
        version: raw.as_ref().and_then(version_of),
        raw,
    }
}

/// The version in `roadmap X.Y.Z` (`roadmap.py X.Y.Z` before 2.0.0) on
/// stdout of a run that exited 0. Nothing else counts: npm's errors and
/// notices name versions of other packages.
fn version_of(raw: &RawOutput) -> Option<String> {
    if raw.timed_out || raw.status != Some(0) {
        return None;
    }
    raw.stdout.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let (Some("roadmap" | "roadmap.py"), Some(version), None) = (words.next(), words.next(), words.next()) else {
            return None;
        };
        let core = version.split_once('-').map_or(version, |(core, _)| core);
        let parts: Vec<&str> = core.split('.').collect();
        (parts.len() == 3
            && parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())))
        .then(|| version.to_string())
    })
}

/// `check --json` for the roadmap at `dir`, run like `export`: its
/// problems, empty when it passes. A refusal other than check's own (a
/// crash, a usage error from an older CLI) is the check failing to run.
pub fn check(cli: &Cli, dir: &Path, timeout: Duration) -> Result<Vec<RefusalProblem>, Problem> {
    let cwd = dir.parent().unwrap_or(dir);
    let dir_arg = dir.display().to_string();
    let raw = run(cli, &["check", "--dir", &dir_arg, "--json"], None, cwd, timeout)?;
    match document(raw, timeout) {
        Ok(_) => Ok(vec![]),
        Err(Problem::Refused { rule, problems, .. }) if rule == "check" => Ok(problems),
        Err(problem) => Err(problem),
    }
}

/// A write command (`move`, `split`, `close`) for the roadmap at `dir`,
/// with `--dir` and `--json` added, run from its parent like `export`. The
/// exit status comes back beside the document, for the refusal dialog.
pub fn write(
    cli: &Cli,
    dir: &Path,
    args: &[String],
    stdin: Option<&str>,
    timeout: Duration,
) -> (Option<i32>, Result<Value, Problem>) {
    let cwd = dir.parent().unwrap_or(dir);
    let dir_arg = dir.display().to_string();
    let mut all: Vec<&str> = args.iter().map(String::as_str).collect();
    all.extend(["--dir", &dir_arg, "--json"]);
    match run(cli, &all, stdin, cwd, timeout) {
        Ok(raw) => (raw.status, document(raw, timeout)),
        Err(problem) => (None, Err(problem)),
    }
}

/// The real CLI, for the tests that run it: `ROADMAP_CLI` and nothing else,
/// never a `roadmap` found on PATH. Those tests are ignored, so a plain
/// `cargo test` doesn't get here.
#[cfg(test)]
pub(crate) fn real_cli() -> Cli {
    let text = std::env::var("ROADMAP_CLI").ok().filter(|s| !s.trim().is_empty());
    let text = text.expect(
        "set ROADMAP_CLI to run this test, with an absolute path, e.g. \"node /repo/cli/bin/roadmap.js\": \
         export runs from the roadmap's parent folder",
    );
    let env = Env {
        cli_override: Some(text),
        override_from_env: false,
        path: std::env::var_os("PATH"),
        cwd: env!("CARGO_MANIFEST_DIR").into(),
    };
    resolve(&env).unwrap()
}

/// What runs on every platform: `--cli`'s words and paths.
#[cfg(test)]
mod portable_tests {
    use super::*;

    #[test]
    fn on_windows_a_backslash_is_part_of_a_path() {
        let words = split_cli(r#""C:\Program Files\nodejs\node.exe" cli\bin\roadmap.js --x"#, true).unwrap();
        assert_eq!(
            words,
            [r"C:\Program Files\nodejs\node.exe", r"cli\bin\roadmap.js", "--x"]
        );
        assert_eq!(split_cli("node 'a b'  \"\"", true).unwrap(), ["node", "a b", ""]);
        assert!(split_cli("node \"open", true).is_err());
        // Elsewhere, shell rules.
        assert_eq!(split_cli(r"a\ b c", false).unwrap(), ["a b", "c"]);
    }

    #[test]
    fn the_flag_wins_over_the_variable_and_blank_is_none() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(pick_override(s("a"), s("b")), (s("a"), false));
        assert_eq!(pick_override(None, s("b")), (s("b"), true));
        assert_eq!(pick_override(s(" "), s("b")), (s("b"), true));
        assert_eq!(pick_override(None, s("  ")), (None, false));
    }

    fn printed(status: Option<i32>, stdout: &str, stderr: &str) -> Option<String> {
        version_of(&RawOutput {
            status,
            stdout: stdout.into(),
            stderr: stderr.into(),
            ..RawOutput::default()
        })
    }

    #[test]
    fn only_a_roadmap_version_line_on_a_clean_exit_is_a_version() {
        assert_eq!(printed(Some(0), "roadmap 2.0.1\n", "").as_deref(), Some("2.0.1"));
        assert_eq!(printed(Some(0), "roadmap.py 1.5.0\n", "").as_deref(), Some("1.5.0"));
        assert_eq!(
            printed(Some(0), "roadmap 3.2.0-rc.1\n", "").as_deref(),
            Some("3.2.0-rc.1")
        );
        // npm's notices go to stderr and don't count.
        let notice = "npm notice New major version of npm available! 10.9.2 -> 11.0.0\n";
        assert_eq!(printed(Some(0), "roadmap 2.0.1\n", notice).as_deref(), Some("2.0.1"));
        // npx without the package names some other roadmap's version.
        let canceled = "npm error npx canceled due to missing packages and no YES option: [\"roadmap@1.0.4\"]\n";
        assert_eq!(printed(Some(1), "", canceled), None);
        assert_eq!(printed(Some(1), "roadmap 2.0.1\n", ""), None);
        assert_eq!(printed(Some(0), "npm 11.0.0\n", ""), None);
        assert_eq!(printed(Some(0), "roadmap 2.0\n", ""), None);
        assert_eq!(printed(Some(0), "roadmap 2.0.1 extra\n", ""), None);
        assert_eq!(printed(None, "roadmap 2.0.1\n", ""), None);
    }

    #[test]
    fn below_compares_releases_and_an_unparsed_version_is_below() {
        assert!(below("2.0.1", EXPORT_FROM));
        assert!(!below("3.0.0", EXPORT_FROM));
        assert!(!below("3.0.0-rc.1", EXPORT_FROM));
        assert!(!below("10.0.0", EXPORT_FROM));
        assert!(below("nonsense", EXPORT_FROM));
    }

    #[test]
    fn a_path_is_run_as_it_is_and_a_name_is_looked_up() {
        assert!(is_path("./bin/roadmap", false));
        assert!(!is_path("node", false));
        assert!(!is_path(r"bin\roadmap", false), "a backslash is no separator on Unix");
        assert!(is_path(r"bin\roadmap.cmd", true));
        assert!(is_path(r"C:node.exe", true));
        assert!(is_path("C:/tools/node.exe", true));
        assert!(!is_path("node", true));
    }
}

/// Fake CLIs as `.cmd` files, run by Windows CI: the shims npm installs are
/// `.cmd` files too. Each test needs `node` on PATH, as the runners have.
#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;
    use std::fs;

    fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, format!("@echo off\r\n{}\r\n", body.replace('\n', "\r\n"))).unwrap();
        path
    }

    fn cli(program: PathBuf) -> Cli {
        Cli {
            label: program.display().to_string(),
            program,
            args: vec![],
            found: Found::Flag,
        }
    }

    #[test]
    fn a_cmd_shim_found_on_path_gets_its_arguments_word_for_word() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir(&bin).unwrap();
        // The shape of npm's shim: node on a script beside it, with %*.
        fs::write(
            bin.join("args.js"),
            "console.log(JSON.stringify(process.argv.slice(2)))",
        )
        .unwrap();
        fake(&bin, "roadmap.cmd", r#"node "%~dp0\args.js" %*"#);
        let env = Env {
            cli_override: None,
            override_from_env: false,
            path: Some(bin.clone().into_os_string()),
            cwd: tmp.path().into(),
        };
        let found = resolve(&env).unwrap();
        assert_eq!(found.label, "roadmap");
        let args = ["split", "a b", r#"say "hi""#, "100%", "this & that", "a^b", "#54"];
        let raw = run(&found, &args, None, tmp.path(), TIMEOUT).unwrap();
        assert_eq!(raw.status, Some(0), "{raw:?}");
        let got: Vec<String> = serde_json::from_str(raw.stdout.trim()).unwrap();
        assert_eq!(got, args);
    }

    #[test]
    fn stdin_reaches_a_cmd_shim() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("echo.js"),
            "let s='';process.stdin.on('data',d=>s+=d).on('end',()=>console.log(JSON.stringify(s)))",
        )
        .unwrap();
        let program = fake(tmp.path(), "roadmap.cmd", r#"node "%~dp0\echo.js""#);
        let raw = run(&cli(program), &[], Some("a note\non two lines"), tmp.path(), TIMEOUT).unwrap();
        let got: String = serde_json::from_str(raw.stdout.trim()).unwrap();
        assert_eq!(got, "a note\non two lines");
    }

    #[test]
    fn a_timeout_ends_the_node_a_cmd_shim_started() {
        let tmp = tempfile::tempdir().unwrap();
        let marker = tmp.path().join("late");
        // node writes the marker after 3 s; the run times out after 1 s.
        fs::write(
            tmp.path().join("late.js"),
            "setTimeout(()=>require('fs').writeFileSync(process.argv[2],'x'),3000)",
        )
        .unwrap();
        let program = fake(tmp.path(), "roadmap.cmd", r#"node "%~dp0\late.js" %1"#);
        let raw = run(
            &cli(program),
            &[&marker.display().to_string()],
            None,
            tmp.path(),
            Duration::from_secs(1),
        )
        .unwrap();
        assert!(raw.timed_out);
        std::thread::sleep(Duration::from_secs(4));
        assert!(!marker.exists(), "node outlived the timeout");
    }

    #[test]
    fn a_cmd_shim_too_old_for_export_is_named_by_its_version() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("roadmap");
        fs::create_dir(&dir).unwrap();
        let body = "if \"%1\"==\"--version\" (\necho roadmap 2.0.1\nexit /b 0\n)\n\
                    echo roadmap: error: argument command: invalid choice: 'export' 1>&2\nexit /b 2";
        let program = fake(tmp.path(), "roadmap.cmd", body);
        let problem = export(&cli(program), &dir, TIMEOUT).unwrap_err();
        let (headline, _) = crate::ui::describe(&problem);
        assert!(
            headline.starts_with("--cli runs roadmap 2.0.1; the GUI needs 3.0.0"),
            "{headline}"
        );
    }

    #[test]
    fn a_missing_program_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let problem = run(&cli(tmp.path().join("nope.exe")), &[], None, tmp.path(), TIMEOUT).unwrap_err();
        assert!(matches!(problem, Problem::Missing { tried } if tried[0].contains("nope")));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// A fake CLI: a shell script that ignores its arguments.
    fn fake(dir: &Path, name: &str, script: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn cli(program: PathBuf) -> Cli {
        Cli {
            label: program.display().to_string(),
            program,
            args: vec![],
            found: Found::Flag,
        }
    }

    fn answer(script: &str) -> Result<Value, Problem> {
        let tmp = tempfile::tempdir().unwrap();
        let raw = run(
            &cli(fake(tmp.path(), "roadmap", script)),
            &["export"],
            None,
            tmp.path(),
            TIMEOUT,
        )?;
        document(raw, TIMEOUT)
    }

    #[test]
    fn resolve_prefers_the_override_then_roadmap_then_npx() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        fs::create_dir(&bin).unwrap();
        let env = |over: Option<&str>| Env {
            cli_override: over.map(String::from),
            override_from_env: false,
            path: Some(bin.clone().into_os_string()),
            cwd: tmp.path().into(),
        };

        assert!(resolve(&env(None)).is_err());
        let npx = fake(&bin, "npx", "");
        assert_eq!(resolve(&env(None)).unwrap().args, ["--no", "--", "roadmap"]);
        assert_eq!(resolve(&env(None)).unwrap().program, npx);
        let roadmap = fake(&bin, "roadmap", "");
        assert_eq!(
            resolve(&env(None)).unwrap(),
            Cli {
                program: roadmap,
                args: vec![],
                label: "roadmap".into(),
                found: Found::Path,
            }
        );
        assert_eq!(resolve(&env(None)).unwrap().found, Found::Path);

        let over = resolve(&env(Some("node '/a b/roadmap.js' --x"))).unwrap();
        assert_eq!(over.args, ["/a b/roadmap.js", "--x"]);
        assert_eq!(over.label, "node '/a b/roadmap.js' --x");
        assert_eq!(over.found, Found::Flag);
        let from_var = Env {
            override_from_env: true,
            ..env(Some("node roadmap.js"))
        };
        assert_eq!(resolve(&from_var).unwrap().found, Found::EnvVar);
        assert_eq!(
            resolve(&env(Some("./bin/roadmap"))).unwrap().program,
            PathBuf::from("./bin/roadmap")
        );
        assert!(resolve(&env(Some("'unclosed"))).is_err());
    }

    #[test]
    fn a_schema_1_document_is_ok() {
        let doc = answer(r#"echo '{"schema": 1, "ok": true, "warnings": [], "items": []}'"#).unwrap();
        assert_eq!(doc["items"], Value::Array(vec![]));
    }

    #[test]
    fn another_schema_is_unsupported() {
        let problem = answer(r#"echo '{"schema": 2, "ok": true}'"#).unwrap_err();
        assert!(matches!(problem, Problem::UnsupportedSchema { schema, .. } if *schema == 2));
    }

    #[test]
    fn a_refusal_keeps_its_words_and_a_crash_its_stack() {
        let problem = answer(r#"echo '{"schema": 1, "ok": false, "warnings": ["w"], "rule": "no-roadmap", "message": "no roadmap at x"}'"#).unwrap_err();
        assert_eq!(
            problem,
            Problem::Refused {
                rule: "no-roadmap".into(),
                message: "no roadmap at x".into(),
                warnings: vec!["w".into()],
                stderr: None,
                problems: vec![],
            }
        );
        let crash = answer(r#"echo '{"schema": 1, "ok": false, "warnings": [], "rule": "crash", "message": "boom"}'; echo 'at foo.js:1' >&2; exit 1"#).unwrap_err();
        assert!(matches!(crash, Problem::Refused { stderr: Some(s), .. } if s == "at foo.js:1\n"));
    }

    #[test]
    fn a_cli_from_before_the_schema_answers_without_json() {
        // What roadmap 2.2.0 prints for `export`: a usage error on stderr, exit 2.
        let script = "echo 'usage: roadmap [-h] [--version] command ...' >&2\necho \"roadmap: error: argument command: invalid choice: 'export'\" >&2\nexit 2";
        let Err(Problem::NoJson { raw, asked: None }) = answer(script) else {
            panic!("expected NoJson")
        };
        assert_eq!(raw.status, Some(2));
        assert_eq!(raw.stdout, "");
        assert!(raw.stderr.contains("invalid choice: 'export'"), "{}", raw.stderr);
        assert!(raw.command.ends_with("roadmap export"), "{}", raw.command);
    }

    #[test]
    fn a_hung_cli_is_killed_with_its_children() {
        let tmp = tempfile::tempdir().unwrap();
        let program = fake(tmp.path(), "roadmap", "echo started\nsleep 30 &\nsleep 30");
        let begun = std::time::Instant::now();
        let raw = run(&cli(program), &[], None, tmp.path(), Duration::from_secs(1)).unwrap();
        assert!(begun.elapsed() < Duration::from_secs(5), "took {:?}", begun.elapsed());
        assert!(raw.timed_out);
        assert!(matches!(
            document(raw, Duration::from_secs(1)),
            Err(Problem::TimedOut { .. })
        ));
    }

    #[test]
    fn a_timeout_ends_what_the_cli_started() {
        let tmp = tempfile::tempdir().unwrap();
        let marker = tmp.path().join("late");
        // A grandchild writes the marker after 3 s; the run times out after 1 s.
        let program = fake(tmp.path(), "roadmap", "(sleep 3; touch \"$1\") &\nwait");
        let raw = run(
            &cli(program),
            &[&marker.display().to_string()],
            None,
            tmp.path(),
            Duration::from_secs(1),
        )
        .unwrap();
        assert!(raw.timed_out);
        std::thread::sleep(Duration::from_secs(4));
        assert!(!marker.exists(), "the grandchild outlived the timeout");
    }

    #[test]
    fn a_missing_program_is_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let problem = run(&cli(tmp.path().join("nope")), &[], None, tmp.path(), TIMEOUT).unwrap_err();
        assert!(matches!(problem, Problem::Missing { tried } if tried[0].contains("nope")));
    }

    #[test]
    fn export_runs_from_the_roadmaps_parent_and_parses_the_snapshot() {
        let tmp = tempfile::tempdir().unwrap();
        // `pwd` resolves symlinks, and macOS's temp folder is one
        // (/var -> /private/var), so compare against the resolved path.
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("roadmap");
        fs::create_dir(&dir).unwrap();
        let script = r#"echo "{\"schema\": 1, \"ok\": true, \"warnings\": [], \"dir\": \"$(pwd)|$*\"}""#;
        let snapshot = export(&cli(fake(&root, "fake-cli", script)), &dir, TIMEOUT).unwrap();
        let parent = root.display().to_string();
        assert_eq!(snapshot.dir, format!("{parent}|export --dir {}", dir.display()));
    }

    #[test]
    fn a_write_passes_stdin_and_adds_dir_and_json() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("roadmap");
        fs::create_dir(&dir).unwrap();
        // Echo the arguments and stdin back inside the document.
        let script = r#"note=$(cat); printf '{"schema": 1, "ok": true, "args": "%s", "note": "%s"}' "$*" "$note""#;
        let program = fake(&root, "fake-cli", script);
        let args = vec!["close".to_string(), "a".into(), "--note".into(), "-".into()];
        let (status, doc) = write(&cli(program), &dir, &args, Some("Gone."), TIMEOUT);
        let doc = doc.unwrap();
        assert_eq!(status, Some(0));
        assert_eq!(doc["args"], format!("close a --note - --dir {} --json", dir.display()));
        assert_eq!(doc["note"], "Gone.");
    }

    #[test]
    fn a_refused_write_keeps_its_problems() {
        let script = r#"echo '{"schema": 1, "ok": false, "warnings": [], "rule": "refused", "message": "move x would break the roadmap", "problems": [{"path": "items/b.md", "id": "b", "rule": "depends", "line": null, "message": "b would come before x", "ids": ["x"]}]}'; exit 1"#;
        let Err(Problem::Refused { rule, problems, .. }) = answer(script) else {
            panic!("expected a refusal")
        };
        assert_eq!(rule, "refused");
        assert_eq!(
            problems,
            [RefusalProblem {
                rule: "depends".into(),
                message: "b would come before x".into(),
                path: Some("items/b.md".into()),
                id: Some("b".into()),
                ids: vec!["x".into()],
                line: None,
            }]
        );
    }

    fn checked(script: &str) -> Result<Vec<RefusalProblem>, Problem> {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("roadmap");
        fs::create_dir(&dir).unwrap();
        check(&cli(fake(tmp.path(), "fake-cli", script)), &dir, TIMEOUT)
    }

    #[test]
    fn check_reads_its_problems_with_their_lines() {
        let script = r#"echo '{"schema": 1, "ok": false, "warnings": [], "rule": "check", "message": "2 roadmap problem(s)", "open": 1, "archived": 0, "problems": [{"path": "items/f.md", "id": "f", "rule": "links", "line": 9, "message": "links to nope.md", "ids": []}, {"path": "README.md", "id": null, "rule": "generated", "line": null, "message": "stale", "ids": []}]}'; exit 1"#;
        let problems = checked(script).unwrap();
        assert_eq!(problems.len(), 2);
        assert_eq!(problems[0].line, Some(9));
        assert_eq!(problems[0].path.as_deref(), Some("items/f.md"));
        assert_eq!(problems[1].id, None);
    }

    #[test]
    fn a_clean_check_has_no_problems_and_a_crash_is_a_failure() {
        let clean = r#"echo '{"schema": 1, "ok": true, "warnings": [], "open": 1, "archived": 0, "problems": []}'"#;
        assert_eq!(checked(clean).unwrap(), vec![]);
        let crash = r#"echo '{"schema": 1, "ok": false, "warnings": [], "rule": "crash", "message": "boom"}'; exit 2"#;
        assert!(matches!(checked(crash), Err(Problem::Refused { rule, .. }) if rule == "crash"));
        assert!(matches!(
            checked("echo 'usage: roadmap'; exit 2"),
            Err(Problem::NoJson { .. })
        ));
    }

    /// The usage error roadmap 2.x gives `export`, and for `--version`
    /// what `version` says: a script that works as `roadmap` and as `npx`.
    fn old_cli(version: &str) -> String {
        format!(
            "case \" $* \" in *\" --version \"*) {version};; esac\n\
             echo \"roadmap: error: argument command: invalid choice: 'export'\" >&2\nexit 2"
        )
    }

    /// A repo with a roadmap and a bin folder, the fake installed in it as
    /// `name`, and the banner export's failure gives with `env` resolving.
    fn banner(name: &str, script: &str, over: Option<(&str, bool)>) -> (String, String) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let (bin, dir) = (root.join("bin"), root.join("roadmap"));
        fs::create_dir(&bin).unwrap();
        fs::create_dir(&dir).unwrap();
        let program = fake(&bin, name, script);
        let env = Env {
            cli_override: over.map(|(text, _)| text.replace("<fake>", &program.display().to_string())),
            override_from_env: over.is_some_and(|(_, var)| var),
            path: Some(bin.into_os_string()),
            cwd: root.clone(),
        };
        let problem = export(&resolve(&env).unwrap(), &dir, TIMEOUT).unwrap_err();
        let (headline, detail) = crate::ui::describe(&problem);
        assert!(
            !headline.contains("2.3.0") && !detail.contains("2.3.0"),
            "{headline}\n{detail}"
        );
        (headline, detail)
    }

    #[test]
    fn roadmap_on_path_too_old_says_so_and_to_bump_the_pin() {
        let (headline, detail) = banner("roadmap", &old_cli("echo 'roadmap 2.0.1'; exit 0"), None);
        assert_eq!(
            headline,
            "This repo runs roadmap 2.0.1; the GUI needs 3.0.0 or later. Bump the pin: npm install -D \
             simple-agentic-roadmap-skill@3, or if the repo pins none, update the global one: npm install -g \
             simple-agentic-roadmap-skill@3"
        );
        assert!(detail.starts_with("The CLI is roadmap on PATH. A global roadmap runs the copy the repo pins"));
        assert!(detail.contains("roadmap export --dir"), "{detail}");
        assert!(detail.contains("invalid choice: 'export'"), "{detail}");
        assert!(
            detail.contains("roadmap --version\nexit 0\n--- stdout ---\nroadmap 2.0.1"),
            "{detail}"
        );
    }

    #[test]
    fn npx_too_old_says_it_may_be_a_copy_above_the_repo() {
        let (headline, detail) = banner("npx", &old_cli("echo 'roadmap 2.0.1'; exit 0"), None);
        assert!(
            headline.starts_with(
                "npx --no -- roadmap runs roadmap 2.0.1 here; the GUI needs 3.0.0 or later. Pin it in this repo"
            ),
            "{headline}"
        );
        assert!(
            detail.starts_with("No roadmap is on PATH, so the CLI is npx --no -- roadmap"),
            "{detail}"
        );
        assert!(detail.contains("~/package.json"), "{detail}");
        assert!(detail.contains("npx --no -- roadmap --version"), "{detail}");
    }

    #[test]
    fn a_named_cli_too_old_is_named_by_how_it_was_given() {
        let script = old_cli("echo 'roadmap 2.0.1'; exit 0");
        let (headline, detail) = banner("old", &script, Some(("<fake>", false)));
        assert_eq!(
            headline,
            "--cli runs roadmap 2.0.1; the GUI needs 3.0.0 or later. Point it at roadmap 3.0.0 or later"
        );
        assert!(detail.starts_with("The CLI is --cli \""), "{detail}");
        assert!(
            detail.contains("A global roadmap runs the copy the repo pins"),
            "{detail}"
        );
        let (headline, detail) = banner("old", &script, Some(("<fake>", true)));
        assert!(
            headline.starts_with("ROADMAP_CLI runs roadmap 2.0.1; the GUI needs 3.0.0"),
            "{headline}"
        );
        assert!(detail.starts_with("The CLI is ROADMAP_CLI=\""), "{detail}");
    }

    #[test]
    fn without_a_version_the_banner_says_only_that_there_was_no_json() {
        // npx without the package: an npm error naming another roadmap.
        let canceled =
            "echo 'npm error npx canceled due to missing packages and no YES option: [\"roadmap@1.0.4\"]' >&2; exit 1";
        let (headline, detail) = banner("npx", &old_cli(canceled), None);
        assert_eq!(headline, "This CLI didn't answer with JSON schema 1");
        assert!(detail.contains("--version didn't name a version either."), "{detail}");
        assert!(detail.contains("roadmap@1.0.4"), "npm's words are kept: {detail}");
    }

    #[test]
    fn a_new_enough_cli_without_json_is_named_with_its_version() {
        let (headline, _) = banner("roadmap", &old_cli("echo 'roadmap 3.0.0'; exit 0"), None);
        assert_eq!(
            headline,
            "This repo runs roadmap 3.0.0, which didn't answer with JSON schema 1"
        );
    }

    #[test]
    fn version_is_asked_from_where_export_ran() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let dir = root.join("roadmap");
        fs::create_dir(&dir).unwrap();
        let log = root.join("log");
        let script = format!(
            "echo \"$(pwd) $1\" >> '{}'\n{}",
            log.display(),
            old_cli("echo 'roadmap 2.0.1'; exit 0")
        );
        export(&cli(fake(&root, "fake-cli", &script)), &dir, TIMEOUT).unwrap_err();
        let here = root.display();
        assert_eq!(
            fs::read_to_string(&log).unwrap(),
            format!("{here} export\n{here} --version\n")
        );
    }

    #[test]
    fn a_hung_version_is_no_version_and_no_timeout() {
        let tmp = tempfile::tempdir().unwrap();
        let program = fake(tmp.path(), "roadmap", "sleep 30");
        let asked = ask_version(&cli(program), tmp.path(), Duration::from_secs(1));
        assert_eq!(asked.version, None);
        assert!(asked.raw.is_some_and(|r| r.timed_out));
    }
}
