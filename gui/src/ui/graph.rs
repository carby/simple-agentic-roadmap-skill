//! The graph page: a header line, the dependency graph `graph::build`
//! worked out, and a collapsed legend. gui-item-page and gui-milestones
//! build their pages around `graph_view`.
//!
//! The cards take real keyboard focus, so Tab reaches them and a screen
//! reader follows them. egui would move focus with the arrow keys by
//! itself, by screen position; a focused card locks the arrows instead,
//! and moves focus the way `Graph::step` says.

use eframe::egui::{
    self, Color32, CornerRadius, EventFilter, FocusDirection, FontId, Key, Modifiers, Painter, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, StrokeKind, TextFormat, WidgetInfo, epaint::CubicBezierShape, pos2,
    text::LayoutJob, vec2,
};

use super::queue::{body, line, mono, pill, put};
use super::{Action, UiState, gutter, palette};
use crate::graph::{CARD_W, Card, Dir, EdgeKind, Graph, Kind, Node, PITCH};
use crate::state::{Msg, State};

/// Around the graph, inside its scroll area.
const MARGIN: f32 = 24.0;
const PAD: f32 = 10.0;
/// The fade at an edge where columns go on past the window, and the chip
/// in it that scrolls to them.
const BAND: f32 = 48.0;
const CHIP: f32 = 28.0;

/// The graph's sideways scroll as last drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GraphScroll {
    pub offset: f32,
    pub viewport: f32,
    pub content: f32,
}

/// The page's own keys, read before anything draws. The arrows and Enter
/// belong to the focused card, in `graph_view`.
pub fn keys(ctx: &egui::Context, state: &State, view: &UiState, actions: &mut Vec<Action>) {
    if view.open_folder.is_some() || state.view.is_overview() || ctx.text_edit_focused() {
        return;
    }
    let pressed = |key: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    if pressed(Key::Escape) {
        actions.push(Action::Msg(Msg::Escape));
    }
    if pressed(Key::G) {
        actions.push(Action::Msg(Msg::CollapseGraph));
    }
    // As typed text, so AltGr layouts work.
    let typed: Vec<String> = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    });
    for text in typed {
        let levels = match text.as_str() {
            "[" => Some((1, 0)),
            "]" => Some((0, 1)),
            "{" => Some((-1, 0)),
            "}" => Some((0, -1)),
            _ => None,
        };
        if let Some((up, down)) = levels {
            actions.push(Action::Msg(Msg::Levels { up, down }));
        }
    }
}

/// The graph around `centre`, or its one-line summary when `collapsed`.
pub fn graph_view(
    ui: &mut egui::Ui,
    g: &Graph,
    centre: &Node,
    collapsed: bool,
    view: &mut UiState,
    actions: &mut Vec<Action>,
) {
    if collapsed {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&g.summary).font(mono(12.0)).color(palette::MUTED));
            ui.label(RichText::new("G shows the graph").color(palette::FAINT));
        });
        return;
    }

    let (min, max) = g.columns();
    let width = ui.available_width();
    // The centre stays where it is in the window; levels past the edge
    // scroll sideways.
    let middle = ((width - CARD_W) / 2.0).max(MARGIN);
    let x0 = middle.max(-(min as f32) * PITCH + MARGIN);
    // Wide enough to scroll the centre back to the middle when the levels
    // on its left push it right, so the left side opens the way the right
    // does: in place, with the rest scrolling.
    let content = vec2(
        width
            .max(x0 + max as f32 * PITCH + CARD_W + MARGIN)
            .max(x0 - middle + width),
        g.height() + 2.0 * MARGIN,
    );
    let shape_key = format!("{}:{min}:{max}", centre.id());
    // Sideways only, so the page's own scroll keeps the mouse wheel.
    let mut area = ScrollArea::horizontal()
        .id_salt("graph")
        .auto_shrink([false, true])
        .max_height(ui.available_height() - 28.0);
    if view.graph_shape != shape_key {
        area = area.horizontal_scroll_offset(x0 - middle);
        view.graph_shape = shape_key;
    }
    if let Some((column, at, keyboard)) = view.graph_anchor.take() {
        // The first new column lands where the end card was.
        let x = x0 + column as f32 * PITCH - at;
        area = area.horizontal_scroll_offset(x.clamp(0.0, (content.x - width).max(0.0)));
        if keyboard && let Some(first) = g.cards.iter().filter(|c| c.column == column).min_by_key(|c| c.row) {
            view.graph_focus = Some(first.key.clone());
        }
    }
    if let Some(x) = view.graph_scroll_to.take() {
        area = area.horizontal_scroll_offset(x);
    }
    let output = area.show(ui, |ui| {
        let viewport_left = ui.clip_rect().left();
        let (rect, _) = ui.allocate_exact_size(content, Sense::hover());
        let origin = rect.min + vec2(x0, MARGIN);
        let rects: Vec<Rect> = (0..g.cards.len())
            .map(|i| {
                let ([x, y], [w, h]) = g.rect(i);
                Rect::from_min_size(origin + vec2(x, y), vec2(w, h))
            })
            .collect();
        let p = ui.painter().clone();
        for edge in &g.edges {
            paint_edge(
                &p,
                rects[edge.from],
                rects[edge.to],
                edge.kind,
                edge.from == g.centre,
                edge.to == g.centre,
            );
        }
        // Around a milestone, what each run of columns holds, in the
        // margin above the cards.
        let milestone_centre = matches!(centre, Node::Milestone(_));
        for h in g.headings.iter().filter(|_| milestone_centre) {
            let left = origin.x + h.from as f32 * PITCH;
            let width = (h.to - h.from) as f32 * PITCH + CARD_W;
            let mut job = LayoutJob::default();
            job.append(
                &h.text.to_uppercase(),
                0.0,
                TextFormat {
                    extra_letter_spacing: 0.6,
                    ..TextFormat::simple(body(11.0), palette::MUTED)
                },
            );
            job.wrap.max_width = width;
            job.wrap.max_rows = 1;
            job.wrap.overflow_character = Some('…');
            let galley = p.layout_job(job);
            p.galley(pos2(left, rect.min.y + 4.0), galley, palette::MUTED);
        }
        for (index, card) in g.cards.iter().enumerate() {
            let at = rects[index].left() - viewport_left;
            draw_card(ui, g, index, card, rects[index], milestone_centre, at, view, actions);
        }
    });
    let scroll = GraphScroll {
        offset: output.state.clamped_offset().x,
        viewport: output.inner_rect.width(),
        content: content.x,
    };
    view.graph_scroll = Some(scroll);
    let first = x0 + min as f32 * PITCH;
    let last = x0 + max as f32 * PITCH + CARD_W;
    let (left, right) = bands(scroll, first, last);
    if left {
        edge_band(ui, output.inner_rect, true, scroll, view);
    }
    if right {
        edge_band(ui, output.inner_rect, false, scroll, view);
    }
    egui::CollapsingHeader::new("Legend")
        .id_salt("graph-legend")
        .default_open(false)
        .show(ui, legend);
}

/// Whether each edge gets a band: a column even partly past it does.
/// `first` and `last` are where the cards start and end in the content.
fn bands(scroll: GraphScroll, first: f32, last: f32) -> (bool, bool) {
    (
        scroll.offset > first + 0.5,
        scroll.offset + scroll.viewport < last - 0.5,
    )
}

/// A fade at one edge of the graph, with a chip that scrolls a window's
/// width that way. The mouse's way to the columns past the edge: the
/// keyboard has the arrows and Tab.
fn edge_band(ui: &mut egui::Ui, viewport: Rect, left: bool, scroll: GraphScroll, view: &mut UiState) {
    let bg = ui.visuals().panel_fill;
    let p = ui.painter_at(viewport);
    let solid = 6.0;
    let steps = 12;
    for i in 0..steps {
        let t = i as f32 / steps as f32;
        let x = solid + t * (BAND - solid);
        let w = (BAND - solid) / steps as f32;
        let alpha = (1.0 - t) * 0.9;
        let rect = if left {
            Rect::from_min_size(pos2(viewport.left() + x, viewport.top()), vec2(w, viewport.height()))
        } else {
            Rect::from_min_size(
                pos2(viewport.right() - x - w, viewport.top()),
                vec2(w, viewport.height()),
            )
        };
        p.rect_filled(rect, 0.0, bg.gamma_multiply(alpha));
    }
    let edge = if left {
        Rect::from_min_size(viewport.left_top(), vec2(solid, viewport.height()))
    } else {
        Rect::from_min_size(
            pos2(viewport.right() - solid, viewport.top()),
            vec2(solid, viewport.height()),
        )
    };
    p.rect_filled(edge, 0.0, bg.gamma_multiply(0.9));
    let cx = if left {
        viewport.left() + 4.0 + CHIP / 2.0
    } else {
        viewport.right() - 4.0 - CHIP / 2.0
    };
    let chip = Rect::from_center_size(
        pos2(cx, viewport.center().y.min(viewport.top() + 120.0)),
        vec2(CHIP, CHIP),
    );
    // Hover only: the chip never takes keyboard focus.
    let id = ui.scope_id().with(("graph-band", left));
    let response = ui.interact(chip, id, Sense::hover());
    let hovered = response.hovered();
    p.rect(
        chip,
        CornerRadius::same(14),
        if hovered { palette::STRIP } else { palette::PAPER },
        Stroke::new(1.0, palette::SOFT),
        StrokeKind::Inside,
    );
    let arrow = if left { "‹" } else { "›" };
    p.text(
        chip.center(),
        egui::Align2::CENTER_CENTER,
        arrow,
        body(16.0),
        palette::MUTED,
    );
    let side = if left { "up" } else { "down" };
    if hovered && ui.input(|i| i.pointer.primary_clicked()) {
        let step = (scroll.viewport - PITCH).max(PITCH);
        let max = (scroll.content - scroll.viewport).max(0.0);
        let to = if left {
            scroll.offset - step
        } else {
            scroll.offset + step
        };
        view.graph_scroll_to = Some(to.clamp(0.0, max));
        ui.ctx().request_repaint();
    }
    response.on_hover_text(format!("Scroll to the levels further {side}"));
}

fn legend(ui: &mut egui::Ui) {
    for line in [
        "Left: what it waits on. Right: what waits on it, and the milestones it is due for.",
        "A filled dot is ready, a hollow one waiting, a dashed card is in Later, ⊘ is blocked on a question.",
        "A tinted card is needed first: not due for the milestone, but something due for it waits on it.",
        "◆ a milestone, √ one that was reached. √ n done folds the closed items; Enter shows them, Back folds them again.",
        "Enter opens a card. On an end card it shows every level that way; Back returns. [ ] add a level, { } take one away. G collapses the graph.",
    ] {
        ui.label(RichText::new(line).color(palette::MUTED));
    }
}

fn paint_edge(p: &Painter, from: Rect, to: Rect, kind: EdgeKind, from_centre: bool, to_centre: bool) {
    // The centre card spans every row: meet it level with the other end.
    let y_from = if from_centre {
        to.center().y.clamp(from.top() + 8.0, from.bottom() - 8.0)
    } else {
        from.center().y
    };
    let y_to = if to_centre {
        y_from.clamp(to.top() + 8.0, to.bottom() - 8.0)
    } else {
        to.center().y
    };
    let (a, b) = (pos2(from.right(), y_from), pos2(to.left() - 4.0, y_to));
    let colour = match kind {
        EdgeKind::Open => palette::LANE,
        EdgeKind::Done => palette::LANE_GREY,
        EdgeKind::Milestone => palette::MILESTONE,
    };
    let dx = (b.x - a.x) / 2.0;
    p.add(CubicBezierShape::from_points_stroke(
        [a, a + vec2(dx, 0.0), b - vec2(dx, 0.0), b],
        false,
        Color32::TRANSPARENT,
        Stroke::new(1.6, colour),
    ));
    // A small arrowhead into the card.
    p.add(Shape::convex_polygon(
        vec![b + vec2(4.0, 0.0), b + vec2(-3.0, -3.5), b + vec2(-3.0, 3.5)],
        colour,
        Stroke::NONE,
    ));
}

fn dashed_rect(p: &Painter, rect: Rect, stroke: Stroke) {
    let points = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    p.extend(Shape::dashed_line(&points, stroke, 5.0, 3.0));
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    ui: &mut egui::Ui,
    g: &Graph,
    index: usize,
    card: &Card,
    rect: Rect,
    milestone_centre: bool,
    at: f32,
    view: &mut UiState,
    actions: &mut Vec<Action>,
) {
    let id = ui.scope_id().with(("graph-card", &card.key));
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &card.label));
    let wanted = view.graph_focus.as_deref();
    if wanted == Some(card.key.as_str()) || (wanted == Some("done") && matches!(card.kind, Kind::Done { .. })) {
        response.request_focus();
        view.graph_focus = None;
    }

    let p = ui.painter_at(rect.expand(3.0));
    paint_card(&p, card, rect, index == g.centre, milestone_centre);

    if response.has_focus() {
        // Keep egui from moving focus with the arrows; this card does.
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
        for (key, dir) in [
            (Key::ArrowUp, Dir::Up),
            (Key::ArrowDown, Dir::Down),
            (Key::ArrowLeft, Dir::Left),
            (Key::ArrowRight, Dir::Right),
        ] {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                // Cancel egui's own move this frame, in case the lock
                // wasn't in place yet.
                ui.memory_mut(|m| m.move_focus(FocusDirection::None));
                if let Some(to) = g.step(index, dir) {
                    view.graph_focus = Some(g.cards[to].key.clone());
                    ui.ctx().request_repaint();
                }
            }
        }
        p.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(5),
            Stroke::new(2.0, palette::FOCUS),
            StrokeKind::Outside,
        );
    }

    if response.clicked() {
        let keyboard = !ui.input(|i| i.pointer.any_click());
        // Where the focus goes after: the card, or what takes its place.
        let mut focus = Some(card.key.clone());
        let msg = match &card.kind {
            Kind::Item { .. } | Kind::Milestone(_) if index != g.centre => card.node.clone().map(Msg::Visit),
            Kind::Done { .. } => Some(Msg::ToggleDone(card.column)),
            Kind::More { first, .. } => {
                focus = Some(first.clone());
                Some(Msg::ShowColumn(card.column))
            }
            Kind::Further { up, .. } => {
                view.graph_anchor = Some((card.column, at, keyboard));
                focus = None;
                Some(Msg::ShowAll { up: *up })
            }
            _ => None,
        };
        if let Some(msg) = msg {
            if keyboard || !matches!(card.kind, Kind::More { .. }) {
                view.graph_focus = focus;
            }
            actions.push(Action::Msg(msg));
        }
    }
    response.on_hover_text(&card.label);
}

/// Text wrapped to `rows` lines at most, cut with "…".
fn wrapped(
    p: &Painter,
    text: &str,
    size: f32,
    colour: Color32,
    width: f32,
    rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(text.to_string(), TextFormat::simple(body(size), colour));
    job.wrap.max_width = width;
    job.wrap.max_rows = rows.max(1);
    job.wrap.overflow_character = Some('…');
    p.layout_job(job)
}

fn paint_card(p: &Painter, card: &Card, rect: Rect, is_centre: bool, milestone_centre: bool) {
    let round = CornerRadius::same(4);
    let inner = rect.width() - 2.0 * PAD;
    let (x, top) = (rect.left() + PAD, rect.top());
    let soft = |p: &Painter| {
        p.rect(rect, round, palette::STRIP, Stroke::NONE, StrokeKind::Inside);
        dashed_rect(p, rect, Stroke::new(1.0, palette::SOFT));
    };
    match &card.kind {
        Kind::Item {
            glyph,
            title,
            needed_first,
            outcome,
            declined,
        } => {
            let later = matches!(glyph, crate::queue::Glyph::Later);
            let archived = outcome.is_some();
            let fill = if *needed_first { palette::NEEDED } else { palette::PAPER };
            let stroke = match glyph {
                crate::queue::Glyph::Blocked => palette::BLOCKED,
                _ if archived || later => palette::LANE_GREY,
                _ => palette::LANE,
            };
            let width = if is_centre { 2.0 } else { 1.2 };
            p.rect(rect, round, fill, Stroke::NONE, StrokeKind::Inside);
            if later {
                dashed_rect(p, rect, Stroke::new(width, stroke));
            } else {
                p.rect_stroke(rect, round, Stroke::new(width, stroke), StrokeKind::Inside);
            }
            gutter::node_glyph(p, pos2(x + 4.0, top + 16.0), *glyph);
            let id = card.node.as_ref().map_or("", |n| n.id());
            let text = if archived { palette::FAINT } else { palette::TEXT };
            put(p, line(p, id, mono(12.0), text, inner - 16.0), x + 14.0, top + 16.0);
            let rows = if is_centre {
                (((rect.height() - 44.0) / 16.0) as usize).max(1)
            } else {
                1
            };
            let galley = wrapped(
                p,
                title,
                12.0,
                if archived { palette::FAINT } else { palette::MUTED },
                inner,
                rows,
            );
            p.galley(pos2(x, top + 26.0), galley, palette::TEXT);
            let tag_y = rect.bottom() - 11.0;
            if *needed_first {
                pill(
                    p,
                    "needed first",
                    x,
                    tag_y,
                    (palette::MILESTONE, palette::CHANGED_FILL, palette::MILESTONE_TEXT),
                    3,
                );
            } else if let Some(o) = outcome {
                let colours = if *declined {
                    (palette::LANE_GREY, palette::PAPER, palette::FAINT)
                } else {
                    (palette::SHIPPED, palette::PAPER, palette::SHIPPED_TEXT)
                };
                pill(p, o, x, tag_y, colours, 3);
            }
        }
        Kind::Milestone(m) if is_centre => {
            // The centre: everything about the milestone, centred, on amber.
            p.rect(
                rect,
                round,
                palette::CHANGED_FILL,
                Stroke::new(2.0, palette::MILESTONE),
                StrokeKind::Inside,
            );
            let glyph = if m.reached { "√" } else { "◆" };
            let id = card.node.as_ref().map_or("", |n| n.id());
            let mut job = LayoutJob {
                halign: egui::Align::Center,
                ..LayoutJob::default()
            };
            let mut add = |text: &str, font: FontId, colour: Color32| {
                job.append(text, 0.0, TextFormat::simple(font, colour));
            };
            add(&format!("{glyph} {id}\n"), mono(18.0), palette::MILESTONE_TEXT);
            add(&format!("{}\n", m.title), body(13.0), palette::TEXT);
            if let Some(date) = &m.date {
                add(&format!("{date}\n"), mono(12.0), palette::MUTED);
            }
            if let Some(c) = &m.counts {
                let (shipped, declined, total) = c.progress();
                add("\n", body(8.0), palette::TEXT);
                // egui's default fonts have no bold: the count stands out by
                // size and colour instead.
                add(&format!("{} of {total}", shipped + declined), body(14.5), palette::TEXT);
                add(" closed\n", body(13.0), palette::MUTED);
                add(
                    &format!("{} due open\n{} needed first", c.due_open.len(), c.needed.len()),
                    body(12.5),
                    palette::MUTED,
                );
            }
            job.wrap.max_width = inner;
            let galley = p.layout_job(job);
            // A centred job lays its rows out around x = 0.
            let pos = pos2(rect.center().x, rect.center().y - galley.size().y / 2.0);
            p.galley(pos, galley, palette::TEXT);
        }
        Kind::Milestone(m) => {
            p.rect(
                rect,
                round,
                palette::PAPER,
                Stroke::new(1.2, palette::MILESTONE),
                StrokeKind::Inside,
            );
            let glyph = if m.reached { "√" } else { "◆" };
            let id = card.node.as_ref().map_or("", |n| n.id());
            put(
                p,
                line(p, &format!("{glyph} {id}"), mono(12.0), palette::MILESTONE_TEXT, inner),
                x,
                top + 16.0,
            );
            put(p, line(p, &m.title, body(12.0), palette::MUTED, inner), x, top + 34.0);
            let (when, colour) = match (m.late, &m.date) {
                (Some(days), _) => (format!("late {days} d"), palette::LATE),
                _ if m.reached => ("reached".into(), palette::SHIPPED_TEXT),
                (None, Some(date)) => (date.clone(), palette::FAINT),
                (None, None) => ("not declared".into(), palette::FAINT),
            };
            put(p, line(p, &when, mono(11.0), colour, inner), x, rect.bottom() - 12.0);
        }
        Kind::Done { count } => {
            soft(p);
            let word = if milestone_centre { "closed" } else { "done" };
            put(
                p,
                line(
                    p,
                    &format!("√ {count} {word}"),
                    mono(12.0),
                    palette::SHIPPED_TEXT,
                    inner,
                ),
                x,
                top + 22.0,
            );
            put(
                p,
                line(p, "Enter shows them", body(11.5), palette::FAINT, inner),
                x,
                top + 42.0,
            );
        }
        Kind::More { count, .. } => {
            soft(p);
            put(
                p,
                line(p, &format!("+{count} more"), mono(12.0), palette::MUTED, inner),
                x,
                top + 22.0,
            );
            put(
                p,
                line(p, "in this level", body(11.5), palette::FAINT, inner),
                x,
                top + 42.0,
            );
        }
        Kind::Further { up, levels, detail } => {
            soft(p);
            let plural = if *levels == 1 { "level" } else { "levels" };
            let head = if *up {
                format!("← {levels} more {plural}")
            } else {
                format!("{levels} more {plural} →")
            };
            put(p, line(p, &head, mono(12.0), palette::MUTED, inner), x, top + 22.0);
            put(p, line(p, detail, body(11.5), palette::FAINT, inner), x, top + 42.0);
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::path::Path;

    use egui_kittest::Harness;
    use egui_kittest::Node as A11y;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::super::{Context, draw};
    use super::*;
    use crate::graph::tests::snap;
    use crate::queue::tests::{open, today};
    use crate::state::{Msg, View};

    /// The whole window, with every action carried out the way the app
    /// does, on a roadmap where x waits on a, b and c, y on x, z on y.
    fn window() -> Harness<'static, (State, UiState)> {
        let item = |id: &str, deps: &[&str]| open(id, "now", 1, deps);
        let snapshot = snap(
            vec![
                item("a", &[]),
                item("b", &[]),
                item("c", &[]),
                item("x", &["a", "b", "c"]),
                item("y", &["x"]),
                item("z", &["y"]),
            ],
            vec![],
            vec![],
        );
        window_with(snapshot, "x", [1400.0, 800.0])
    }

    /// The whole window on `snapshot`, with `selected` selected.
    pub fn window_with(
        snapshot: crate::snapshot::Snapshot,
        selected: &str,
        size: [f32; 2],
    ) -> Harness<'static, (State, UiState)> {
        let (mut state, _) = State::new(Some("/r/roadmap".into()));
        state.update(Msg::LoadDone {
            generation: 1,
            result: Ok(snapshot),
            at: "12:00:00".into(),
        });
        state.today = today();
        state.update(Msg::Select(Some(selected.into())));
        let mut harness = Harness::builder().with_size(size).build_ui_state(
            |ui, (state, view): &mut (State, UiState)| {
                let cx = Context {
                    start: Path::new("/r"),
                    cli_label: "test",
                };
                for action in draw(ui, state, view, &cx) {
                    if let Action::Msg(msg) = action {
                        state.update(msg);
                    }
                }
            },
            (state, UiState::default()),
        );
        // The app's fonts, as App::new sets them.
        harness.ctx.set_fonts(super::super::fonts());
        harness.run();
        harness
    }

    pub fn press(harness: &mut Harness<'static, (State, UiState)>, key: Key) {
        harness.key_press(key);
        harness.run();
    }

    pub fn focused(harness: &Harness<'static, (State, UiState)>) -> String {
        let nodes: Vec<A11y> = harness.query_all_by_role(egui::accesskit::Role::Button).collect();
        let labels: Vec<String> = nodes
            .iter()
            .filter(|n| n.is_focused())
            .filter_map(|n| n.accesskit_node().label())
            .collect();
        labels.join(" | ")
    }

    #[test]
    fn enter_on_a_queue_row_opens_its_graph_with_the_focus_on_it() {
        let mut h = window();
        press(&mut h, Key::Enter);
        assert_eq!(h.state().0.view, View::Item("x".into()));
        assert_eq!(focused(&h), "waiting, x, X, the centre");
    }

    #[test]
    fn a_screen_reader_reads_the_cards_column_by_column() {
        let mut h = window();
        press(&mut h, Key::Enter);
        let labels: Vec<String> = h
            .query_all_by_role(egui::accesskit::Role::Button)
            .filter_map(|n| n.accesskit_node().label())
            .filter(|l| l.contains(", ") || l.contains("Enter"))
            .collect();
        assert_eq!(
            labels,
            [
                "ready, a, A",
                "ready, b, B",
                "ready, c, C",
                "waiting, x, X, the centre",
                "waiting, y, Y",
                "1 more level down: 1 open. Enter shows them; Back returns",
            ]
        );
    }

    #[test]
    fn the_arrows_move_between_cards() {
        let mut h = window();
        press(&mut h, Key::Enter);
        press(&mut h, Key::ArrowLeft);
        assert_eq!(focused(&h), "ready, b, B", "the middle one, from the centre");
        press(&mut h, Key::ArrowUp);
        assert_eq!(focused(&h), "ready, a, A");
        press(&mut h, Key::ArrowUp);
        assert_eq!(focused(&h), "ready, a, A", "at the top it stays");
        press(&mut h, Key::ArrowRight);
        assert_eq!(focused(&h), "waiting, x, X, the centre");
        press(&mut h, Key::ArrowRight);
        assert_eq!(focused(&h), "waiting, y, Y");
    }

    #[test]
    fn enter_re_centres_on_a_card_and_esc_goes_back() {
        let mut h = window();
        press(&mut h, Key::Enter);
        press(&mut h, Key::ArrowRight);
        press(&mut h, Key::Enter);
        assert_eq!(h.state().0.view, View::Item("y".into()));
        assert_eq!(focused(&h), "waiting, y, Y, the centre");
        press(&mut h, Key::Escape);
        assert_eq!(h.state().0.view, View::Item("x".into()), "Esc goes back a page");
        press(&mut h, Key::Escape);
        assert_eq!(h.state().0.view, View::Queue);
    }

    #[test]
    fn alt_arrows_go_back_and_forward_even_with_a_card_focused() {
        let mut h = window();
        press(&mut h, Key::Enter);
        press(&mut h, Key::ArrowRight);
        press(&mut h, Key::Enter);
        assert_eq!(focused(&h), "waiting, y, Y, the centre");
        h.key_press_modifiers(egui::Modifiers::ALT, Key::ArrowLeft);
        h.run();
        assert_eq!(h.state().0.view, View::Item("x".into()));
        h.key_press_modifiers(egui::Modifiers::ALT, Key::ArrowLeft);
        h.run();
        assert_eq!(h.state().0.view, View::Queue);
        assert_eq!(
            h.state().0.options.collapsed.len(),
            0,
            "the queue didn't collapse a bucket"
        );
        h.key_press_modifiers(egui::Modifiers::ALT, Key::ArrowRight);
        h.run();
        assert_eq!(h.state().0.view, View::Item("x".into()));
    }

    #[test]
    fn enter_on_an_end_card_shows_every_level_and_back_returns_to_it() {
        let mut h = window();
        press(&mut h, Key::Enter);
        press(&mut h, Key::ArrowRight);
        press(&mut h, Key::ArrowRight);
        assert_eq!(focused(&h), "1 more level down: 1 open. Enter shows them; Back returns");
        press(&mut h, Key::Enter);
        h.run();
        assert_eq!(h.state().0.graph.down, crate::graph::ALL);
        assert!(h.state().0.history[h.state().0.at].expanded);
        assert_eq!(focused(&h), "waiting, z, Z", "the first new card takes the focus");
        assert!(h.query_by_label_contains("more level").is_none(), "no end card left");
        press(&mut h, Key::Escape);
        assert_eq!(h.state().0.graph.down, 1);
        h.run();
        assert_eq!(
            focused(&h),
            "1 more level down: 1 open. Enter shows them; Back returns",
            "Back lands on the end card"
        );
    }

    #[test]
    fn an_expanded_graph_is_one_crumb_that_says_how_it_differs() {
        let mut h = window();
        press(&mut h, Key::Enter);
        let xs = |h: &Harness<'static, (State, UiState)>| h.query_all_by_label("x").count();
        let before = xs(&h);
        h.state_mut().0.update(Msg::ShowAll { up: false });
        h.run();
        assert_eq!(xs(&h), before - 1, "the default's crumb gives way");
        h.get_by_label("x · all down");
        press(&mut h, Key::Escape);
        assert_eq!(xs(&h), before);
        assert!(h.query_by_label("x · all down").is_none());
    }

    #[test]
    fn one_enter_on_the_closed_fold_shows_every_closed_item() {
        use crate::queue::tests::closed;
        let snapshot = snap(
            vec![
                open("x", "now", 1, &["a", "s1", "s2", "s3", "s4"]),
                open("a", "now", 2, &[]),
            ],
            ["s1", "s2", "s3", "s4"]
                .iter()
                .map(|id| closed(id, "shipped", &[], &["x"]))
                .collect(),
            vec![],
        );
        let mut h = window_with(snapshot, "x", [1400.0, 900.0]);
        press(&mut h, Key::Enter);
        h.get_by_label_contains("4 done. Enter shows them; Back folds them")
            .focus();
        h.run();
        press(&mut h, Key::Enter);
        h.run();
        for id in ["s1", "s2", "s3", "s4"] {
            assert!(
                h.query_by_label_contains(&format!(", {id},")).is_some(),
                "{id} shows after one Enter"
            );
        }
        assert!(h.query_by_label_contains("more in this level").is_none());
        assert!(h.query_by_label_contains("4 done").is_none(), "the fold card gives way");
        h.get_by_label("x · done shown");
        press(&mut h, Key::Escape);
        assert!(h.query_by_label_contains(", s1,").is_none(), "Back folds them");
        assert_eq!(h.state().0.view, View::Item("x".into()));
        h.run();
        assert!(focused(&h).contains("4 done"), "with the focus on the fold card");
    }

    #[test]
    fn two_folds_open_in_turn_and_one_back_folds_both() {
        use crate::queue::tests::closed;
        let snapshot = snap(
            vec![open("x", "now", 1, &["s1"])],
            vec![
                closed("s1", "shipped", &["s0"], &["x"]),
                closed("s0", "shipped", &[], &["s1"]),
            ],
            vec![],
        );
        let mut h = window_with(snapshot, "x", [1400.0, 900.0]);
        let enter_on = |h: &mut Harness<'static, (State, UiState)>, label: &str| {
            h.get_by_label_contains(label).focus();
            h.run();
            press(h, Key::Enter);
            h.run();
        };
        press(&mut h, Key::Enter);
        enter_on(&mut h, "1 done. Enter shows them");
        assert!(h.query_by_label_contains(", s1,").is_some());
        assert!(h.query_by_label_contains("more level").is_none(), "no end card between");
        // What s1 waited on shows at once, folded in turn.
        enter_on(&mut h, "1 done. Enter shows them");
        assert!(
            h.query_by_label_contains(", s0,").is_some(),
            "the next fold opened in turn"
        );
        assert_eq!(h.state().0.history.len(), 3, "all in one step");
        press(&mut h, Key::Escape);
        h.run();
        let state = &h.state().0;
        assert_eq!(state.view, View::Item("x".into()));
        assert!(
            state.graph.done_open.is_empty() && state.graph.up == 1,
            "one Back, the default"
        );
    }

    /// Four neighbours on one side of x, one of which (n4) goes on two
    /// levels further: the same walk, up or down.
    fn both_ways(up: bool) {
        let item = |id: &str, deps: &[&str]| open(id, "now", 1, deps);
        let items = if up {
            vec![
                item("f2", &[]),
                item("f1", &["f2"]),
                item("n1", &[]),
                item("n2", &[]),
                item("n3", &[]),
                item("n4", &["f1"]),
                item("x", &["n1", "n2", "n3", "n4"]),
            ]
        } else {
            vec![
                item("x", &[]),
                item("n1", &["x"]),
                item("n2", &["x"]),
                item("n3", &["x"]),
                item("n4", &["x"]),
                item("f1", &["n4"]),
                item("f2", &["f1"]),
            ]
        };
        let side = if up { "up" } else { "down" };
        let column = if up { -1 } else { 1 };
        let mut h = window_with(snap(items, vec![], vec![]), "x", [1400.0, 900.0]);
        press(&mut h, Key::Enter);

        // The end card is joined to what leads into it, through +n more.
        {
            let g = h.state().0.graph().unwrap();
            let end = g.position(&format!("further-{side}")).unwrap();
            let more = g.position(&format!("more{column}")).unwrap();
            let (a, b) = if up { (end, more) } else { (more, end) };
            assert!(
                g.edges.iter().any(|e| e.from == a && e.to == b),
                "{side}: end card joined to +n more"
            );
        }

        // +n more: the column, the focus on the first card it hid.
        h.get_by_label_contains("more in this level").focus();
        h.run();
        press(&mut h, Key::Enter);
        h.run();
        assert!(focused(&h).contains(", n3,"), "{side}: {}", focused(&h));
        assert!(h.query_by_label_contains("more in this level").is_none(), "{side}");
        {
            let g = h.state().0.graph().unwrap();
            let end = g.position(&format!("further-{side}")).unwrap();
            let n4 = g.position("i:n4").unwrap();
            let (a, b) = if up { (end, n4) } else { (n4, end) };
            assert!(
                g.edges.iter().any(|e| e.from == a && e.to == b),
                "{side}: joined to n4 now"
            );
        }

        // The end card: every level, the column still open, the focus on
        // the first new card.
        let was = h.get_by_label_contains(&format!("2 more levels {side}")).rect();
        let centre_was = h.get_by_label_contains("the centre").rect();
        h.get_by_label_contains(&format!("2 more levels {side}")).focus();
        h.run();
        press(&mut h, Key::Enter);
        h.run();
        let now = h.get_by_label_contains(", f1,").rect();
        assert!(
            (now.left() - was.left()).abs() < 1.0,
            "{side}: the new level opens where the end card was: {was:?} then {now:?}"
        );
        let centre = h.get_by_label_contains("the centre").rect();
        assert!(
            (centre.left() - centre_was.left()).abs() < 1.0,
            "{side}: the centre stays put"
        );
        let state = &h.state().0;
        let depth = if up { state.graph.up } else { state.graph.down };
        assert_eq!(depth, crate::graph::ALL, "{side}");
        assert!(state.graph.full.contains(&column), "{side}: +n more stays open");
        assert_eq!((state.history.len(), state.at), (3, 2), "{side}: one step");
        assert!(
            focused(&h).contains(", f1,"),
            "{side}: the first new card, not {}",
            focused(&h)
        );
        h.get_by_label(&format!("x · all {side} · more shown"));

        // One Back: the default, the focus on the end card.
        press(&mut h, Key::Escape);
        h.run();
        let state = &h.state().0;
        assert!(
            state.graph.full.is_empty() && state.graph.up == 1 && state.graph.down == 1,
            "{side}"
        );
        assert!(focused(&h).starts_with("2 more levels"), "{side}: {}", focused(&h));
    }

    #[test]
    fn up_and_down_open_the_same_way() {
        both_ways(false);
        both_ways(true);
    }

    #[test]
    fn more_opens_a_column_and_back_folds_it() {
        let item = |id: &str, deps: &[&str]| open(id, "now", 1, deps);
        let snapshot = snap(
            vec![
                item("a", &[]),
                item("b", &[]),
                item("c", &[]),
                item("d", &[]),
                item("x", &["a", "b", "c", "d"]),
            ],
            vec![],
            vec![],
        );
        let mut h = window_with(snapshot, "x", [1400.0, 800.0]);
        press(&mut h, Key::Enter);
        h.get_by_label_contains("more in this level").focus();
        h.run();
        press(&mut h, Key::Enter);
        h.run();
        assert_eq!(focused(&h), "ready, c, C", "the first card it hid");
        assert!(
            h.query_by_label_contains("more in this level").is_none(),
            "no card left"
        );
        assert_eq!(h.state().0.history.len(), 3, "a history step");
        h.get_by_label("x · more shown");
        press(&mut h, Key::Escape);
        h.run();
        assert!(h.state().0.graph.full.is_empty(), "Back folds it");
        assert!(focused(&h).contains("more in this level"), "onto the card");
    }

    #[test]
    fn a_band_shows_where_a_column_is_cut_off() {
        let item = |id: &str, deps: &[&str]| open(id, "now", 1, deps);
        let ids = ["a", "b", "c", "d", "e", "f", "g"];
        let items: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| item(id, if i == 0 { &[] } else { std::slice::from_ref(&ids[i - 1]) }))
            .collect();
        let mut h = window_with(snap(items, vec![], vec![]), "d", [700.0, 800.0]);
        press(&mut h, Key::Enter);
        h.state_mut().0.update(Msg::ShowAll { up: true });
        h.state_mut().0.update(Msg::ShowAll { up: false });
        h.run();
        let s = h.state().1.graph_scroll.unwrap();
        assert!(s.content > s.viewport, "seven columns are wider than the window");
        // The cards run from 24 to 24 + 6 * PITCH + CARD_W in the content.
        let (first, last) = (24.0, 24.0 + 6.0 * PITCH + CARD_W);
        let at = |offset: f32| bands(GraphScroll { offset, ..s }, first, last);
        assert_eq!(at(0.0), (false, true));
        assert_eq!(at(30.0), (true, true), "a card partly cut off counts");
        assert_eq!(at(last - s.viewport), (true, false));
    }

    #[test]
    fn g_collapses_the_graph_to_one_line() {
        let mut h = window();
        press(&mut h, Key::Enter);
        press(&mut h, Key::G);
        assert!(h.state().0.graph_collapsed);
        assert!(h.query_by_label("waiting, y, Y").is_none());
        h.get_by_label("↑ 3 · ↓ 1");
    }
}
