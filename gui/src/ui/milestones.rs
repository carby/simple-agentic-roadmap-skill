//! The Milestones tab: every declared milestone in date order, as cards
//! while there are a few, as a list past that. It paints what
//! `milestones::overview` worked out.
//!
//! Cards take real focus, so a screen reader announces each one as the
//! arrows move. The list draws its selection the way the queue does, and
//! isn't focusable, for the same reason the queue's rows aren't.

use eframe::egui::{
    self, CornerRadius, EventFilter, FocusDirection, Key, Modifiers, Painter, Rect, RichText, Sense, Stroke,
    StrokeKind, WidgetInfo, pos2, vec2,
};

use super::queue::{body, line, mono, put};
use super::{Action, UiState, palette};
use crate::graph::Node;
use crate::milestones::{self, Summary};
use crate::state::{Msg, State, Step, View};

/// More than this many, and the cards become a list.
pub const CARDS: usize = 6;
const CARD: [f32; 2] = [260.0, 120.0];
const ROW: f32 = 28.0;

/// The tab's keys, read before anything draws.
pub fn keys(ctx: &egui::Context, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    if view.open_path.is_some() || state.view != View::Milestones || ctx.text_edit_focused() {
        return;
    }
    let pressed = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    let mut moved = false;
    for (key, step) in [
        (Key::ArrowDown, Step::By(1)),
        (Key::ArrowRight, Step::By(1)),
        (Key::J, Step::By(1)),
        (Key::ArrowUp, Step::By(-1)),
        (Key::ArrowLeft, Step::By(-1)),
        (Key::K, Step::By(-1)),
        (Key::Home, Step::Home),
        (Key::End, Step::End),
    ] {
        if pressed(key) {
            actions.push(Action::Msg(Msg::MoveMilestone(step)));
            moved = true;
        }
    }
    if moved {
        // The cards move focus themselves; egui mustn't as well.
        ctx.memory_mut(|m| m.move_focus(FocusDirection::None));
        view.milestone_focus = true;
    }
    if let Some(m) = &state.milestone_selected {
        if pressed(Key::Enter) {
            actions.push(Action::Msg(Msg::Visit(Node::Milestone(m.clone()))));
        }
        if pressed(Key::F) {
            actions.push(Action::Msg(Msg::FilterTo(m.clone())));
        }
    }
    if pressed(Key::Escape) {
        actions.push(Action::Msg(Msg::Escape));
    }
}

pub fn toolbar(ui: &mut egui::Ui, state: &State, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        super::tabs(ui, state, actions);
        ui.separator();
        ui.label(RichText::new("Enter opens a milestone · F filters the queue to it").color(palette::FAINT));
    });
}

pub fn tab(ui: &mut egui::Ui, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let Some(snapshot) = &state.snapshot else { return };
    let list = milestones::overview(snapshot, state.today);
    let selected = state.milestone_selected.as_deref();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            if list.is_empty() {
                ui.label(RichText::new("No milestones: roadmap.toml declares none.").color(palette::MUTED));
                return;
            }
            if list.len() <= CARDS {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(14.0, 14.0);
                    for s in &list {
                        card(ui, s, selected == Some(s.id.as_str()), view, actions);
                    }
                });
            } else {
                ui.spacing_mut().item_spacing.y = 0.0;
                for s in &list {
                    row(ui, s, selected == Some(s.id.as_str()), actions);
                }
            }
        });
    });
    view.milestone_focus = false;
}

fn when_colour(s: &Summary) -> egui::Color32 {
    if s.card.late.is_some() {
        palette::LATE
    } else if s.card.reached {
        palette::SHIPPED_TEXT
    } else {
        palette::MUTED
    }
}

fn glyph(s: &Summary) -> &'static str {
    if s.card.reached { "√" } else { "◆" }
}

/// A thin bar: shipped of shipped plus due open.
pub fn progress_bar(p: &Painter, rect: Rect, (done, of): (usize, usize)) {
    p.rect_filled(rect, CornerRadius::same(2), palette::RULE);
    if of > 0 && done > 0 {
        let w = rect.width() * done as f32 / of as f32;
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(w, rect.height())),
            CornerRadius::same(2),
            palette::SHIPPED,
        );
    }
}

fn card(ui: &mut egui::Ui, s: &Summary, selected: bool, view: &UiState, actions: &mut Vec<Action>) {
    let (rect, _) = ui.allocate_exact_size(vec2(CARD[0], CARD[1]), Sense::hover());
    let id = ui.scope_id().with(("milestone-card", &s.id));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, s.label()));
    if selected && view.milestone_focus {
        response.request_focus();
    }
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                id,
                EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..EventFilter::default()
                },
            )
        });
    }
    if (response.clicked() || response.gained_focus()) && !selected {
        actions.push(Action::Msg(Msg::SelectMilestone(s.id.clone())));
    }
    if response.double_clicked() {
        actions.push(Action::Msg(Msg::Visit(Node::Milestone(s.id.clone()))));
    }

    let p = ui.painter_at(rect.expand(3.0));
    let fill = if selected { palette::STRIP } else { palette::PAPER };
    p.rect(
        rect,
        CornerRadius::same(5),
        fill,
        Stroke::new(1.2, palette::MILESTONE),
        StrokeKind::Inside,
    );
    let (x, w) = (rect.left() + 12.0, rect.width() - 24.0);
    let top = rect.top();
    put(
        &p,
        line(
            &p,
            &format!("{} {}", glyph(s), s.id),
            mono(12.5),
            palette::MILESTONE_TEXT,
            w,
        ),
        x,
        top + 16.0,
    );
    put(&p, line(&p, &s.title, body(13.0), palette::TEXT, w), x, top + 36.0);
    put(&p, line(&p, &s.when, mono(11.5), when_colour(s), w), x, top + 56.0);
    put(
        &p,
        line(&p, &s.counts.phrase(), body(12.0), palette::MUTED, w),
        x,
        top + 76.0,
    );
    progress_bar(
        &p,
        Rect::from_min_size(pos2(x, top + 96.0), vec2(w, 6.0)),
        s.counts.progress(),
    );
    if response.has_focus() {
        p.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(6),
            Stroke::new(2.0, palette::FOCUS),
            StrokeKind::Outside,
        );
    }
    response.on_hover_text(s.counts.progress_text());
}

fn row(ui: &mut egui::Ui, s: &Summary, selected: bool, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::CLICK);
    response.widget_info(|| WidgetInfo::selected(egui::Role::ListItem, true, selected, s.label()));
    if response.clicked() {
        actions.push(Action::Msg(Msg::SelectMilestone(s.id.clone())));
    }
    if response.double_clicked() {
        actions.push(Action::Msg(Msg::Visit(Node::Milestone(s.id.clone()))));
    }
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 0.0, if selected { palette::SELECTED } else { palette::PAPER });
    p.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0, palette::RULE),
    );
    let y = rect.center().y;
    let mut x = rect.left() + 8.0;
    for (text, font, colour, width) in [
        (
            format!("{} {}", glyph(s), s.id),
            mono(12.0),
            palette::MILESTONE_TEXT,
            200.0,
        ),
        (s.title.clone(), body(13.0), palette::TEXT, 300.0),
        (s.when.clone(), mono(11.5), when_colour(s), 170.0),
        (s.counts.phrase(), body(12.0), palette::MUTED, 300.0),
    ] {
        put(&p, line(&p, &text, font, colour, width - 10.0), x, y);
        x += width;
    }
    progress_bar(
        &p,
        Rect::from_min_size(pos2(x, y - 3.0), vec2(120.0, 6.0)),
        s.counts.progress(),
    );
    if selected {
        p.rect_stroke(
            rect.shrink(1.0),
            0.0,
            Stroke::new(2.0, palette::FOCUS),
            StrokeKind::Inside,
        );
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::super::UiState;
    use super::super::graph::tests::{press, window_with};
    use crate::graph::tests::{milestone, snap};
    use crate::queue::tests::{closed, open};
    use crate::state::{State, View};
    use eframe::egui::{self, Key, Modifiers};

    type Window = Harness<'static, (State, UiState)>;

    /// a and b due for v1 (b waits on c, needed first), old shipped for
    /// it; `extra` more milestones after it.
    fn window(extra: usize) -> Window {
        let mut milestones = vec![
            milestone("v0", "2026-06-01", true, &[], &[]),
            milestone("v1", "2026-12-31", false, &["a", "b", "old"], &[]),
        ];
        for n in 0..extra {
            milestones.push(milestone(
                &format!("x{n}"),
                &format!("2027-0{}-01", n % 9 + 1),
                false,
                &[],
                &[],
            ));
        }
        let s = snap(
            vec![
                open("a", "now", 1, &[]),
                open("b", "now", 2, &["c"]),
                open("c", "next", 1, &[]),
            ],
            vec![closed("old", "shipped", &[], &[])],
            milestones,
        );
        window_with(s, "a", [1400.0, 900.0])
    }

    fn command(h: &mut Window, key: Key) {
        h.key_press_modifiers(Modifiers::COMMAND, key);
        h.run();
    }

    fn labels(h: &Window, role: egui::accesskit::Role) -> Vec<String> {
        h.query_all_by_role(role)
            .filter_map(|n| n.accesskit_node().label())
            .filter(|l| l.starts_with("milestone, "))
            .collect()
    }

    #[test]
    fn ctrl_2_shows_a_card_for_each_milestone_in_date_order() {
        let mut h = window(0);
        command(&mut h, Key::Num2);
        assert_eq!(h.state().0.view, View::Milestones);
        assert_eq!(
            labels(&h, egui::accesskit::Role::Button),
            [
                "milestone, v0, V0, reached 11-01, 0 due open, 0 needed first · 0 closed",
                "milestone, v1, V1, due 12-31 · in 34 d, 2 due open, 1 needed first · 1 closed",
            ]
        );
        assert!(labels(&h, egui::accesskit::Role::ListItem).is_empty());
    }

    #[test]
    fn enter_opens_the_selected_milestones_page() {
        let mut h = window(0);
        command(&mut h, Key::Num2);
        // v1, the first unreached, is selected; ↑ then ↓ comes back to it.
        press(&mut h, Key::ArrowUp);
        press(&mut h, Key::ArrowDown);
        press(&mut h, Key::Enter);
        assert_eq!(h.state().0.view, View::Milestone("v1".into()));
        h.get_by_label("2 due open, 1 needed first · 1 closed");
        h.get_by_label("Still to land: 3");
        h.get_by_label("Closed: 1");
        h.get_by_label_contains("1 shipped of 3");
    }

    #[test]
    fn a_chip_in_a_queue_row_opens_its_milestone() {
        let mut h = window(0);
        h.get_all_by_label("◆ v1").next().unwrap().click();
        h.run();
        assert_eq!(h.state().0.view, View::Milestone("v1".into()));
    }

    #[test]
    fn past_six_the_cards_become_a_list() {
        let mut h = window(5);
        command(&mut h, Key::Num2);
        assert_eq!(labels(&h, egui::accesskit::Role::ListItem).len(), 7);
        assert!(labels(&h, egui::accesskit::Role::Button).is_empty());
    }

    #[test]
    fn ctrl_1_and_ctrl_2_work_from_every_view() {
        let mut h = window(0);
        command(&mut h, Key::Num2);
        command(&mut h, Key::Num1);
        assert_eq!(h.state().0.view, View::Queue);
        press(&mut h, Key::Enter);
        assert_eq!(h.state().0.view, View::Item("a".into()));
        command(&mut h, Key::Num2);
        assert_eq!(h.state().0.view, View::Milestones);
        press(&mut h, Key::Enter);
        command(&mut h, Key::Num1);
        assert_eq!(h.state().0.view, View::Queue);
    }

    #[test]
    fn esc_on_the_tab_keeps_the_queues_filter() {
        let mut h = window(0);
        h.state_mut().0.options.filter = Some("v1".into());
        command(&mut h, Key::Num2);
        press(&mut h, Key::Escape);
        assert_eq!(h.state().0.view, View::Milestones);
        assert_eq!(h.state().0.options.filter.as_deref(), Some("v1"));
        press(&mut h, Key::F);
        assert_eq!(h.state().0.view, View::Queue);
    }
}
