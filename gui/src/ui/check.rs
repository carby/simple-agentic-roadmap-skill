//! check's problems on screen: the Check panel beside the queue, the band
//! on an item's page, and check's part of the status bar. The CLI's words
//! are shown as they are; nothing here suggests a fix.

use eframe::egui::{self, Key, Modifiers, RichText};

use super::{Action, UiState, palette};
use crate::check::{self, CheckProblem};
use crate::graph::Node;
use crate::state::{Msg, State, View};

/// The panel's width, as the sketches have it.
pub const WIDTH: f32 = 300.0;
/// How many of an item's problems its band shows before "and n more".
pub const BAND_LINES: usize = 3;

/// What the panel remembers between frames.
#[derive(Default)]
pub struct Panel {
    /// Folded to a narrow tab that still shows the count.
    pub collapsed: bool,
    /// Give this entry focus when it next draws: a problem's key, or `§`
    /// and a path for a file's heading.
    pub focus: Option<String>,
    /// The entry that had focus, and its place, so a reload that changes
    /// the problems keeps the person's place.
    current: Option<String>,
    at: usize,
    /// An entry had focus last frame: the panel then takes the keys.
    pub has_focus: bool,
    /// The entries in order, as last drawn.
    order: Vec<String>,
    /// The item whose band shows all of its problems.
    pub band_open: Option<String>,
}

fn heading_key(path: &str) -> String {
    format!("§{path}")
}

/// Whether the panel shows: on the queue, while check reports problems.
pub fn shows(state: &State) -> bool {
    state.view == View::Queue && state.snapshot.is_some() && !state.check_problems().is_empty()
}

/// F8, the status bar or the View menu: the queue, with the panel open and
/// focused on the page's item if it has problems, else on the first file.
pub fn open(state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let Some(snapshot) = &state.snapshot else {
        return;
    };
    let groups = check::groups(state.check_problems(), snapshot);
    let Some(first) = groups.first() else {
        return;
    };
    let page_path = match &state.view {
        View::Item(id) => item_path(state, id),
        _ => None,
    };
    let target = page_path
        .filter(|p| groups.iter().any(|g| &g.path == p))
        .unwrap_or_else(|| first.path.clone());
    view.check.collapsed = false;
    view.check.focus = Some(heading_key(&target));
    if state.view != View::Queue {
        // A new entry, so Alt+← goes back to where this started.
        actions.push(Action::Msg(Msg::Show(View::Queue)));
    }
}

fn item_path(state: &State, id: &str) -> Option<String> {
    let s = state.snapshot.as_ref()?;
    s.items
        .iter()
        .chain(&s.archived)
        .find(|i| i.id == id)
        .map(|i| i.path.clone())
}

/// The panel's keys, while one of its entries has focus. Enter is the
/// focused button's own click.
pub fn keys(ctx: &egui::Context, view: &mut UiState) {
    let pressed = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let n = view.check.order.len();
    if pressed(Key::Escape) {
        // Back to the queue and its selection.
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        view.check.has_focus = false;
        return;
    }
    if n == 0 {
        return;
    }
    let at = view.check.at.min(n - 1);
    let to = if pressed(Key::ArrowDown) || pressed(Key::J) {
        Some((at + 1).min(n - 1))
    } else if pressed(Key::ArrowUp) || pressed(Key::K) {
        Some(at.saturating_sub(1))
    } else if pressed(Key::Home) {
        Some(0)
    } else if pressed(Key::End) {
        Some(n - 1)
    } else {
        None
    };
    if let Some(to) = to {
        view.check.focus = Some(view.check.order[to].clone());
    }
}

/// Tab from the queue: into the panel, where it was left.
pub fn enter(view: &mut UiState) {
    let target = view
        .check
        .current
        .clone()
        .filter(|k| view.check.order.contains(k))
        .or_else(|| view.check.order.first().cloned());
    view.check.focus = target;
}

/// The Check panel, or its folded tab. Drawn before the queue, so it takes
/// the right edge.
pub fn panel(ui: &mut egui::Ui, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let (Some(snapshot), true) = (&state.snapshot, shows(state)) else {
        view.check.order.clear();
        view.check.has_focus = false;
        return;
    };
    let problems = state.check_problems();
    let heading = format!("Check: {}", check::count(problems.len()));
    if view.check.collapsed {
        view.check.has_focus = false;
        egui::Panel::right("check-tab").resizable(false).show(ui, |ui| {
            let tab = ui
                .add(egui::Button::new(
                    RichText::new(format!("Check\n({})", problems.len())).color(palette::LATE),
                ))
                .on_hover_text(format!("{heading}: show the panel  F8"));
            if tab.clicked() {
                view.check.collapsed = false;
                enter(view);
            }
        });
        return;
    }
    let groups = check::groups(problems, snapshot);
    let was_focused = view.check.has_focus;
    let mut order = Vec::new();
    let mut focused: Option<(String, usize)> = None;
    egui::Panel::right("check")
        .default_size(WIDTH)
        .min_size(200.0)
        .frame(
            egui::Frame::new()
                .fill(palette::STRIP)
                .inner_margin(egui::Margin::symmetric(8, 6)),
        )
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&heading).strong().color(palette::LATE));
                if state.checking {
                    ui.weak("checking…");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Hide")
                        .on_hover_text("Fold to a narrow tab; F8 shows it again")
                        .clicked()
                    {
                        view.check.collapsed = true;
                    }
                });
            });
            ui.separator();
            if state.checking {
                // The last answer, until the new one arrives.
                ui.multiply_opacity(0.5);
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let width = ui.available_width();
                for group in &groups {
                    let key = heading_key(&group.path);
                    let text = RichText::new(format!("{} ({})", group.heading, group.problems.len())).strong();
                    let r = ui.add(
                        egui::Button::selectable(false, text)
                            .wrap()
                            .min_size(egui::vec2(width, 0.0)),
                    );
                    let r = match &group.id {
                        Some(_) => r.on_hover_text(format!("{}: Enter opens its page", group.path)),
                        None => r.on_hover_text(format!("{}: not in the queue", group.path)),
                    };
                    track(view, &r, &key, &mut order, &mut focused);
                    if r.clicked()
                        && let Some(id) = &group.id
                    {
                        actions.push(Action::Msg(Msg::Visit(Node::Item(id.clone()))));
                    }
                    for p in &group.problems {
                        problem(
                            ui,
                            state,
                            view,
                            group.id.as_deref(),
                            p,
                            width,
                            &mut order,
                            &mut focused,
                            actions,
                        );
                    }
                    ui.add_space(6.0);
                }
            });
        });
    match focused {
        Some((key, at)) => {
            view.check.current = Some(key);
            view.check.at = at;
            view.check.has_focus = true;
        }
        None if was_focused
            && view.check.focus.is_none()
            && !order.is_empty()
            && view.check.current.as_ref().is_none_or(|k| !order.contains(k)) =>
        {
            // The focused problem went away with a reload: the one now in
            // its place takes the focus.
            let at = view.check.at.min(order.len() - 1);
            view.check.focus = Some(order[at].clone());
            view.check.has_focus = true;
        }
        None => view.check.has_focus = view.check.focus.is_some(),
    }
    view.check.order = order;
}

/// Give an entry the focus it was promised, and note whether it has it.
fn track(
    view: &mut UiState,
    r: &egui::Response,
    key: &str,
    order: &mut Vec<String>,
    focused: &mut Option<(String, usize)>,
) {
    if view.check.focus.as_deref() == Some(key) {
        r.request_focus();
        r.scroll_to_me(None);
        view.check.focus = None;
    }
    if r.has_focus() {
        *focused = Some((key.to_string(), order.len()));
    }
    order.push(key.to_string());
}

#[allow(clippy::too_many_arguments)]
fn problem(
    ui: &mut egui::Ui,
    state: &State,
    view: &mut UiState,
    item: Option<&str>,
    p: &CheckProblem,
    width: f32,
    order: &mut Vec<String>,
    focused: &mut Option<(String, usize)>,
    actions: &mut Vec<Action>,
) {
    let mut text = check::line(p);
    if item.is_none() {
        text.push_str("\nnot in the queue: Enter copies the path");
    }
    let r = ui
        .add(
            egui::Button::selectable(false, RichText::new(text).color(palette::TEXT))
                .wrap()
                .min_size(egui::vec2(width, 0.0)),
        )
        .on_hover_text(format!("[{}]: {}", p.rule, check::meaning(&p.rule)));
    track(view, &r, &check::key(p), order, focused);
    if r.clicked() {
        match item {
            Some(id) => actions.push(Action::Msg(Msg::Visit(Node::Item(id.to_string())))),
            None => {
                let path = p.path.clone().unwrap_or_default();
                let at = p.line.map(|l| format!("{path}:{l}")).unwrap_or(path);
                ui.ctx().copy_text(at);
            }
        }
    }
    if !p.ids.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.weak("names");
            for id in &p.ids {
                if ui.link(id).clicked() {
                    actions.push(Action::Msg(Msg::Visit(node(state, id))));
                }
            }
        });
    }
}

/// An id a problem names: a milestone, or else an item.
fn node(state: &State, id: &str) -> Node {
    let milestone = state
        .snapshot
        .as_ref()
        .is_some_and(|s| s.milestones.iter().any(|m| m.id == id));
    if milestone {
        Node::Milestone(id.to_string())
    } else {
        Node::Item(id.to_string())
    }
}

/// The band between an item page's header and its graph, listing the
/// item's own problems. Nothing for a clean item.
pub fn band(ui: &mut egui::Ui, state: &State, id: &str, view: &mut UiState, actions: &mut Vec<Action>) {
    let Some(path) = item_path(state, id) else {
        return;
    };
    let mine: Vec<&CheckProblem> = state
        .check_problems()
        .iter()
        .filter(|p| p.path.as_deref() == Some(path.as_str()))
        .collect();
    if mine.is_empty() {
        return;
    }
    let open = view.check.band_open.as_deref() == Some(id);
    egui::Panel::top("page-problems")
        .frame(
            egui::Frame::new()
                .fill(palette::LATE_FILL)
                .inner_margin(egui::Margin::symmetric(16, 6)),
        )
        .show(ui, |ui| {
            if state.checking {
                ui.multiply_opacity(0.5);
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{} in this item", check::count(mine.len())))
                        .strong()
                        .color(palette::LATE),
                );
                if state.checking {
                    ui.weak("checking…");
                }
                if ui.link("Show in the Check panel").clicked() {
                    open_from_band(view, &path, actions);
                }
                if ui.button("Copy all").clicked() {
                    let all: Vec<String> = mine.iter().map(|p| format!("{path}: {}", check::line(p))).collect();
                    ui.ctx().copy_text(all.join("\n"));
                }
            });
            let shown = if open { mine.len() } else { mine.len().min(BAND_LINES) };
            for p in &mine[..shown] {
                ui.add(egui::Label::new(RichText::new(check::line(p)).color(palette::TEXT)).selectable(true))
                    .on_hover_text(format!("[{}]: {}", p.rule, check::meaning(&p.rule)));
            }
            if mine.len() > BAND_LINES {
                let more = if open {
                    "Show fewer".to_string()
                } else {
                    format!("and {} more", mine.len() - BAND_LINES)
                };
                if ui.link(more).clicked() {
                    view.check.band_open = if open { None } else { Some(id.to_string()) };
                }
            }
        });
}

fn open_from_band(view: &mut UiState, path: &str, actions: &mut Vec<Action>) {
    view.check.collapsed = false;
    view.check.focus = Some(heading_key(path));
    actions.push(Action::Msg(Msg::Show(View::Queue)));
}

/// check's part of the status bar. True when it was clicked, to open the
/// panel.
pub fn status(ui: &mut egui::Ui, state: &State) -> bool {
    if let Some(why) = state.check_gate() {
        ui.label(RichText::new(why).color(palette::MUTED));
        return false;
    }
    let running = if state.checking { " · checking…" } else { "" };
    match &state.check {
        None if state.checking => {
            ui.label(RichText::new("check: checking…").color(palette::MUTED));
            false
        }
        None => false,
        Some(Ok(problems)) if problems.is_empty() => {
            ui.label(RichText::new(format!("check: clean{running}")).color(palette::MUTED));
            false
        }
        Some(Ok(problems)) => {
            let colour = if state.checking {
                palette::LATE.gamma_multiply(0.5)
            } else {
                palette::LATE
            };
            ui.add(
                egui::Button::new(
                    RichText::new(format!("check: {}{running}", check::count(problems.len()))).color(colour),
                )
                .frame(false),
            )
            .on_hover_text("Show the Check panel  F8")
            .clicked()
        }
        Some(Err(problem)) => {
            let (headline, detail) = super::describe(problem);
            ui.label(RichText::new(format!("check didn't run{running}")).color(palette::MILESTONE))
                .on_hover_text(format!("{headline}\n\n{detail}"));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Key;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::super::UiState;
    use super::super::graph::tests::{focused, press, window_with};
    use crate::check::CheckProblem;
    use crate::graph::Node;
    use crate::graph::tests::snap;
    use crate::queue::tests::open;
    use crate::state::{Msg, State, View};

    type Window = Harness<'static, (State, UiState)>;

    fn problem(path: &str, rule: &str, line: Option<u32>, message: &str) -> CheckProblem {
        CheckProblem {
            rule: rule.into(),
            message: message.into(),
            path: Some(path.into()),
            line,
            ..CheckProblem::default()
        }
    }

    fn window(problems: Vec<CheckProblem>) -> Window {
        let mut s = snap(vec![open("a", "now", 1, &[]), open("b", "now", 2, &[])], vec![], vec![]);
        s.version = "3.1.0".into();
        let mut h = window_with(s, "a", [1400.0, 900.0]);
        h.state_mut().0.update(Msg::CheckDone {
            generation: 1,
            result: Ok(problems),
        });
        h.run();
        h
    }

    fn some() -> Vec<CheckProblem> {
        vec![
            problem(
                "items/a.md",
                "links",
                Some(9),
                "links to 'nope.md', which does not exist",
            ),
            problem("items/a.md", "body", None, "has no prose"),
            problem(
                "README.md",
                "generated",
                None,
                "generated block is stale; run `roadmap index`",
            ),
        ]
    }

    #[test]
    fn the_panel_lists_every_problem_the_roadmaps_own_first() {
        let h = window(some());
        h.get_by_label("Check: 3 problems");
        h.get_by_label("README.md (1)");
        h.get_by_label_contains("[generated] generated block is stale; run `roadmap index`\nnot in the queue");
        h.get_by_label("a: A (2)");
        h.get_by_label("[links] L9 links to 'nope.md', which does not exist");
        h.get_by_label("check: 3 problems");
    }

    #[test]
    fn a_clean_roadmap_shows_no_panel_and_says_clean() {
        let h = window(vec![]);
        assert!(h.query_by_label_contains("Check:").is_none());
        h.get_by_label("check: clean");
    }

    #[test]
    fn the_status_bar_focuses_the_panel_and_its_keys_stay_there() {
        let mut h = window(some());
        h.get_by_label("check: 3 problems").click();
        h.run();
        h.run();
        assert_eq!(focused(&h), "README.md (1)");
        press(&mut h, Key::J);
        press(&mut h, Key::J);
        assert_eq!(focused(&h), "a: A (2)");
        assert_eq!(h.state().0.selected.as_deref(), Some("a"), "the queue didn't move");
        press(&mut h, Key::Escape);
        assert_eq!(focused(&h), "");
        assert!(!h.state().1.check.has_focus);
        press(&mut h, Key::J);
        assert_eq!(h.state().0.selected.as_deref(), Some("b"), "j is the queue's again");
    }

    #[test]
    fn enter_on_a_problem_opens_its_item() {
        let mut h = window(some());
        h.get_by_label("[body] has no prose").click();
        h.run();
        assert_eq!(h.state().0.view, View::Item("a".into()));
    }

    #[test]
    fn a_reload_that_fixes_the_focused_problem_keeps_the_place() {
        let mut h = window(some());
        h.state_mut().1.check.focus = Some(crate::check::key(&some()[1]));
        h.run();
        h.run();
        assert_eq!(focused(&h), "[body] has no prose");
        let rest = vec![some()[0].clone(), some()[2].clone()];
        h.state_mut().0.update(Msg::Reload);
        h.state_mut().0.update(Msg::CheckDone {
            generation: 2,
            result: Ok(rest),
        });
        h.run();
        h.run();
        h.run();
        assert_eq!(focused(&h), "[links] L9 links to 'nope.md', which does not exist");
    }

    #[test]
    fn the_item_page_bands_its_own_problems_and_shows_three_at_most() {
        let mut problems = some();
        for n in 0..3 {
            problems.push(problem("items/a.md", "depends", None, &format!("extra {n}")));
        }
        let mut h = window(problems);
        h.state_mut().0.update(Msg::Visit(Node::Item("a".into())));
        h.run();
        h.get_by_label("5 problems in this item");
        h.get_by_label("and 2 more").click();
        h.run();
        h.get_by_label("[depends] extra 2");
        // The status bar from the page: the queue, on this item's file.
        h.get_by_label("check: 6 problems").click();
        h.run();
        h.run();
        assert_eq!(h.state().0.view, View::Queue);
        assert_eq!(focused(&h), "a: A (5)");
    }

    #[test]
    fn a_clean_item_has_no_band() {
        let mut h = window(some());
        h.state_mut().0.update(Msg::Visit(Node::Item("b".into())));
        h.run();
        assert!(h.query_by_label_contains("in this item").is_none());
    }

    #[test]
    fn hide_folds_the_panel_to_a_tab_and_f8_opens_it() {
        let mut h = window(some());
        h.get_by_label("Hide").click();
        h.run();
        assert!(h.query_by_label("Check: 3 problems").is_none());
        h.get_by_label("Check\n(3)");
        press(&mut h, Key::F8);
        h.run();
        h.get_by_label("Check: 3 problems");
    }
}
