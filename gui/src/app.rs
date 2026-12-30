//! The glue: egui input, the watcher and the workers feed messages into
//! `State::update`, and its effects are carried out here, off the UI thread.

use std::panic::{UnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use eframe::egui;

use crate::cli::{self, Env, Problem};
use crate::edit::{Done, Write};
use crate::locate::find_roadmap;
use crate::queue;
use crate::state::{Effect, Msg, State};
use crate::ui::{self, Action, OpenFolder, UiState};
use crate::watch;

pub struct App {
    state: State,
    view: UiState,
    env: Env,
    start: PathBuf,
    cli_label: String,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    ctx: egui::Context,
    watcher: Option<notify::RecommendedWatcher>,
    title: String,
}

impl App {
    pub fn new(ctx: &egui::Context, start: PathBuf, env: Env) -> App {
        // Light only for now, as the sketches are; every colour is in
        // `ui::palette`, so a dark one can follow.
        ctx.set_theme(egui::Theme::Light);
        ctx.set_fonts(ui::fonts());
        let (tx, rx) = channel();
        let (mut state, effects) = State::new(find_roadmap(&start));
        state.today = today();
        let mut app = App {
            state,
            view: UiState::default(),
            cli_label: label(&env),
            env,
            start,
            tx,
            rx,
            ctx: ctx.clone(),
            watcher: None,
            title: String::new(),
        };
        app.run(effects);
        app
    }

    fn send(&mut self, msg: Msg) {
        let effects = self.state.update(msg);
        self.run(effects);
    }

    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Export { generation, dir } => {
                    let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                    let resolved = cli::resolve(&self.env);
                    self.cli_label = label(&self.env);
                    thread::spawn(move || {
                        let result = match resolved {
                            Ok(cli) => cli::export(&cli, &dir, cli::TIMEOUT),
                            Err(tried) => Err(Problem::Missing { tried }),
                        };
                        let at = jiff::ZonedDateTime::now().strftime("%H:%M:%S").to_string();
                        let _ = tx.send(Msg::LoadDone { generation, result, at });
                        ctx.request_repaint();
                    });
                }
                Effect::Write { seq, dir, write } => {
                    let (tx, ctx, resolved) = (self.tx.clone(), self.ctx.clone(), cli::resolve(&self.env));
                    thread::spawn(move || {
                        let (status, result) = edit_answer(resolved, &dir, &write);
                        let _ = tx.send(Msg::WriteDone { seq, status, result });
                        ctx.request_repaint();
                    });
                }
                Effect::Probe { epoch, dir, write } => {
                    let (tx, ctx, resolved) = (self.tx.clone(), self.ctx.clone(), cli::resolve(&self.env));
                    thread::spawn(move || {
                        let key = write.key();
                        let (_, result) = edit_answer(resolved, &dir, &write.dry_run());
                        let _ = tx.send(Msg::ProbeDone { epoch, key, result });
                        ctx.request_repaint();
                    });
                }
                Effect::Check { generation, dir } => {
                    let (tx, ctx, resolved) = (self.tx.clone(), self.ctx.clone(), cli::resolve(&self.env));
                    thread::spawn(move || {
                        let result = match resolved {
                            Ok(cli) => cli::check(&cli, &dir, cli::TIMEOUT),
                            Err(tried) => Err(Problem::Missing { tried }),
                        };
                        let _ = tx.send(Msg::CheckDone { generation, result });
                        ctx.request_repaint();
                    });
                }
                Effect::Watch(dir) => {
                    let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                    let watched = dir.clone();
                    self.watcher = watch::watch(&dir, move |paths| {
                        let _ = tx.send(Msg::FileChanged(queue::changed_paths(&watched, &paths)));
                        ctx.request_repaint();
                    })
                    .ok();
                }
            }
        }
    }

    fn open(&mut self, requested: PathBuf) {
        let found = find_roadmap(&requested);
        self.send(Msg::Open { requested, found });
    }

    /// Take the picker's answer, if it has one: a folder closes the dialog
    /// and opens; anything else leaves it, with Browse… on again.
    fn poll_picker(&mut self) {
        let Some(dialog) = &mut self.view.open_folder else {
            return;
        };
        let Some(picking) = &dialog.picking else { return };
        match picking.try_recv() {
            Ok(Some(folder)) => {
                self.view.open_folder = None;
                self.open(folder);
            }
            Ok(None) | Err(TryRecvError::Disconnected) => dialog.picking = None,
            Err(TryRecvError::Empty) => {}
        }
    }
}

/// Run a folder picker on its own thread, so a portal that never answers (as
/// under WSLg) can't freeze the window. It always answers, None if nothing
/// was picked or it panicked.
fn start_picker(
    ctx: &egui::Context,
    pick: impl FnOnce() -> Option<PathBuf> + Send + UnwindSafe + 'static,
) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let _ = tx.send(catch_unwind(pick).ok().flatten());
        ctx.request_repaint();
    });
    rx
}

/// Run a write and read its answer as a write result.
fn edit_answer(
    resolved: Result<cli::Cli, Vec<String>>,
    dir: &Path,
    write: &Write,
) -> (Option<i32>, Result<Done, Problem>) {
    let cli = match resolved {
        Ok(cli) => cli,
        Err(tried) => return (None, Err(Problem::Missing { tried })),
    };
    let (status, doc) = cli::write(&cli, dir, &write.args, write.stdin.as_deref(), cli::TIMEOUT);
    let result = doc.and_then(|doc| {
        Done::parse(doc.clone()).map_err(|error| Problem::BadSnapshot {
            error,
            raw: cli::RawOutput {
                command: write.command(),
                status,
                stdout: doc.to_string(),
                ..Default::default()
            },
        })
    });
    (status, result)
}

fn today() -> jiff::civil::Date {
    jiff::ZonedDateTime::now().date()
}

/// How the status bar names the CLI it runs.
fn label(env: &Env) -> String {
    match cli::resolve(env) {
        Ok(cli) => cli.label,
        Err(_) => "no roadmap CLI found".into(),
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.state.today = today();
        while let Ok(msg) = self.rx.try_recv() {
            self.send(msg);
        }
        self.poll_picker();
        let title = match &self.state.roadmap {
            Some(dir) => format!("Roadmap — {}", dir.display()),
            None => "Roadmap".into(),
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let cx = ui::Context {
            start: &self.start,
            cli_label: &self.cli_label,
        };
        let actions = ui::draw(ui, &self.state, &mut self.view, &cx);
        for action in actions {
            match action {
                Action::Msg(msg) => self.send(msg),
                Action::ShowOpen => {
                    // One Enter can pick this in the File menu and an edit in
                    // the context menu. Neither may outlive the roadmap.
                    self.view.menu = None;
                    self.view.dialog = None;
                    let current = self
                        .state
                        .roadmap
                        .as_deref()
                        .and_then(Path::parent)
                        .unwrap_or(&self.start);
                    self.view.open_folder = Some(OpenFolder {
                        path: current.display().to_string(),
                        picking: None,
                        focus: true,
                    });
                }
                Action::CloseOpen => self.view.open_folder = None,
                Action::OpenPath(text) => {
                    self.view.open_folder = None;
                    self.open(PathBuf::from(text.trim()));
                }
                Action::Browse => {
                    if let Some(dialog) = &mut self.view.open_folder
                        && dialog.picking.is_none()
                    {
                        dialog.picking = Some(start_picker(&self.ctx, || rfd::FileDialog::new().pick_folder()));
                    }
                }
                Action::Quit => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                // Handled in `ui::draw`, which holds the view.
                Action::Menu(_) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::time::Duration;

    use eframe::egui::accesskit::Role;
    use eframe::egui::{Key, Modifiers};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use tempfile::TempDir;

    use super::*;
    use crate::edit::{self, Bucket};
    use crate::graph::tests::snap;
    use crate::queue::tests::open;
    use crate::state::Load;

    type Window = Harness<'static, App>;

    /// A repository with an empty roadmap.
    fn repo() -> TempDir {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("roadmap/items")).unwrap();
        fs::write(tmp.path().join("roadmap/roadmap.toml"), "").unwrap();
        tmp
    }

    /// The app on a repository with one item loaded, and no CLI to run.
    fn window() -> (Window, TempDir) {
        let tmp = repo();
        let start = tmp.path().to_path_buf();
        let env = Env {
            cli_override: Some("nope".into()),
            override_from_env: false,
            path: None,
            cwd: start.clone(),
        };
        // Off: the banner's text box, as the missing CLI draws it, has no name.
        let mut h = Harness::builder()
            .with_size([1100.0, 720.0])
            .with_accessibility_check(false)
            // The missing CLI's answers each ask for a repaint of their own.
            .with_max_steps(64)
            .build_eframe(|cc| App::new(&cc.egui_ctx, start, env));
        // A load of our own, so the CLI's late answer is stale and dropped.
        let app = h.state_mut();
        app.state.update(Msg::Reload);
        let Load::Running { generation } = app.state.load else {
            panic!("a load is running")
        };
        let mut snapshot = snap(vec![open("a", "now", 1, &[])], vec![], vec![]);
        snapshot.version = "3.1.0".into();
        app.state.update(Msg::LoadDone {
            generation,
            result: Ok(snapshot),
            at: "12:00:00".into(),
        });
        h.run();
        (h, tmp)
    }

    /// Show the dialog with `typed` in it and a picker out, which the test
    /// answers through the sender.
    fn picking(h: &mut Window) -> Sender<Option<PathBuf>> {
        let (tx, rx) = channel();
        h.state_mut().view.open_folder = Some(OpenFolder {
            path: "typed".into(),
            picking: Some(rx),
            focus: true,
        });
        h.run();
        tx
    }

    fn roadmap(tmp: &TempDir) -> Option<PathBuf> {
        Some(tmp.path().join("roadmap"))
    }

    fn click(h: &mut Window, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    fn browse_is_off(h: &Window) -> bool {
        h.get_by_label("Browse…").accesskit_node().is_disabled()
    }

    #[test]
    fn a_picker_always_answers() {
        let answer = |pick: fn() -> Option<PathBuf>| {
            start_picker(&egui::Context::default(), pick)
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
        };
        assert_eq!(answer(|| Some("/r".into())), Some("/r".into()));
        assert_eq!(answer(|| None), None);
        // Unwinds as a panic does, without printing one into the test's output.
        assert_eq!(answer(|| std::panic::resume_unwind(Box::new("no portal"))), None);
    }

    #[test]
    fn a_picked_folder_closes_the_dialog_and_opens() {
        let (mut h, _a) = window();
        let b = repo();
        let tx = picking(&mut h);
        tx.send(Some(b.path().into())).unwrap();
        h.run();
        assert!(h.state().view.open_folder.is_none());
        assert_eq!(h.state().state.roadmap, roadmap(&b));
    }

    #[test]
    fn a_picked_folder_without_a_roadmap_closes_the_dialog_and_says_so() {
        let (mut h, a) = window();
        let empty = tempfile::tempdir().unwrap();
        // A repository's root, so the search stops here.
        fs::create_dir(empty.path().join(".git")).unwrap();
        let tx = picking(&mut h);
        tx.send(Some(empty.path().into())).unwrap();
        h.run();
        assert!(h.state().view.open_folder.is_none());
        assert_eq!(h.state().state.not_a_roadmap.as_deref(), Some(empty.path()));
        assert_eq!(h.state().state.roadmap, roadmap(&a));
    }

    #[test]
    fn a_cancelled_or_dead_picker_leaves_the_dialog_and_browse_on() {
        for cancelled in [true, false] {
            let (mut h, a) = window();
            let tx = picking(&mut h);
            assert!(browse_is_off(&h));
            if cancelled {
                tx.send(None).unwrap();
            } else {
                drop(tx);
            }
            h.run();
            let dialog = h.state().view.open_folder.as_ref().expect("the dialog stays");
            assert_eq!(dialog.path, "typed");
            assert!(dialog.picking.is_none());
            assert!(!browse_is_off(&h));
            assert_eq!(h.state().state.roadmap, roadmap(&a));
        }
    }

    #[test]
    fn a_late_answer_is_ignored() {
        let b = repo();
        let late = |h: &mut Window, tx: Sender<Option<PathBuf>>| {
            assert!(tx.send(Some(b.path().into())).is_err(), "nothing waits for it");
            h.run();
        };

        let (mut h, a) = window();
        let tx = picking(&mut h);
        click(&mut h, "Cancel");
        assert!(h.state().view.open_folder.is_none());
        late(&mut h, tx);
        assert_eq!(h.state().state.roadmap, roadmap(&a));

        let (mut h, _a) = window();
        let c = repo();
        let tx = picking(&mut h);
        h.state_mut().view.open_folder.as_mut().unwrap().path = c.path().display().to_string();
        click(&mut h, "Open");
        late(&mut h, tx);
        assert_eq!(h.state().state.roadmap, roadmap(&c));

        let (mut h, a) = window();
        let tx = picking(&mut h);
        click(&mut h, "Cancel");
        click(&mut h, "File");
        click(&mut h, "Open folder…");
        late(&mut h, tx);
        assert!(h.state().view.open_folder.is_some());
        assert!(!browse_is_off(&h));
        assert_eq!(h.state().state.roadmap, roadmap(&a));
    }

    #[test]
    fn browse_is_off_while_a_picker_is_out() {
        let (mut h, _a) = window();
        let b = repo();
        let tx = picking(&mut h);
        h.get_by_label("Browse…").hover();
        h.run();
        h.get_by_label("Waiting for the system's dialog. If it never came, close this and open it again.");
        click(&mut h, "Browse…");
        // The first picker is still the one listened to.
        tx.send(Some(b.path().into())).unwrap();
        h.run();
        assert_eq!(h.state().state.roadmap, roadmap(&b));
    }

    #[test]
    fn nothing_behind_the_dialog_opens() {
        let (mut h, _a) = window();
        let right_click = |h: &mut Window| {
            h.get_by_label_contains(", a, A").click_secondary();
            h.run();
        };
        // Without the dialog both do open their menus.
        right_click(&mut h);
        assert!(h.state().view.menu.is_some());
        h.key_press(Key::Escape);
        h.run();
        click(&mut h, "Item");
        h.get_by_label_contains("Open item page");
        h.key_press(Key::Escape);
        h.run();

        let _tx = picking(&mut h);
        h.key_press_modifiers(Modifiers::SHIFT, Key::F10);
        h.run();
        right_click(&mut h);
        assert!(h.state().view.menu.is_none());
        click(&mut h, "File");
        assert!(h.query_by_label("Quit").is_none());
        click(&mut h, "Item");
        assert!(h.query_by_label_contains("Open item page").is_none());
        // The clicks outside it left it open.
        assert!(h.state().view.open_folder.is_some());
    }

    #[test]
    fn one_enter_cannot_open_an_edit_dialog_too() {
        let (mut h, _a) = window();
        click(&mut h, "File");
        h.key_press_modifiers(Modifiers::SHIFT, Key::F10);
        h.run();
        // To Later… in the context menu, and to Open folder… in the File menu.
        for key in [Key::ArrowDown, Key::ArrowDown, Key::ArrowRight, Key::ArrowDown] {
            h.key_press(key);
            h.run();
        }
        assert!(h.state().view.menu.is_some());
        assert!(h.get_by_label("Open folder…").is_focused());
        h.key_press(Key::Enter);
        h.run();
        assert!(h.state().view.open_folder.is_some());
        assert!(h.state().view.menu.is_none());
        assert!(h.state().view.dialog.is_none());
    }

    #[test]
    fn a_right_click_as_the_dialog_first_shows_opens_no_menu() {
        let (mut h, _a) = window();
        let pos = h.get_by_label_contains(", a, A").rect().center();
        h.state_mut().view.open_folder = Some(OpenFolder {
            path: "typed".into(),
            picking: None,
            focus: true,
        });
        // All in one frame, before the modal blocks what is behind it.
        h.event(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            });
        }
        h.run();
        assert!(h.state().view.menu.is_none());
    }

    #[test]
    fn enter_in_the_path_field_opens_it() {
        let (mut h, _a) = window();
        let b = repo();
        h.state_mut().view.open_folder = Some(OpenFolder {
            path: b.path().display().to_string(),
            picking: None,
            focus: true,
        });
        h.run();
        h.key_press(Key::Enter);
        h.run();
        assert!(h.state().view.open_folder.is_none());
        assert_eq!(h.state().state.roadmap, roadmap(&b));
    }

    #[test]
    fn the_path_field_has_focus_and_esc_closes_the_dialog() {
        let (mut h, _a) = window();
        click(&mut h, "File");
        click(&mut h, "Open folder…");
        assert!(h.get_by_role(Role::TextInput).is_focused());
        h.key_press(Key::Escape);
        h.run();
        assert!(h.state().view.open_folder.is_none());
    }

    #[test]
    fn esc_on_a_refusal_over_the_dialog_closes_only_the_alert() {
        let (mut h, _a) = window();
        let _tx = picking(&mut h);
        // An edit still out when the dialog opened, then refused.
        let state = &mut h.state_mut().state;
        state.update(Msg::Run(edit::move_to("a", Bucket::Next, None)));
        let seq = state.edit.as_ref().unwrap().seq;
        state.update(Msg::WriteDone {
            seq,
            status: Some(1),
            result: Err(Problem::Refused {
                rule: "refused".into(),
                message: "move a would break the roadmap".into(),
                warnings: vec![],
                stderr: None,
                problems: vec![],
            }),
        });
        h.run();
        h.get_by_label("Move refused");
        h.key_press(Key::Escape);
        h.run();
        assert!(h.state().state.failed.is_none());
        assert!(h.state().view.open_folder.is_some());
    }
}
