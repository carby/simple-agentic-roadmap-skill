//! roadmap-gui: a gitk-style window onto a repo's roadmap. It reads the
//! roadmap only through the `roadmap` CLI, keeps no state between runs, and
//! never commits.

//! trial
//! trial 2
// A GUI program on Windows, so no console window opens beside it; see
// console.rs for how --help still prints in a terminal.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod check;
mod cli;
mod console;
mod edit;
mod graph;
mod lanes;
mod locate;
mod milestones;
mod page;
mod queue;
mod snapshot;
mod state;
mod ui;
mod watch;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: roadmap-gui [PATH] [--cli \"<command>\"]

Opens the roadmap of the repository PATH is in (default: the current folder).

options:
  --cli \"<command>\"  the roadmap CLI to run, e.g. \"node cli/bin/roadmap.js\"
                     (default: $ROADMAP_CLI, else `roadmap` on PATH, else
                     `npx --no -- roadmap`)
  -h, --help         show this help and exit
  --version          show the version and exit";

struct Args {
    path: Option<PathBuf>,
    cli: Option<String>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Option<Args>, String> {
    let mut parsed = Args { path: None, cli: None };
    let mut args = args.peekable();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                console::attach();
                println!("{USAGE}");
                return Ok(None);
            }
            "--version" => {
                console::attach();
                println!("roadmap-gui {}", env!("CARGO_PKG_VERSION"));
                return Ok(None);
            }
            "--cli" => parsed.cli = Some(args.next().ok_or("--cli needs a command")?),
            _ if arg.starts_with("--cli=") => parsed.cli = Some(arg["--cli=".len()..].to_string()),
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ if parsed.path.is_none() => parsed.path = Some(PathBuf::from(arg)),
            _ => return Err(format!("unexpected argument {arg}")),
        }
    }
    Ok(Some(parsed))
}

fn main() -> ExitCode {
    let args = match parse(std::env::args().skip(1)) {
        Ok(Some(args)) => args,
        Ok(None) => return ExitCode::SUCCESS,
        Err(message) => {
            console::attach();
            eprintln!("{USAGE}\n\nroadmap-gui: error: {message}");
            return ExitCode::from(2);
        }
    };
    let env = cli::Env::from_process(args.cli);
    let start = args.path.unwrap_or_else(|| env.cwd.clone());
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_title("Roadmap"),
        ..Default::default()
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    if prefer_x11(
        std::env::var_os("WSL_DISTRO_NAME").is_some(),
        std::env::var_os("DISPLAY").is_some(),
        std::env::var_os("ROADMAP_GUI_WAYLAND").is_some(),
    ) {
        use winit::platform::x11::EventLoopBuilderExtX11;
        options.event_loop_builder = Some(Box::new(|builder| {
            builder.with_x11();
        }));
    }
    match eframe::run_native(
        "roadmap-gui",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(&cc.egui_ctx, start, env)))),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            console::attach();
            eprintln!("roadmap-gui: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Under WSL, WSLg's Wayland compositor drops a client that resizes its
/// window ("Broken pipe", and the window closes), so the GUI asks for X11
/// there, which WSLg serves through XWayland. ROADMAP_GUI_WAYLAND=1 keeps
/// Wayland, for when WSLg fixes it.
#[cfg_attr(not(all(unix, not(target_os = "macos"))), allow(dead_code))]
fn prefer_x11(wsl: bool, display: bool, wayland_asked: bool) -> bool {
    wsl && display && !wayland_asked
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Option<Args>, String> {
        parse(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn parses_a_path_and_a_cli() {
        let parsed = args(&["..", "--cli", "node cli/bin/roadmap.js"]).unwrap().unwrap();
        assert_eq!(parsed.path, Some(PathBuf::from("..")));
        assert_eq!(parsed.cli.as_deref(), Some("node cli/bin/roadmap.js"));
        assert_eq!(
            args(&["--cli=roadmap"]).unwrap().unwrap().cli.as_deref(),
            Some("roadmap")
        );
    }

    #[test]
    fn rejects_what_it_doesnt_know() {
        assert!(args(&["--nope"]).is_err());
        assert!(args(&["a", "b"]).is_err());
        assert!(args(&["--cli"]).is_err());
    }

    #[test]
    fn x11_only_under_wsl_with_a_display_and_unless_asked_not_to() {
        assert!(prefer_x11(true, true, false));
        assert!(!prefer_x11(false, true, false), "not outside WSL");
        assert!(!prefer_x11(true, false, false), "not without an X server");
        assert!(!prefer_x11(true, true, true), "not when Wayland is asked for");
    }
}
