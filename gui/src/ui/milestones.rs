//! The Milestones tab: every declared milestone in date order, as cards
//! while there are a few, as a list past that. It paints what
//! `milestones::overview` worked out.
//!
//! Cards take real focus, so a screen reader announces each one as the
//! arrows move. The list draws its selection the way the queue does, and
//! isn't focusable, for the same reason the queue's rows aren't.

use eframe::egui::{
    self, Color32, CornerRadius, EventFilter, FocusDirection, Key, Modifiers, Painter, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, UiBuilder, WidgetInfo, pos2, vec2,
};
use jiff::civil::Date;

use super::queue::{body, line, mono, put};
use super::{Action, UiState, palette};
use crate::graph::Node;
use crate::milestones::{self, Summary};
use crate::queue::{Counts, Glyph};
use crate::state::{Msg, State, Step, View};

/// More than this many, and the cards become a list.
pub const CARDS: usize = 6;
const CARD_W: f32 = 280.0;
const GAP: f32 = 12.0;
const LINE: f32 = 18.0;
/// Due items a card lists before "+n more".
const DUE_LINES: usize = 5;
const ROW: f32 = 28.0;

/// The tab's keys, read before anything draws.
pub fn keys(ctx: &egui::Context, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    if view.open_folder.is_some() || state.view != View::Milestones || ctx.text_edit_focused() {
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
            timeline(ui, &list, state.today, selected);
            ui.add_space(12.0);
            if list.len() <= CARDS {
                cards(ui, &list, selected, view, actions);
            } else {
                ui.spacing_mut().item_spacing.y = 0.0;
                for s in &list {
                    row(ui, s, selected == Some(s.id.as_str()), actions);
                }
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new(
                    "Enter or a double-click opens a milestone's page; F filters the queue to its items. \
                     Dates come from roadmap.toml.",
                )
                .color(palette::MUTED),
            );
        });
    });
    view.milestone_focus = false;
}

fn when_colour(s: &Summary) -> Color32 {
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

/// A milestone's hexagon, pointy at the top.
fn hexagon(p: &Painter, c: Pos2, r: f32, fill: Color32, stroke: Stroke) {
    let w = r * 0.87;
    let points = vec![
        pos2(c.x, c.y - r),
        pos2(c.x + w, c.y - r / 2.0),
        pos2(c.x + w, c.y + r / 2.0),
        pos2(c.x, c.y + r),
        pos2(c.x - w, c.y + r / 2.0),
        pos2(c.x - w, c.y - r / 2.0),
    ];
    p.add(Shape::convex_polygon(points, fill, stroke));
}

/// The date axis: months, the past shaded, a red line for today, and a
/// hexagon at each milestone's date with its label above, stacked where
/// labels would overlap. A picture: the cards below carry the same facts.
fn timeline(ui: &mut egui::Ui, list: &[Summary], today: Date, selected: Option<&str>) {
    let dates: Vec<&str> = list.iter().filter_map(|s| s.card.date.as_deref()).collect();
    let axis = milestones::axis(&dates, today);
    let pad = 40.0;
    let width = ui.available_width();
    let p = ui.painter().clone();
    let labels: Vec<String> = list
        .iter()
        .map(|s| {
            let date = s.card.date.as_deref().unwrap_or("");
            format!("{} · {}", s.id, date.get(5..).unwrap_or(date))
        })
        .collect();
    let widths: Vec<f32> = labels
        .iter()
        .map(|l| line(&p, l, mono(11.5), palette::TEXT, f32::INFINITY).size().x)
        .collect();
    let left = ui.cursor().min.x + pad;
    let span = (width - 2.0 * pad).max(10.0);
    let xs: Vec<f32> = list
        .iter()
        .map(|s| {
            let date = s.card.date.as_deref().and_then(|d| d.parse::<Date>().ok());
            left + axis.x(date.unwrap_or(today)) * span
        })
        .collect();
    let rows = milestones::stack(&xs, &widths, 8.0, 3);
    let stacked = rows.iter().copied().max().unwrap_or(0) as f32;
    let height = 70.0 + 16.0 * stacked;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let summary = format!(
        "Timeline from {} to {}, today {today}: {}",
        axis.start,
        axis.end,
        list.iter()
            .map(|s| format!("{} {}", s.id, s.card.date.as_deref().unwrap_or("")))
            .collect::<Vec<_>>()
            .join(", ")
    );
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Image, true, &summary));

    let base = rect.bottom() - 26.0;
    let today_x = left + axis.x(today) * span;
    // The past.
    p.rect_filled(
        Rect::from_min_max(pos2(left, rect.top() + 14.0), pos2(today_x, base + 8.0)),
        0.0,
        palette::HEAD,
    );
    p.line_segment(
        [pos2(left, base), pos2(left + span, base)],
        Stroke::new(1.5, palette::HEAD_RULE),
    );
    for (x, label) in &axis.ticks {
        let x = left + x * span;
        p.line_segment(
            [pos2(x, base - 4.0), pos2(x, base + 4.0)],
            Stroke::new(1.0, palette::MUTED),
        );
        put(
            &p,
            line(&p, label, body(11.0), palette::MUTED, 80.0),
            x + 3.0,
            base + 14.0,
        );
    }
    // Today, its label on whichever side has room.
    p.line_segment(
        [pos2(today_x, rect.top() + 2.0), pos2(today_x, base + 10.0)],
        Stroke::new(1.5, palette::LATE),
    );
    let today_label = line(&p, &format!("today {today}"), body(11.0), palette::LATE, 200.0);
    let tx = if today_x + 4.0 + today_label.size().x > rect.right() {
        today_x - 4.0 - today_label.size().x
    } else {
        today_x + 4.0
    };
    put(&p, today_label, tx, rect.top() + 8.0);
    // The milestones.
    for (n, s) in list.iter().enumerate() {
        let c = pos2(xs[n], base);
        let fill = if s.card.reached {
            palette::LANE_GREY
        } else {
            palette::MILESTONE
        };
        let stroke = if selected == Some(s.id.as_str()) {
            Stroke::new(2.5, palette::LANE)
        } else if s.card.late.is_some() {
            Stroke::new(2.0, palette::LATE)
        } else {
            Stroke::NONE
        };
        hexagon(&p, c, 8.0, fill, stroke);
        let colour = if s.card.reached { palette::FAINT } else { palette::TEXT };
        let galley = line(&p, &labels[n], mono(11.5), colour, f32::INFINITY);
        let y = base - 22.0 - 16.0 * rows[n] as f32;
        put(&p, galley, (xs[n] - widths[n] / 2.0).max(rect.left()), y);
    }
}

/// The segmented bar: shipped in green, then declined in grey, of every
/// item due for it.
pub fn progress_bar(p: &Painter, rect: Rect, counts: &Counts) {
    let round = CornerRadius::same((rect.height() / 2.0) as u8);
    p.rect(
        rect,
        round,
        palette::PAPER,
        Stroke::new(1.0, palette::TAG),
        StrokeKind::Inside,
    );
    let (shipped, declined, total) = counts.progress();
    if total == 0 {
        return;
    }
    let inner = rect.shrink(1.0);
    let part = |n: usize| inner.width() * n as f32 / total as f32;
    let shipped_w = part(shipped);
    if shipped > 0 {
        p.rect_filled(
            Rect::from_min_size(inner.min, vec2(shipped_w, inner.height())),
            round,
            palette::SHIPPED,
        );
    }
    if declined > 0 {
        p.rect_filled(
            Rect::from_min_size(inner.min + vec2(shipped_w, 0.0), vec2(part(declined), inner.height())),
            round,
            palette::SOFT,
        );
    }
}

/// How many lines a card's body takes, to give each row of cards one
/// height.
fn card_lines(s: &Summary) -> usize {
    let due = s.due.len().min(DUE_LINES) + usize::from(s.due.len() > DUE_LINES);
    let closed = if s.card.reached {
        s.closed.len().min(DUE_LINES)
    } else {
        0
    };
    let body = (due + closed).max(1);
    let waiting = usize::from(!s.waiting.is_empty());
    2 + body + waiting + 1
}

/// The cards, a row at a time: as many as fit across, each row as tall as
/// its tallest card.
fn cards(ui: &mut egui::Ui, list: &[Summary], selected: Option<&str>, view: &UiState, actions: &mut Vec<Action>) {
    let across = (((ui.available_width() + GAP) / (CARD_W + GAP)).floor() as usize).max(1);
    for chunk in list.chunks(across) {
        let lines = chunk.iter().map(card_lines).max().unwrap_or(4);
        let height = 24.0 + lines as f32 * LINE + 10.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for s in chunk {
                card(ui, s, height, selected == Some(s.id.as_str()), view, actions);
            }
        });
        ui.add_space(GAP);
    }
}

/// A small tag after a due item: its state, or what it waits on.
/// A small tag after a due item: its state, or what it waits on. It takes
/// the room left on the line and no more, cutting its text with "…" (the
/// full text on hover); with almost no room left it is left out.
fn due_tag(ui: &mut egui::Ui, text: &str, colour: Color32, fill: Color32) {
    let room = ui.available_width() - 8.0;
    if room < 24.0 {
        return;
    }
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, colour))
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(4, 0));
    let shown = frame.show(ui, |ui| {
        ui.set_max_width(room);
        let ink = if fill == palette::PAPER { colour } else { palette::PAPER };
        ui.add(egui::Label::new(RichText::new(text).font(mono(10.5)).color(ink)).truncate())
    });
    shown.inner.on_hover_text(text);
}

fn card(ui: &mut egui::Ui, s: &Summary, height: f32, selected: bool, view: &UiState, actions: &mut Vec<Action>) {
    let (rect, _) = ui.allocate_exact_size(vec2(CARD_W, height), Sense::hover());
    let id = ui.scope_id().with(("milestone-card", &s.id));
    // The card first, so the item links drawn on it afterwards win clicks.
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

    // A reached milestone is history: the whole card is drawn faded.
    let opacity = if s.card.reached { 0.7 } else { 1.0 };
    let mut p = ui.painter_at(rect.expand(3.0));
    p.multiply_opacity(opacity);
    p.rect(
        rect,
        CornerRadius::same(4),
        palette::STRIP,
        Stroke::new(1.0, palette::TAG),
        StrokeKind::Inside,
    );
    let ring = if response.has_focus() {
        Some(palette::FOCUS)
    } else if selected {
        Some(palette::LANE)
    } else {
        None
    };
    if let Some(colour) = ring {
        p.rect_stroke(
            rect.expand(1.0),
            CornerRadius::same(5),
            Stroke::new(2.0, colour),
            StrokeKind::Outside,
        );
    }

    // Top to bottom, whatever the row around it lays out.
    let mut inner = ui.new_child(
        UiBuilder::new()
            .max_rect(rect.shrink2(vec2(10.0, 6.0)))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    inner.multiply_opacity(opacity);
    inner.spacing_mut().item_spacing.y = 2.0;
    let ui = &mut inner;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new(format!("{} {}", glyph(s), s.id))
                .font(mono(12.5))
                .color(palette::MILESTONE_TEXT),
        );
        ui.add(egui::Label::new(RichText::new(format!("— {}", s.title)).color(palette::TEXT)).truncate());
    });
    ui.label(RichText::new(&s.when).font(mono(11.0)).color(when_colour(s)));
    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    ui.painter().line_segment(
        [rule.left_center(), rule.right_center()],
        Stroke::new(1.0, palette::RULE),
    );

    for d in s.due.iter().take(DUE_LINES) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(&d.position).font(mono(11.0)).color(palette::MUTED));
            if ui.link(RichText::new(&d.id).size(12.0)).clicked() {
                actions.push(Action::Msg(Msg::Visit(Node::Item(d.id.clone()))));
            }
            match d.glyph {
                Glyph::Ready => due_tag(ui, "● ready", palette::LANE, palette::LANE),
                Glyph::Later => due_tag(ui, "◌ in Later", palette::LANE_GREY, palette::PAPER),
                Glyph::Blocked => due_tag(ui, "⊘ blocked", palette::BLOCKED, palette::PAPER),
                _ => {}
            }
            if d.gate {
                due_tag(ui, "gate", palette::MUTED, palette::PAPER);
            }
            if let Some(first) = d.waits.first() {
                let more = if d.waits.len() > 1 {
                    format!(" +{}", d.waits.len() - 1)
                } else {
                    String::new()
                };
                due_tag(ui, &format!("waits ↑{first}{more}"), palette::FAINT, palette::PAPER);
            }
        });
    }
    if s.due.len() > DUE_LINES {
        ui.label(RichText::new(format!("+{} more", s.due.len() - DUE_LINES)).color(palette::MUTED));
    }
    if s.card.reached {
        for c in s.closed.iter().take(DUE_LINES) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let colour = if c.declined {
                    palette::FAINT
                } else {
                    palette::SHIPPED_TEXT
                };
                due_tag(
                    ui,
                    if c.declined { "declined" } else { "shipped" },
                    colour,
                    palette::PAPER,
                );
                if ui.link(RichText::new(&c.id).size(12.0)).clicked() {
                    actions.push(Action::Msg(Msg::Visit(Node::Item(c.id.clone()))));
                }
                if let Some(pr) = c.outcome.strip_prefix("shipped as ") {
                    ui.label(RichText::new(pr).color(palette::MUTED));
                }
            });
        }
    }
    if s.due.is_empty() && !(s.card.reached && !s.closed.is_empty()) {
        ui.label(RichText::new("No items due yet.").color(palette::FAINT));
    }
    if !s.waiting.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(format!("Waits on it: {}", s.waiting.join(", ")))
                    .size(11.5)
                    .color(palette::MUTED),
            )
            .truncate(),
        );
    }
    ui.label(RichText::new(s.footer()).size(11.5).color(palette::MUTED));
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
        (s.when.clone(), mono(11.5), when_colour(s), 220.0),
        (s.footer(), body(12.0), palette::MUTED, 300.0),
    ] {
        put(&p, line(&p, &text, font, colour, width - 10.0), x, y);
        x += width;
    }
    progress_bar(&p, Rect::from_min_size(pos2(x, y - 3.0), vec2(120.0, 6.0)), &s.counts);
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
                "milestone, v0, V0, √ reached 11-01, nothing due",
                "milestone, v1, V1, 2026-12-31 · in 34 days, 2 due open, 1 needed first · 1 closed",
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
        h.get_by_label("2 due open, 1 needed first");
        h.get_by_label("Still to land: 3");
        h.get_by_label("Closed for v1: 1");
        h.get_by_label("Waits on v1: 0");
        // The three panels sit side by side in the window, and a panel's
        // lines run top to bottom.
        let tops: Vec<f32> = ["Still to land: 3", "Closed for v1: 1", "Waits on v1: 0"]
            .iter()
            .map(|l| h.get_by_label(l).rect().top())
            .collect();
        assert!(tops.iter().all(|t| (t - tops[0]).abs() < 1.0), "{tops:?}");
        assert!(h.get_by_label("Waits on v1: 0").rect().right() < 1400.0);
        let (first, last) = (h.get_by_label("a").rect(), h.get_by_label("b").rect());
        assert!(last.top() > first.top() && (last.left() - first.left()).abs() < 1.0);
        h.get_by_label("1 of 3 due items closed");
        let bar = h.get_by_role(egui::accesskit::Role::ProgressIndicator);
        assert_eq!(
            bar.accesskit_node().label().as_deref(),
            Some("1 of 3 due items closed, 2 open")
        );
    }

    #[test]
    fn the_tab_has_a_timeline_and_cards_that_list_their_items() {
        let mut h = window(0);
        command(&mut h, Key::Num2);
        h.get_by_label_contains("Timeline from 2026-05-01 to 2027-01-01");
        // v1's card lists a and b, inside the card, one under the other.
        let card = h.get_by_label_contains("milestone, v1,").rect();
        let (a, b) = (h.get_by_label("a").rect(), h.get_by_label("b").rect());
        assert!(card.contains_rect(a) && card.contains_rect(b), "{card:?} {a:?} {b:?}");
        assert!(b.top() > a.top(), "one under the other");
        h.get_by_label("a").click();
        h.run();
        assert_eq!(h.state().0.view, View::Item("a".into()));
    }

    #[test]
    fn a_chip_in_a_queue_row_opens_its_milestone() {
        let mut h = window(0);
        h.get_all_by_label("◆ v1").next().unwrap().click();
        h.run();
        assert_eq!(h.state().0.view, View::Milestone("v1".into()));
    }

    #[test]
    fn a_long_tag_is_cut_to_fit_its_card() {
        let long = "a-dependency-with-a-name-far-too-long-for-any-card";
        let s = snap(
            vec![open(long, "now", 1, &[]), open("b", "now", 2, &[long])],
            vec![],
            vec![milestone("v1", "2026-12-31", false, &["b"], &[])],
        );
        let mut h = window_with(s, "b", [1400.0, 900.0]);
        command(&mut h, Key::Num2);
        let card = h.get_by_label_contains("milestone, v1,").rect();
        let tag = h.get_by_label_contains("waits ↑a-dependency").rect();
        assert!(card.contains_rect(tag), "{card:?} {tag:?}");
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

#[cfg(test)]
mod small_windows {
    use super::super::graph::tests::window_with;
    use crate::graph::tests::{milestone, snap};
    use crate::queue::tests::{closed, open};
    use eframe::egui::{Key, Modifiers};

    /// Every view, drawn in windows down to a sliver, as dragging the
    /// window's corner does: nothing may panic.
    #[test]
    fn every_view_survives_a_tiny_window() {
        for size in [[1.0, 1.0], [40.0, 30.0], [120.0, 90.0], [300.0, 200.0], [640.0, 120.0]] {
            let s = snap(
                vec![open("a", "now", 1, &[]), open("b", "now", 2, &["a", "old"])],
                vec![closed("old", "shipped", &[], &[])],
                vec![milestone("v1", "2026-12-31", false, &["a", "b", "old"], &["b"])],
            );
            let mut h = window_with(s, "b", [1400.0, 800.0]);
            h.set_size(size.into());
            // A small window may keep a scroll area animating: step, don't
            // wait for it to settle.
            let key = |h: &mut egui_kittest::Harness<'_, _>, modifiers, key| {
                h.key_press_modifiers(modifiers, key);
                h.run_steps(8);
            };
            key(&mut h, Modifiers::NONE, Key::Enter);
            key(&mut h, Modifiers::COMMAND, Key::Num2);
            key(&mut h, Modifiers::NONE, Key::Enter);
            key(&mut h, Modifiers::COMMAND, Key::Num1);
        }
    }
}
