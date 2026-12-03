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

/// The parts of the environment that decide which CLI runs, passed in as a
/// value so tests never read or set the process environment.
#[derive(Debug, Clone, Default)]
pub struct Env {
    /// `--cli` on the command line, else `ROADMAP_CLI`.
    pub cli_override: Option<String>,
    pub path: Option<OsString>,
    pub cwd: PathBuf,
}

impl Env {
    pub fn from_process(cli_flag: Option<String>) -> Env {
        Env {
            cli_override: cli_flag
                .or_else(|| std::env::var("ROADMAP_CLI").ok())
                .filter(|s| !s.trim().is_empty()),
            path: std::env::var_os("PATH"),
            cwd: std::env::current_dir().unwrap_or_default(),
        }
    }
}

/// A CLI to run: a program and the arguments that come before the command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// How the status bar names it.
    pub label: String,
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
        });
    }
    if let Some(program) = find("roadmap") {
        return Ok(Cli {
            label: "roadmap".into(),
            program,
            args: vec![],
        });
    }
    if let Some(program) = find("npx") {
        return Ok(Cli {
            label: "npx --no -- roadmap".into(),
            program,
            args: vec!["--no".into(), "--".into(), "roadmap".into()],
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
    /// without the package, or a crash before any output.
    NoJson { raw: RawOutput },
    /// Killed after the timeout.
    TimedOut { raw: RawOutput, after: Duration },
    /// A schema-1 `ok` document that isn't the snapshot.
    BadSnapshot { error: String, raw: RawOutput },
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
        _ => return Err(Problem::NoJson { raw }),
    };
    let Some(schema) = doc.get("schema").cloned() else {
        return Err(Problem::NoJson { raw });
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
    let doc = document(raw.clone(), timeout)?;
    serde_json::from_value(doc).map_err(|e| Problem::BadSnapshot {
        error: e.to_string(),
        raw,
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
                label: "roadmap".into()
            }
        );

        let over = resolve(&env(Some("node '/a b/roadmap.js' --x"))).unwrap();
        assert_eq!(over.args, ["/a b/roadmap.js", "--x"]);
        assert_eq!(over.label, "node '/a b/roadmap.js' --x");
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
        let Err(Problem::NoJson { raw }) = answer(script) else {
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
}
