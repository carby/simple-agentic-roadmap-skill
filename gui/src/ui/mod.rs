//! Drawing, and nothing else: every decision is in `state`, and every
//! click comes back as an `Action` for the app to carry out.

mod check;
mod dialogs;
mod graph;
mod gutter;
mod item;
mod menu;
mod milestones;
pub mod palette;
mod queue;

use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use eframe::egui::{self, Align2, Color32, RichText, ScrollArea, TextStyle};

use crate::cli::{Asked, Found, Problem, RawOutput};
use crate::graph::Node;
use crate::state::{Load, Msg, State, View};

/// egui's default fonts, with the monospace font (Hack) as the last fallback
/// for proportional text too: Ubuntu Light lacks the arrows, ◆ ◇ and ⊘
/// that the strip writes in proportional text. Choosing fonts is the
/// roadmap's gui-font item; this only fills the gaps.
pub fn fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let mono = fonts.families[&egui::FontFamily::Monospace].first().cloned();
    if let Some(mono) = mono {
        fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default()
            .push(mono);
    }
    fonts
}

/// What the person asked for this frame. A handful a frame at most, so a
/// large `Msg` inline costs nothing worth boxing for.
#[allow(clippy::large_enum_variant)]
pub enum Action {
    Msg(Msg),
    ShowOpen,
    Browse,
    OpenPath(String),
    CloseOpen,
    Quit,
    /// A right-click on an item: its context menu, at the pointer.
    Menu(String),
}

/// The Open folder dialog, while it shows.
pub struct OpenFolder {
    pub path: String,
    /// The system picker Browse… started, until it answers. Closing the
    /// dialog drops this, so a late answer goes nowhere.
    pub picking: Option<Receiver<Option<PathBuf>>>,
    /// Give the path field focus.
    pub focus: bool,
}

/// What only the drawing needs to remember.
#[derive(Default)]
pub struct UiState {
    /// The Open folder dialog, while it shows.
    pub open_folder: Option<OpenFolder>,
    /// Give the find field focus next frame.
    pub find_focus: bool,
    /// Scroll the selection into view next frame.
    pub reveal: bool,
    /// The queue's scroll offset and height, as of the last frame.
    pub offset: f32,
    pub viewport: f32,
    /// Rows a page key moves.
    pub page_rows: i64,
    /// The row the milestone picker has highlighted.
    pub picker: usize,
    /// The graph card to give focus to when it next draws, by key.
    pub graph_focus: Option<String>,
    /// The graph's centre and columns as last drawn; a change re-centres
    /// its scroll.
    pub graph_shape: String,
    /// After an end card opened every level: its column, where it sat in
    /// the window, and whether the keyboard did it. The first new column
    /// lands there, and the keyboard's focus with it.
    pub graph_anchor: Option<(i32, f32, bool)>,
    /// The graph's sideways scroll, as of the last frame, and how far it
    /// can go: the edge bands show what is past the window.
    pub graph_scroll: Option<graph::GraphScroll>,
    /// A band was clicked: scroll the graph to this offset next frame.
    pub graph_scroll_to: Option<f32>,
    /// Each history entry's scroll offset, by entry id.
    pub scroll: std::collections::HashMap<u64, f32>,
    /// The entry drawn last frame; a change restores the new one's scroll.
    pub shown_entry: Option<u64>,
    /// The offset to apply this frame, once.
    pub restore: Option<f32>,
    /// Give the Milestones tab's selected card focus next frame.
    pub milestone_focus: bool,
    /// egui_commonmark's cache for the item page's text.
    pub markdown: egui_commonmark::CommonMarkCache,
    /// The context menu, while it shows.
    pub menu: Option<menu::Open>,
    /// The edit dialog, while it shows.
    pub dialog: Option<dialogs::Dialog>,
    /// Where the selected queue row and the item page's header were drawn,
    /// so Shift+F10 opens the menu beside them.
    pub selected_rect: Option<egui::Rect>,
    pub header_rect: Option<egui::Rect>,
    /// The running edit, and when this view first saw it, for the 300 ms
    /// before the status bar says so.
    pub edit_seen: Option<(u64, std::time::Instant)>,
    /// Give the refusal alert's OK the focus when it next shows.
    pub failed_focus: bool,
    /// The Check panel's fold, focus and place.
    pub check: check::Panel,
}

pub struct Context<'a> {
    pub start: &'a Path,
    pub cli_label: &'a str,
}

pub fn draw(ui: &mut egui::Ui, state: &State, view: &mut UiState, cx: &Context) -> Vec<Action> {
    let mut actions = Vec::new();
    // A dialog, the menu or the refusal alert takes every key: nothing
    // behind it moves, opens or filters.
    let modal = view.open_folder.is_some() || view.dialog.is_some() || view.menu.is_some() || state.failed.is_some();
    if !modal {
        if ui.input(|i| i.key_pressed(egui::Key::F5)) {
            actions.push(Action::Msg(Msg::Reload));
        }
        menu::keys(ui.ctx(), state, view);
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F8)) {
            check::open(state, view, &mut actions);
        }
        // Back, forward and the next item first, before any arrow handler.
        item::keys(ui.ctx(), state, &mut actions);
        let panel_keys = state.view == View::Queue && check::shows(state) && !view.check.collapsed;
        let nothing_focused = ui.ctx().memory(|m| m.focused().is_none());
        if panel_keys && nothing_focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)) {
            check::enter(view);
        }
        match state.view {
            View::Queue if panel_keys && view.check.has_focus => check::keys(ui.ctx(), view),
            View::Queue => queue::keys(ui.ctx(), state, view, &mut actions),
            View::Milestones => milestones::keys(ui.ctx(), state, view, &mut actions),
            View::Item(_) | View::Milestone(_) => graph::keys(ui.ctx(), state, view, &mut actions),
        }
    }
    match &state.edit {
        Some(r) if view.edit_seen.is_none_or(|(seq, _)| seq != r.seq) => {
            view.edit_seen = Some((r.seq, std::time::Instant::now()));
        }
        Some(_) => {}
        None => view.edit_seen = None,
    }
    // A new entry: restore its scroll, or start at the top.
    let entry = state.entry();
    if view.shown_entry != Some(entry) {
        view.shown_entry = Some(entry);
        view.restore = view.scroll.get(&entry).copied();
        if state.view == View::Queue {
            // A queue entry seen before keeps its place; a fresh one
            // scrolls to its selection.
            view.reveal = view.restore.is_none();
        } else if state.view == View::Milestones {
            view.milestone_focus = true;
        } else if view.restore.is_none() {
            view.restore = Some(0.0);
        }
    }
    let q = state.queue();

    egui::Panel::top("menu").show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("Open folder…").clicked() {
                    actions.push(Action::ShowOpen);
                }
                if ui.button("Quit").clicked() {
                    actions.push(Action::Quit);
                }
            });
            ui.menu_button("View", |ui| {
                if ui.add(egui::Button::new("Queue").shortcut_text("Ctrl+1")).clicked() {
                    actions.push(Action::Msg(Msg::Show(View::Queue)));
                }
                if ui
                    .add(egui::Button::new("Milestones").shortcut_text("Ctrl+2"))
                    .clicked()
                {
                    actions.push(Action::Msg(Msg::Show(View::Milestones)));
                }
                let item = state.selected_item().map(|i| i.id.clone());
                if ui
                    .add_enabled(
                        item.is_some() && state.view == View::Queue,
                        egui::Button::new("Open item").shortcut_text("Enter"),
                    )
                    .clicked()
                    && let Some(id) = item
                {
                    actions.push(Action::Msg(Msg::Visit(Node::Item(id))));
                }
                if ui
                    .add_enabled(state.at > 0, egui::Button::new("Back").shortcut_text("Alt+←"))
                    .clicked()
                {
                    actions.push(Action::Msg(Msg::Back));
                }
                if ui
                    .add_enabled(
                        state.at + 1 < state.history.len(),
                        egui::Button::new("Forward").shortcut_text("Alt+→"),
                    )
                    .clicked()
                {
                    actions.push(Action::Msg(Msg::Forward));
                }
                if ui
                    .add_enabled(
                        !state.check_problems().is_empty(),
                        egui::Button::new("Check problems").shortcut_text("F8"),
                    )
                    .clicked()
                {
                    check::open(state, view, &mut actions);
                }
                if ui.add(egui::Button::new("Find").shortcut_text("/")).clicked() {
                    view.find_focus = true;
                    actions.push(Action::Msg(Msg::Find(Some(state.options.find.clone()))));
                }
                let filter = match (&state.view, &state.milestone_selected) {
                    (View::Queue, _) => Some(Msg::FilterSelected),
                    (View::Milestones, Some(m)) => Some(Msg::FilterTo(m.clone())),
                    _ => None,
                };
                if ui
                    .add_enabled(
                        filter.is_some(),
                        egui::Button::new("Filter to a milestone").shortcut_text("F"),
                    )
                    .clicked()
                    && let Some(msg) = filter
                {
                    actions.push(Action::Msg(msg));
                }
                let archived = if state.options.show_archived {
                    "Hide archived"
                } else {
                    "Show archived"
                };
                if ui.button(archived).clicked() {
                    actions.push(Action::Msg(Msg::ToggleArchived));
                }
                ui.separator();
                if ui.add(egui::Button::new("Reload").shortcut_text("F5")).clicked() {
                    actions.push(Action::Msg(Msg::Reload));
                }
            });
            menu::item_menu(ui, state, view, &mut actions);
        });
    });

    let open_check = egui::Panel::bottom("status")
        .show(ui, |ui| status_bar(ui, state, view, cx))
        .inner;
    if open_check {
        check::open(state, view, &mut actions);
    }
    let queue_shows = state.roadmap.is_some() && state.snapshot.is_some() && state.view == View::Queue;
    if queue_shows {
        egui::Panel::bottom("strip")
            .frame(
                egui::Frame::new()
                    .fill(palette::STRIP)
                    .inner_margin(egui::Margin::symmetric(6, 2)),
            )
            .show(ui, |ui| queue::strip(ui, state, &q));
        egui::Panel::top("toolbar").show(ui, |ui| queue::toolbar(ui, state, &q, view, &mut actions));
        if q.filter.is_some() {
            egui::Panel::top("filter").show(ui, |ui| queue::filter_bar(ui, &q, &mut actions));
        }
    }
    let loaded = state.roadmap.is_some() && state.snapshot.is_some();
    if loaded && state.view == View::Milestones {
        egui::Panel::top("milestones-toolbar").show(ui, |ui| milestones::toolbar(ui, state, &mut actions));
    }
    if loaded && !state.view.is_overview() {
        egui::Panel::top("page-toolbar").show(ui, |ui| item::toolbar(ui, state, &mut actions));
        let header = egui::Frame::new()
            .fill(palette::PAPER)
            .inner_margin(egui::Margin::symmetric(16, 4));
        if let Some(page) = state.page() {
            let shown = egui::Panel::top("page-header")
                .frame(header)
                .show(ui, |ui| item::header(ui, &page, &mut actions));
            view.header_rect = Some(shown.response.rect);
            if shown.response.interact(egui::Sense::click()).secondary_clicked() {
                actions.push(Action::Menu(page.id.clone()));
            }
            check::band(ui, state, &page.id, view, &mut actions);
        } else if let Some(page) = state.milestone_page() {
            egui::Panel::top("page-header")
                .frame(header)
                .show(ui, |ui| item::milestone_header(ui, &page));
        }
    }

    if let Some(path) = &state.not_a_roadmap {
        banner(ui, "not-a-roadmap", &format!("No roadmap in {}", path.display()), None);
    }
    if let Some(problem) = &state.problem {
        let (headline, detail) = describe(problem);
        banner(ui, "problem", &headline, Some(&detail));
    }

    check::panel(ui, state, view, &mut actions);

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(palette::PAPER))
        .show(ui, |ui| {
            if state.roadmap.is_none() {
                no_roadmap(ui, cx.start, &mut actions);
            } else if state.snapshot.is_some() {
                match state.view {
                    View::Queue => queue::table(ui, state, &q, view, &mut actions),
                    View::Item(_) => item::page(ui, state, view, &mut actions),
                    View::Milestones => milestones::tab(ui, state, view, &mut actions),
                    View::Milestone(_) => item::milestone_page(ui, state, view, &mut actions),
                }
            } else if state.load != Load::Idle {
                ui.weak("Loading…");
            }
        });

    if state.changed {
        egui::Area::new(egui::Id::unique("changed"))
            .anchor(Align2::CENTER_TOP, [0.0, 56.0])
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .fill(Color32::from_rgb(0xff, 0xf3, 0xd6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Files changed on disk").color(Color32::from_rgb(0x6b, 0x46, 0x00)));
                            if ui.button("Reload  F5").clicked() {
                                actions.push(Action::Msg(Msg::Reload));
                            }
                        });
                    });
            });
    }

    queue::picker(ui.ctx(), state, view, &mut actions);
    // A new centre takes the focus, so the arrows work at once.
    for action in &actions {
        match action {
            Action::Msg(Msg::Visit(node)) => view.graph_focus = Some(node.key()),
            // Back from an expanded graph: to the card that opened it.
            Action::Msg(Msg::Back | Msg::Escape) if state.history[state.at].expanded && !state.raw_frontmatter => {
                let base = &state.history[state.at - 1].graph;
                let more = state.graph.full.difference(&base.full).next();
                view.graph_focus = Some(if state.graph.up != base.up {
                    "further-up".into()
                } else if state.graph.down != base.down {
                    "further-down".into()
                } else if let Some(column) = more {
                    format!("more{column}")
                } else {
                    // The first fold card, by its key's prefix.
                    "done".into()
                });
            }
            _ => {}
        }
    }
    if let Some(dialog) = &mut view.open_folder {
        open_dialog(ui.ctx(), state, dialog, &mut actions);
    }
    // A right-click opens the menu here, where the view lives.
    actions.retain(|a| match a {
        Action::Menu(id) => {
            // Not over Open folder: a modal lets clicks through in its first frame.
            if view.open_folder.is_none() {
                menu::open_at_pointer(ui.ctx(), view, id);
            }
            false
        }
        _ => true,
    });
    menu::draw(ui.ctx(), state, view, &mut actions);
    dialogs::draw(ui.ctx(), state, view, &mut actions);
    dialogs::failed(ui.ctx(), state, view, &mut actions);
    actions
}

/// "Queue · Milestones": the overviews, with the one the current trail
/// started from highlighted. A click does what Ctrl+1 or Ctrl+2 does.
pub fn tabs(ui: &mut egui::Ui, state: &State, actions: &mut Vec<Action>) {
    let root = &state.history[item::root(state)].view;
    for (label, target, key) in [
        ("Queue", View::Queue, "Ctrl+1"),
        ("Milestones", View::Milestones, "Ctrl+2"),
    ] {
        let on = *root == target;
        let tab = ui
            .selectable_label(on, RichText::new(label).strong())
            .on_hover_text(key);
        if tab.clicked() {
            tab.surrender_focus();
            if state.view != target {
                actions.push(Action::Msg(Msg::Show(target)));
            }
        }
    }
}

/// The status bar; true when check's count was clicked.
fn status_bar(ui: &mut egui::Ui, state: &State, view: &UiState, cx: &Context) -> bool {
    let mut open_check = false;
    ui.horizontal_wrapped(|ui| {
        if let (Some(r), Some((_, seen))) = (&state.edit, view.edit_seen) {
            let waited = seen.elapsed();
            if waited >= dialogs::SETTLE {
                ui.label(format!("Running {}…", r.write.command()));
                ui.separator();
            } else {
                ui.ctx().request_repaint_after(dialogs::SETTLE - waited);
            }
            if state.reload_pending {
                ui.label("Reload after the edit");
                ui.separator();
            }
        } else if let Some(n) = &state.notice {
            let colour = if n.refused {
                palette::LATE
            } else {
                palette::SHIPPED_TEXT
            };
            ui.label(RichText::new(&n.text).color(colour));
            ui.separator();
        }
        match &state.snapshot {
            Some(s) => {
                ui.label(format!(
                    "{} open · {} archived · {} milestone{}",
                    s.items.len(),
                    s.archived.len(),
                    s.milestones.len(),
                    if s.milestones.len() == 1 { "" } else { "s" }
                ));
                ui.separator();
                ui.label(match &s.git {
                    Some(git) => format!(
                        "git: {}, {}",
                        git.branch.as_deref().unwrap_or("detached HEAD"),
                        if git.clean { "clean" } else { "changes" }
                    ),
                    None => "not in git".into(),
                });
                ui.separator();
                open_check = check::status(ui, state);
                let warnings = unchecked_warnings(state);
                if !warnings.is_empty() {
                    ui.separator();
                    ui.label(
                        RichText::new(format!("{} warning(s)", warnings.len()))
                            .color(Color32::from_rgb(0xb0, 0x7a, 0x00)),
                    )
                    .on_hover_text(warnings.join("\n"));
                }
                if let Some(at) = &state.loaded_at {
                    ui.separator();
                    ui.label(format!("loaded {at}"));
                }
                ui.separator();
                ui.label(format!("{} {}", cx.cli_label, s.version));
            }
            None => {
                ui.label(cx.cli_label);
            }
        }
        if state.load != Load::Idle {
            ui.separator();
            ui.label("Loading…");
        }
    });
    open_check
}

/// The export's warnings, less those about unreadable files that check
/// already counts as problems, so one broken file isn't counted twice.
fn unchecked_warnings(state: &State) -> Vec<&str> {
    let Some(s) = &state.snapshot else {
        return vec![];
    };
    let checked: Vec<&str> = state
        .check_problems()
        .iter()
        .filter_map(|p| p.path.as_deref())
        .collect();
    let covered: Vec<String> = s
        .unreadable
        .iter()
        .filter(|u| checked.contains(&u.path.as_str()))
        .map(|u| format!("{}: ", u.path))
        .collect();
    s.warnings
        .iter()
        .map(String::as_str)
        .filter(|w| !covered.iter().any(|c| w.starts_with(c.as_str())))
        .collect()
}

fn banner(ui: &mut egui::Ui, id: &str, headline: &str, detail: Option<&str>) {
    egui::Panel::top(id.to_string()).show(ui, |ui| {
        egui::Frame::new()
            .fill(Color32::from_rgb(0xfd, 0xe7, 0xe4))
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(headline)
                        .strong()
                        .color(Color32::from_rgb(0x8c, 0x1d, 0x18)),
                );
                if let Some(detail) = detail.filter(|d| !d.is_empty()) {
                    ScrollArea::vertical().id_salt(id).max_height(220.0).show(ui, |ui| {
                        let mut text = detail.to_string();
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .font(TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .interactive(true),
                        );
                    });
                }
            });
    });
}

fn no_roadmap(ui: &mut egui::Ui, start: &Path, actions: &mut Vec<Action>) {
    ui.vertical_centered(|ui| {
        ui.add_space(80.0);
        ui.heading("No roadmap here");
        ui.label(format!(
            "No roadmap/ in {} or the folders above it, up to the repository's root.",
            start.display()
        ));
        ui.add_space(8.0);
        if ui.button("Open folder…").clicked() {
            actions.push(Action::ShowOpen);
        }
        ui.add_space(8.0);
        ui.weak("To set one up, run `roadmap init` in the repository.");
    });
}

fn open_dialog(ctx: &egui::Context, state: &State, dialog: &mut OpenFolder, actions: &mut Vec<Action>) {
    let modal = egui::Modal::new(egui::Id::unique("open-folder")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(RichText::new("Open folder").strong().size(14.0));
        ui.add_space(6.0);
        ui.label("A repository, or its roadmap folder:");
        let field = ui.add(egui::TextEdit::singleline(&mut dialog.path).desired_width(420.0));
        if std::mem::take(&mut dialog.focus) {
            field.request_focus();
        }
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Open").clicked() || enter {
                actions.push(Action::OpenPath(dialog.path.clone()));
            }
            let browse = ui
                .add_enabled(dialog.picking.is_none(), egui::Button::new("Browse…"))
                .on_disabled_hover_text(
                    "Waiting for the system's dialog. If it never came, close this and open it again.",
                );
            if browse.clicked() {
                actions.push(Action::Browse);
            }
            if ui.button("Cancel").clicked() {
                actions.push(Action::CloseOpen);
            }
        });
    });
    // Esc is the refusal alert's while that is over this dialog.
    if modal.is_top_modal
        && state.failed.is_none()
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
    {
        actions.push(Action::CloseOpen);
    }
}

/// A problem's headline and its detail, the CLI's own words kept intact.
pub fn describe(problem: &Problem) -> (String, String) {
    match problem {
        Problem::Missing { tried } => (
            "The roadmap CLI wasn't found".into(),
            format!(
                "Tried:\n  {}\n\nInstall it with `npm install -g simple-agentic-roadmap-skill`, or name one with \
                 --cli \"<command>\" or ROADMAP_CLI.",
                tried.join("\n  ")
            ),
        ),
        Problem::Refused {
            rule,
            message,
            warnings,
            stderr,
            ..
        } => {
            let mut detail = String::new();
            for w in warnings {
                detail.push_str(&format!("warning: {w}\n"));
            }
            if let Some(stderr) = stderr {
                detail.push_str(stderr);
            }
            (format!("The CLI refused [{rule}]: {message}"), detail)
        }
        Problem::UnsupportedSchema { schema, raw } => (
            format!("This CLI answers with JSON schema {schema}; this GUI reads schema 1"),
            output(raw),
        ),
        Problem::NoJson { raw, asked: None } => ("This CLI didn't answer with JSON schema 1".into(), output(raw)),
        Problem::NoJson {
            raw,
            asked: Some(asked),
        } => no_json(raw, asked),
        Problem::TimedOut { raw, after } => (format!("The CLI was killed after {} s", after.as_secs()), output(raw)),
        Problem::BadSnapshot { error, raw } => (format!("The CLI's answer isn't a snapshot: {error}"), output(raw)),
    }
}

/// Export got no JSON: what `--version` said, how the CLI was found, and,
/// for one too old, what to do.
fn no_json(raw: &RawOutput, asked: &Asked) -> (String, String) {
    let (a, b, c) = crate::cli::EXPORT_FROM;
    let needs = format!("the GUI needs {a}.{b}.{c} or later");
    let runs = |v: &str| match asked.found {
        Found::Path => format!("This repo runs roadmap {v}"),
        Found::Npx => format!("npx --no -- roadmap runs roadmap {v} here"),
        Found::Flag => format!("--cli runs roadmap {v}"),
        Found::EnvVar => format!("ROADMAP_CLI runs roadmap {v}"),
    };
    let headline = match &asked.version {
        Some(v) if crate::cli::below(v, crate::cli::EXPORT_FROM) => {
            let fix = match asked.found {
                Found::Path => format!(
                    "Bump the pin: npm install -D {PACKAGE}@{a}, or if the repo pins none, update the global one: \
                     npm install -g {PACKAGE}@{a}"
                ),
                Found::Npx => format!(
                    "Pin it in this repo, which npx then finds first: npm install -D {PACKAGE}@{a}, or install it \
                     globally: npm install -g {PACKAGE}@{a}"
                ),
                Found::Flag | Found::EnvVar => format!("Point it at roadmap {a}.{b}.{c} or later"),
            };
            format!("{}; {needs}. {fix}", runs(v))
        }
        Some(v) => format!("{}, which didn't answer with JSON schema 1", runs(v)),
        None => "This CLI didn't answer with JSON schema 1".into(),
    };
    const HANDS_OFF: &str = "A global roadmap runs the copy the repo pins, when it pins one.";
    let found = match asked.found {
        Found::Path => format!("The CLI is roadmap on PATH. {HANDS_OFF}"),
        Found::Npx => "No roadmap is on PATH, so the CLI is npx --no -- roadmap. It runs the nearest copy in a \
                       node_modules, in this repo or any folder above it: a stray ~/package.json counts."
            .into(),
        Found::Flag => format!("The CLI is --cli {:?}. {HANDS_OFF}", asked.label),
        Found::EnvVar => format!("The CLI is ROADMAP_CLI={:?}. {HANDS_OFF}", asked.label),
    };
    let mut detail = found;
    if asked.version.is_none() {
        detail.push_str("\n--version didn't name a version either.");
    }
    detail.push_str("\n\n");
    detail.push_str(&output(raw));
    if let Some(version) = &asked.raw {
        detail.push_str("\n\n");
        detail.push_str(&output(version));
    }
    (headline, detail)
}

/// The npm package the CLI ships in.
const PACKAGE: &str = "simple-agentic-roadmap-skill";

fn output(raw: &RawOutput) -> String {
    let status = match raw.status {
        Some(code) => format!("exit {code}"),
        None => "killed".into(),
    };
    format!(
        "$ {}\n{status}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        raw.command, raw.stdout, raw.stderr
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character outside ASCII that the queue's code draws as text is
    /// in egui's default fonts, monospace and proportional, so none shows as
    /// a box. Comments are skipped; the painted ▸ ▾ triangles aren't text.
    #[test]
    fn every_glyph_drawn_is_in_the_default_fonts() {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts());
        let mut output = ctx.run_pass(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
        let sources = [
            include_str!("../queue.rs"),
            include_str!("queue.rs"),
            include_str!("mod.rs"),
            include_str!("../state.rs"),
            include_str!("../graph.rs"),
            include_str!("graph.rs"),
            include_str!("../page.rs"),
            include_str!("item.rs"),
            include_str!("../milestones.rs"),
            include_str!("milestones.rs"),
            include_str!("check.rs"),
            include_str!("../check.rs"),
        ];
        let mut missing = std::collections::BTreeSet::new();
        for source in sources {
            for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
                let code = line.split(" // ").next().unwrap_or(line);
                for c in code.chars().filter(|c| !c.is_ascii()) {
                    for font in [egui::FontId::monospace(11.0), egui::FontId::proportional(12.0)] {
                        if !ctx.fonts_mut(|f| f.has_glyph(&font, c)) {
                            missing.insert(format!("{c} (U+{:04X}) in {:?}", c as u32, font.family));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "not in the default fonts: {missing:?}");
    }

    #[test]
    fn a_problem_keeps_the_clis_words() {
        let raw = RawOutput {
            command: "roadmap export --dir /r".into(),
            status: Some(2),
            stdout: String::new(),
            stderr: "roadmap: error: argument command: invalid choice: 'export'\n".into(),
            timed_out: false,
        };
        let (headline, detail) = describe(&Problem::NoJson { raw, asked: None });
        assert_eq!(headline, "This CLI didn't answer with JSON schema 1");
        assert!(detail.contains("$ roadmap export --dir /r\nexit 2"));
        assert!(detail.contains("invalid choice: 'export'"));
    }
}
