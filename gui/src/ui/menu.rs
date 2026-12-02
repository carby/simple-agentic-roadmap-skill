//! The context menu on a queue row or an item page (right-click, Shift+F10
//! or the Menu key), and the Item menu in the menu bar, built from one list
//! of entries. Every entry that runs the CLI shows its command in grey.

use eframe::egui::{self, Align2, Key, Modifiers, Pos2, Rect, Sense, Stroke, WidgetInfo, pos2, vec2};

use super::dialogs::{Dialog, Form};
use super::queue::{body, mono};
use super::{Action, UiState, palette};
use crate::edit::{self, Bucket};
use crate::graph::Node;
use crate::page;
use crate::state::{Msg, State, View};

/// What picking an entry does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    OpenPage,
    ShowInQueue,
    OpenMilestone(String),
    CopyId,
    Move(Bucket),
    Later,
    RankAbove,
    Split,
    Close,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub label: String,
    /// A key, or the command it runs, in grey on the right.
    pub hint: String,
    /// Whether `hint` is a command (drawn monospace).
    pub command: bool,
    pub enabled: bool,
    /// None for the "Move to bucket" entry, which opens `sub`.
    pub pick: Option<Pick>,
    pub sub: Vec<Entry>,
    /// A rule above it.
    pub rule: bool,
}

fn entry(label: &str, hint: &str, pick: Pick) -> Entry {
    Entry {
        label: label.into(),
        hint: hint.into(),
        command: false,
        enabled: true,
        pick: Some(pick),
        sub: vec![],
        rule: false,
    }
}

fn command(label: &str, cmd: &str, pick: Pick, enabled: bool) -> Entry {
    Entry {
        command: true,
        enabled,
        ..entry(label, cmd, pick)
    }
}

/// A shortcut with the platform's command key, spelled out: the bundled
/// fonts have no ⌘ or ↩.
pub fn key_name(rest: &str) -> String {
    let command = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
    format!("{command}+{rest}")
}

/// The item a menu acts on: the page's, or the queue's selection.
pub fn target(state: &State) -> Option<String> {
    match &state.view {
        View::Item(id) => Some(id.clone()),
        View::Queue => state.selected_item().map(|i| i.id.clone()),
        _ => None,
    }
}

/// The entries for `id`, and the line that says why edits are off, if they are.
pub fn entries(state: &State, id: &str) -> (Vec<Entry>, Option<String>) {
    let item = state.snapshot.as_ref().and_then(|s| page::find(s, id));
    let archived = item.is_some_and(|i| i.archived);
    let blocker = state.edit_blocker(archived);
    let can = blocker.is_none();
    let on_page = matches!(state.view, View::Item(_));
    let mut list = vec![];
    if on_page {
        list.push(entry("Show in queue", "L", Pick::ShowInQueue));
        for m in item.map(|i| i.due.clone()).unwrap_or_default() {
            list.push(entry(&format!("Open milestone ◆ {m}"), "", Pick::OpenMilestone(m)));
        }
    } else {
        list.push(entry("Open item page", "Enter", Pick::OpenPage));
    }
    list.push(entry("Copy id", &key_name("Shift+C"), Pick::CopyId));
    let current = item.map(|i| i.bucket().to_string()).unwrap_or_default();
    let sub = Bucket::ALL
        .iter()
        .map(|&b| {
            let here = !archived && current == b.as_str();
            let (label, hint) = match b {
                Bucket::Later => ("Later…", "move --bucket later --blocked-on".to_string()),
                _ => (b.title(), format!("move --bucket {}", b.as_str())),
            };
            let pick = if b == Bucket::Later { Pick::Later } else { Pick::Move(b) };
            let mut e = command(label, &hint, pick, can && !here);
            if here {
                e.hint = "current".into();
                e.command = false;
            }
            e
        })
        .collect();
    list.push(Entry {
        label: "Move to bucket".into(),
        hint: String::new(),
        command: false,
        enabled: can,
        pick: None,
        sub,
        rule: true,
    });
    list.push(command("Rank above…", "move --above <id>", Pick::RankAbove, can));
    list.push(command("Split…", "split <new-id>", Pick::Split, can));
    let mut close = command("Close…", "close --reason", Pick::Close, can);
    close.rule = true;
    list.push(close);
    (list, blocker)
}

/// Carry out a pick on `id`.
pub fn pick(ctx: &egui::Context, state: &State, view: &mut UiState, id: &str, pick: &Pick, actions: &mut Vec<Action>) {
    view.menu = None;
    let open = |form: Form, view: &mut UiState| view.dialog = Some(Dialog::new(id, form));
    match pick {
        Pick::OpenPage => actions.push(Action::Msg(Msg::Visit(Node::Item(id.into())))),
        Pick::ShowInQueue => actions.push(Action::Msg(Msg::ShowInQueue)),
        Pick::OpenMilestone(m) => actions.push(Action::Msg(Msg::Visit(Node::Milestone(m.clone())))),
        Pick::CopyId => ctx.copy_text(id.into()),
        Pick::Move(b) => actions.push(Action::Msg(Msg::Run(edit::move_to(id, *b, None)))),
        Pick::Later => {
            let text = state
                .snapshot
                .as_ref()
                .and_then(|s| page::find(s, id))
                .and_then(|i| i.text("blocked_on"))
                .unwrap_or("")
                .to_string();
            open(Form::Later { text }, view);
        }
        Pick::RankAbove => open(
            Form::RankAbove {
                find: String::new(),
                cursor: 0,
                asked: None,
            },
            view,
        ),
        Pick::Split => open(
            Form::Split {
                new_id: String::new(),
                title: String::new(),
            },
            view,
        ),
        Pick::Close => open(Form::Close(Box::default()), view),
    }
}

/// A context menu that is showing.
#[derive(Debug, Clone)]
pub struct Open {
    pub id: String,
    pub at: Pos2,
    /// The highlighted entry, and in the submenu, when it is open.
    pub cursor: usize,
    pub sub: Option<usize>,
}

impl Open {
    pub fn new(id: String, at: Pos2) -> Open {
        Open {
            id,
            at,
            cursor: 0,
            sub: None,
        }
    }
}

/// The keys that work anywhere outside a dialog: Shift+F10 and the Menu key
/// open the menu on the target, and Ctrl+Shift+C copies its id.
pub fn keys(ctx: &egui::Context, state: &State, view: &mut UiState) {
    let Some(id) = target(state) else { return };
    let copy = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::C));
    if copy {
        ctx.copy_text(id.clone());
    }
    if ctx.text_edit_focused() {
        return;
    }
    // Shift+F10 works everywhere; the Menu key where the keyboard has one.
    let open =
        ctx.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F10) || i.consume_key(Modifiers::NONE, Key::Menu));
    if open {
        let at = match &state.view {
            View::Item(_) => view.header_rect.map(|r| r.left_bottom() + vec2(120.0, 0.0)),
            _ => view.selected_rect.map(|r| r.left_bottom() + vec2(240.0, 0.0)),
        };
        let at = at.unwrap_or_else(|| ctx.content_rect().center() - vec2(150.0, 100.0));
        view.menu = Some(Open::new(id, at));
    }
}

const WIDTH: f32 = 340.0;
const ROW: f32 = 22.0;

/// The context menu, while one shows. Keys: ↑ ↓, → into the submenu and ←
/// out, Enter picks, Esc closes; a click outside closes it.
pub fn draw(ctx: &egui::Context, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let Some(open) = view.menu.clone() else { return };
    let (list, footer) = entries(state, &open.id);
    let mut open = open;
    let pressed = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let enabled_rows = |l: &[Entry]| {
        l.iter()
            .enumerate()
            .filter(|(_, e)| e.enabled)
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let main = enabled_rows(&list);
    let mut chosen: Option<Pick> = None;
    {
        let (rows, cursor) = match open.sub {
            Some(s) => (enabled_rows(&list[open.cursor].sub), s),
            None => (main.clone(), open.cursor),
        };
        let at = rows.iter().position(|&r| r == cursor);
        let step = |d: i32| -> usize {
            if rows.is_empty() {
                return cursor;
            }
            let i = at.map_or(0, |a| (a as i32 + d).rem_euclid(rows.len() as i32) as usize);
            rows[i]
        };
        if pressed(Key::ArrowDown) {
            let next = step(1);
            match open.sub.as_mut() {
                Some(s) => *s = next,
                None => open.cursor = next,
            }
        }
        if pressed(Key::ArrowUp) {
            let next = step(-1);
            match open.sub.as_mut() {
                Some(s) => *s = next,
                None => open.cursor = next,
            }
        }
    }
    if open.sub.is_none() && !main.contains(&open.cursor) {
        open.cursor = main.first().copied().unwrap_or(0);
    }
    let into_sub = |open: &mut Open| {
        let first = list[open.cursor].sub.iter().position(|e| e.enabled);
        if let Some(first) = first {
            open.sub = Some(first);
        }
    };
    if pressed(Key::ArrowRight) && open.sub.is_none() && list[open.cursor].pick.is_none() {
        into_sub(&mut open);
    }
    if pressed(Key::ArrowLeft) {
        open.sub = None;
    }
    if pressed(Key::Enter) || pressed(Key::Space) {
        match open.sub {
            Some(s) => chosen = list[open.cursor].sub.get(s).and_then(|e| e.pick.clone()),
            None => match &list[open.cursor].pick {
                Some(p) if list[open.cursor].enabled => chosen = Some(p.clone()),
                None => into_sub(&mut open),
                _ => {}
            },
        }
    }
    if pressed(Key::Escape) {
        if open.sub.is_some() {
            open.sub = None;
        } else {
            view.menu = None;
            return;
        }
    }

    let mut rects: Vec<Rect> = vec![];
    let mut sub_at: Option<Pos2> = None;
    let area = egui::Area::new(egui::Id::unique("context-menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(open.at)
        .constrain(true)
        .show(ctx, |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(egui::RichText::new(&open.id).font(mono(11.5)).color(palette::MUTED));
                for (i, e) in list.iter().enumerate() {
                    if e.rule {
                        ui.separator();
                    }
                    let hot = open.cursor == i;
                    let response = row(ui, e, hot && open.sub.is_none() || hot && e.pick.is_none());
                    if e.pick.is_none() && hot && open.sub.is_some() {
                        sub_at = Some(response.rect.right_top());
                    }
                    if response.hovered() && e.enabled && open.cursor != i {
                        open.cursor = i;
                        open.sub = None;
                        if e.pick.is_none() {
                            into_sub(&mut open);
                        }
                    }
                    if response.clicked() && e.enabled {
                        match &e.pick {
                            Some(p) => chosen = Some(p.clone()),
                            None => into_sub(&mut open),
                        }
                    }
                }
                if let Some(footer) = &footer {
                    ui.separator();
                    ui.label(egui::RichText::new(footer).color(palette::MUTED).size(11.5));
                }
            });
        });
    rects.push(area.response.rect);
    if let (Some(s), Some(at)) = (open.sub, sub_at) {
        let sub = &list[open.cursor].sub;
        let area = egui::Area::new(egui::Id::unique("context-submenu"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .constrain(true)
            .show(ctx, |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for (i, e) in sub.iter().enumerate() {
                        let response = row(ui, e, s == i);
                        if response.hovered() && e.enabled {
                            open.sub = Some(i);
                        }
                        if response.clicked() && e.enabled {
                            chosen = e.pick.clone();
                        }
                    }
                });
            });
        rects.push(area.response.rect);
    }
    let outside = ctx.input(|i| {
        i.pointer.any_pressed()
            && i.pointer
                .interact_pos()
                .is_some_and(|p| rects.iter().all(|r| !r.contains(p)))
    });
    view.menu = if outside { None } else { Some(open.clone()) };
    if let Some(p) = chosen {
        pick(ctx, state, view, &open.id, &p, actions);
    }
}

/// One entry: the label, and the key or command in grey on the right.
fn row(ui: &mut egui::Ui, e: &Entry, hot: bool) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(WIDTH, ROW), Sense::click());
    let p = ui.painter_at(rect);
    let (fill, text, hint) = match (hot && e.enabled, e.enabled) {
        (true, _) => (palette::LANE, egui::Color32::WHITE, egui::Color32::WHITE),
        (false, true) => (egui::Color32::TRANSPARENT, palette::TEXT, palette::MUTED),
        (false, false) => (egui::Color32::TRANSPARENT, palette::FAINT, palette::FAINT),
    };
    p.rect_filled(rect, 2.0, fill);
    p.text(
        pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        &e.label,
        body(12.5),
        text,
    );
    let right = if e.pick.is_none() { "›" } else { &e.hint };
    let font = if e.command { mono(11.0) } else { body(11.0) };
    p.text(
        pos2(rect.right() - 10.0, rect.center().y),
        Align2::RIGHT_CENTER,
        right,
        font,
        hint,
    );
    if hot && e.enabled {
        p.rect_stroke(
            rect.shrink(0.5),
            2.0,
            Stroke::new(1.0, palette::FOCUS),
            egui::StrokeKind::Inside,
        );
    }
    let label = if e.hint.is_empty() || e.pick.is_none() {
        e.label.clone()
    } else {
        format!("{}, {}", e.label, e.hint)
    };
    response.widget_info(|| WidgetInfo::labeled(egui::Role::MenuItem, e.enabled, &label));
    response
}

/// The Item menu in the menu bar: the same entries, for the same target.
pub fn item_menu(ui: &mut egui::Ui, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let target = target(state);
    ui.add_enabled_ui(target.is_some(), |ui| {
        ui.menu_button("Item", |ui| {
            let Some(id) = target else { return };
            let (list, footer) = entries(state, &id);
            let mut chosen = None;
            for e in &list {
                if e.rule {
                    ui.separator();
                }
                if e.pick.is_none() {
                    ui.add_enabled_ui(e.enabled, |ui| {
                        ui.menu_button(&e.label, |ui| {
                            for s in &e.sub {
                                let b = egui::Button::new(&s.label).shortcut_text(&s.hint);
                                if ui.add_enabled(s.enabled, b).clicked() {
                                    chosen = s.pick.clone();
                                }
                            }
                        });
                    });
                } else {
                    let b = egui::Button::new(&e.label).shortcut_text(&e.hint);
                    if ui.add_enabled(e.enabled, b).clicked() {
                        chosen = e.pick.clone();
                    }
                }
            }
            if let Some(footer) = footer {
                ui.separator();
                ui.label(egui::RichText::new(footer).color(palette::MUTED).size(11.5));
            }
            if let Some(p) = chosen {
                pick(ui.ctx(), state, view, &id, &p, actions);
            }
        });
    });
}

/// Open the menu for `id` at the pointer: a right-click.
pub fn open_at_pointer(ctx: &egui::Context, view: &mut UiState, id: &str) {
    let at = ctx.input(|i| i.pointer.interact_pos()).unwrap_or_default();
    view.menu = Some(Open::new(id.into(), at));
}
