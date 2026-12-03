//! An item's page: the toolbar with the breadcrumb, a pinned header, and
//! one scrolling document holding the graph, the frontmatter, the text and
//! what is still to land. It paints what `page::build` worked out.
//!
//! The text is Markdown, drawn by egui_commonmark. Its links render as
//! ordinary hyperlinks; after the text is drawn, the page takes back every
//! link click egui is about to send to the browser that names an item, and
//! walks there instead.

use eframe::egui::{
    self, Color32, FontId, OutputCommand, RichText, ScrollArea, Sense, Stroke, TextFormat, pos2, text::LayoutJob, vec2,
};
use egui_commonmark::CommonMarkViewer;

use super::queue::{body, chip, mono, tone_colour};
use super::{Action, UiState, graph, gutter, palette};
use crate::graph::Node;
use crate::milestones::MilestonePage;
use crate::page::{self, ItemPage, Landing, Link};
use crate::state::{Entry, Msg, State, View};

/// The text column's widest: about 75 characters at 14px.
const TEXT_MAX: f32 = 640.0;
/// Narrower than this, Still to land goes below the text.
const TEXT_MIN: f32 = 520.0;
/// Still to land, beside the text.
const SIDE: f32 = 260.0;
const GAP: f32 = 28.0;

/// The keys of every page: back and forward, the next item, L.
pub fn keys(ctx: &egui::Context, state: &State, actions: &mut Vec<Action>) {
    if state.snapshot.is_none() || ctx.text_edit_focused() {
        return;
    }
    // The overviews, from anywhere; each one a new step in the history.
    let command = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
    if command(egui::Key::Num1) {
        actions.push(Action::Msg(Msg::Show(View::Queue)));
    }
    if command(egui::Key::Num2) {
        actions.push(Action::Msg(Msg::Show(View::Milestones)));
    }
    // Read before anything else: a plain arrow handler would take Alt+←
    // too, since egui matches keys ignoring modifiers nobody asked for.
    let alt = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, key));
    if alt(egui::Key::ArrowLeft) {
        actions.push(Action::Msg(Msg::Back));
    }
    if alt(egui::Key::ArrowRight) {
        actions.push(Action::Msg(Msg::Forward));
    }
    if matches!(state.view, View::Item(_)) {
        let ctrl = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
        if ctrl(egui::Key::ArrowDown) {
            actions.push(Action::Msg(Msg::Step(1)));
        }
        if ctrl(egui::Key::ArrowUp) {
            actions.push(Action::Msg(Msg::Step(-1)));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::L)) {
            actions.push(Action::Msg(Msg::ShowInQueue));
        }
    }
}

/// The overview the current trail started from: the nearest one at or
/// before the entry showing.
pub fn root(state: &State) -> usize {
    (0..=state.at)
        .rev()
        .find(|&i| state.history[i].view.is_overview())
        .unwrap_or(0)
}

/// A crumb's text, as its name and, for an expanded graph, how it differs
/// from its page's default: ("x", "2 up"), ("◆ v1", "all up · 2 down"),
/// ("x", "done shown"). When the breadcrumb is short of room, the name is
/// cut, never the suffix.
fn crumb_parts(history: &[Entry], index: usize) -> (String, String) {
    let entry = &history[index];
    let name = match &entry.view {
        View::Queue => return ("Queue".into(), String::new()),
        View::Milestones => return ("Milestones".into(), String::new()),
        View::Item(id) => id.clone(),
        View::Milestone(m) => format!("◆ {m}"),
    };
    if !entry.expanded || index == 0 {
        return (name, String::new());
    }
    let base = &history[index - 1].graph;
    let depth = |n: usize| {
        if n == crate::graph::ALL {
            "all".to_string()
        } else {
            n.to_string()
        }
    };
    let mut parts = vec![];
    if entry.graph.up != base.up {
        parts.push(format!("{} up", depth(entry.graph.up)));
    }
    if entry.graph.down != base.down {
        parts.push(format!("{} down", depth(entry.graph.down)));
    }
    if entry.graph.done_open != base.done_open {
        let word = if matches!(entry.view, View::Milestone(_)) {
            "closed"
        } else {
            "done"
        };
        parts.push(format!("{word} shown"));
    }
    if entry.graph.full != base.full {
        parts.push("more shown".into());
    }
    (name, parts.join(" · "))
}

fn joined(name: &str, suffix: &str) -> String {
    if suffix.is_empty() {
        name.to_string()
    } else {
        format!("{name} · {suffix}")
    }
}

/// The crumbs that fit in `room`, by their place in `trail`, and the
/// current crumb's text. Its root and the last three show when they fit;
/// short of room, the middle ones give way to "…" first, oldest first,
/// then the current name is cut with "…", down to a few characters.
fn fit_crumbs(labels: &[(String, String)], room: f32, width: &dyn Fn(&str, bool) -> f32) -> (Vec<usize>, String) {
    let n = labels.len();
    let mut shown: Vec<usize> = if n <= 4 {
        (0..n).collect()
    } else {
        std::iter::once(0).chain(n - 3..n).collect()
    };
    let (name, suffix) = &labels[n - 1];
    let mut current = joined(name, suffix);
    let total = |shown: &[usize], current: &str| -> f32 {
        let mut w = 0.0;
        for (k, &i) in shown.iter().enumerate() {
            if k > 0 {
                w += width(
                    if i == shown[k - 1] + 1 {
                        " › "
                    } else {
                        " › … › "
                    },
                    false,
                );
            }
            w += width(if i == n - 1 { current } else { &labels[i].0 }, true);
        }
        w
    };
    while total(&shown, &current) > room && shown.len() > 2 {
        shown.remove(1);
    }
    let chars: Vec<char> = name.chars().collect();
    let mut keep = chars.len();
    while total(&shown, &current) > room && keep > 4 {
        keep -= 1;
        let cut: String = chars[..keep].iter().collect::<String>() + "…";
        current = joined(&cut, suffix);
    }
    (shown, current)
}

/// The breadcrumb, where the item is in the queue, and back and forward.
pub fn toolbar(ui: &mut egui::Ui, state: &State, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        super::tabs(ui, state, actions);
        ui.separator();
        let back = ui
            .add_enabled(state.at > 0, egui::Button::new("←"))
            .on_hover_text("Back  Alt+←");
        if back.clicked() {
            actions.push(Action::Msg(Msg::Back));
        }
        let forward = ui
            .add_enabled(state.at + 1 < state.history.len(), egui::Button::new("→"))
            .on_hover_text("Forward  Alt+→");
        if forward.clicked() {
            actions.push(Action::Msg(Msg::Forward));
        }
        ui.add_space(8.0);
        // The right side first, so the breadcrumb knows its room.
        let rest = ui.available_rect_before_wrap();
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rest)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        if let View::Item(id) = &state.view {
            if right.button("Show in queue  L").clicked() {
                actions.push(Action::Msg(Msg::ShowInQueue));
            }
            let (_, _, place) = page::neighbours(&state.queue().rows, id);
            right
                .label(RichText::new(place).color(palette::FAINT))
                .on_hover_text("Ctrl+↓ and Ctrl+↑ open the next and previous item");
        }
        let used = if matches!(state.view, View::Item(_)) {
            right.min_rect().width() + 16.0
        } else {
            0.0
        };
        // Its root (the overview the trail started from), then the last
        // three crumbs. A page and its expanded copy are one crumb, the
        // copy's.
        let root = root(state);
        let trail: Vec<usize> = (root..=state.at)
            .filter(|&i| !(i < state.at && state.history[i + 1].expanded))
            .collect();
        let labels: Vec<(String, String)> = trail
            .iter()
            .map(|&i| crumb_parts(&state.history, i))
            .map(|(name, suffix)| {
                if suffix.is_empty() {
                    (name, suffix)
                } else {
                    (joined(&name, &suffix), String::new())
                }
            })
            .collect();
        // The current crumb keeps its suffix apart, to cut only its name.
        let mut labels = labels;
        if let Some(last) = labels.last_mut() {
            *last = crumb_parts(&state.history, state.at);
        }
        let spacing = ui.spacing().item_spacing.x;
        let painter = ui.painter().clone();
        let body_font = egui::TextStyle::Body.resolve(ui.style());
        let width = |text: &str, crumb: bool| {
            let font = if crumb { mono(12.0) } else { body_font.clone() };
            painter.layout_no_wrap(text.to_string(), font, palette::TEXT).size().x + spacing
        };
        let room = rest.width() - used;
        let (shown, current) = fit_crumbs(&labels, room, &width);
        for (k, &pos) in shown.iter().enumerate() {
            if k > 0 {
                let gap = if pos == shown[k - 1] + 1 {
                    " › "
                } else {
                    " › … › "
                };
                ui.label(RichText::new(gap).color(palette::FAINT));
            }
            let index = trail[pos];
            if index == state.at {
                ui.label(RichText::new(&current).font(mono(12.0)).color(palette::TEXT).strong())
                    .on_hover_text(joined(&labels[pos].0, &labels[pos].1));
            } else if ui
                .link(RichText::new(&labels[pos].0).font(mono(12.0)))
                .on_hover_text(&labels[pos].0)
                .clicked()
            {
                actions.push(Action::Msg(Msg::Crumb(index)));
            }
        }
    });
}

/// The pinned header: glyph, id, title, status, why it waits, and the one
/// counting line.
pub fn header(ui: &mut egui::Ui, page: &ItemPage, actions: &mut Vec<Action>) {
    let text = if page.archived { palette::FAINT } else { palette::TEXT };
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(14.0, 18.0), Sense::hover());
        gutter::node_glyph(ui.painter(), rect.center(), page.glyph);
        ui.label(RichText::new(&page.id).font(mono(14.0)).color(palette::MUTED));
        ui.label(RichText::new(&page.title).font(body(17.0)).color(text).strong());
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(&page.status).color(palette::MUTED));
        for c in &page.chips {
            let width = super::queue::pill_width(ui.painter(), &c.text()) + 4.0;
            let (rect, response) = ui.allocate_exact_size(vec2(width, 18.0), Sense::click());
            chip(ui.painter(), c, rect.left(), rect.center().y, width);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, c.text()));
            if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(format!("Open {}'s page", c.id))
                .clicked()
            {
                actions.push(Action::Msg(Msg::Visit(Node::Milestone(c.id.clone()))));
            }
        }
    });
    if !page.reason.is_empty() {
        let mut job = LayoutJob::default();
        for (run, tone) in &page.reason {
            job.append(run, 0.0, TextFormat::simple(body(13.0), tone_colour(*tone)));
        }
        job.wrap.max_width = ui.available_width();
        ui.label(job);
    }
    ui.label(RichText::new(&page.summary).color(palette::MUTED));
    ui.add_space(4.0);
}

/// The scrolling document under the header.
/// What a page shows when its item or milestone has gone from the roadmap.
fn gone(ui: &mut egui::Ui, what: &str, actions: &mut Vec<Action>) {
    egui::Frame::new().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
        ui.label(RichText::new(format!("{what} is no longer in the roadmap.")).color(palette::MUTED));
        if ui.button("Back  Esc").clicked() {
            actions.push(Action::Msg(Msg::Back));
        }
    });
}

/// The one scrolling document under a page's header, which keeps its
/// scroll per history entry; `add` fills it.
fn document(ui: &mut egui::Ui, state: &State, view: &mut UiState, add: impl FnOnce(&mut egui::Ui, &mut UiState)) {
    let entry = state.entry();
    let mut area = ScrollArea::vertical().id_salt(("page", entry)).auto_shrink(false);
    if let Some(offset) = view.restore.take() {
        area = area.vertical_scroll_offset(offset);
    }
    let output = area.show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 8))
            .show(ui, |ui| add(ui, view));
    });
    view.scroll.insert(entry, output.state.clamped_offset().y);
}

/// Two columns side by side when there's room for both, else one above the
/// other.
fn beside(
    ui: &mut egui::Ui,
    main_min: f32,
    main_max: f32,
    main: impl FnOnce(&mut egui::Ui),
    side: impl FnOnce(&mut egui::Ui),
) {
    if ui.available_width() >= main_min + GAP + SIDE {
        ui.horizontal_top(|ui| {
            let width = (ui.available_width() - GAP - SIDE).min(main_max);
            ui.vertical(|ui| {
                ui.set_width(width);
                main(ui);
            });
            ui.add_space(GAP);
            ui.vertical(|ui| {
                ui.set_width(SIDE);
                side(ui);
            });
        });
    } else {
        ui.vertical(|ui| {
            ui.set_max_width(main_max);
            main(ui);
        });
        ui.add_space(16.0);
        side(ui);
    }
}

pub fn page(ui: &mut egui::Ui, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let View::Item(id) = &state.view else { return };
    let (Some(page), Some(snapshot)) = (state.page(), &state.snapshot) else {
        gone(ui, id, actions);
        return;
    };
    let mut taken: Vec<Action> = Vec::new();
    document(ui, state, view, |ui, view| {
        if let Some(g) = state.graph() {
            graph::graph_view(ui, &g, &Node::Item(id.clone()), state.graph_collapsed, view, &mut taken);
        }
        ui.add_space(10.0);
        frontmatter(ui, &page, state.raw_frontmatter, &mut taken);
        ui.add_space(14.0);
        // Beside the text only while the text keeps a readable width.
        let mut side_actions: Vec<Action> = Vec::new();
        beside(
            ui,
            TEXT_MIN,
            TEXT_MAX,
            |ui| text(ui, &page, view),
            |ui| still(ui, &page, &mut side_actions),
        );
        taken.extend(side_actions);
    });
    actions.extend(taken);
    take_links(ui.ctx(), snapshot, actions);
}

/// The milestone page's header: glyph, id, title; its date and whether it
/// was reached; the counting phrase, and what waits on it.
pub fn milestone_header(ui: &mut egui::Ui, page: &MilestonePage) {
    let s = &page.summary;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let glyph = if s.card.reached { "√" } else { "◆" };
        ui.label(RichText::new(glyph).size(18.0).color(palette::MILESTONE));
        ui.label(RichText::new(&s.id).font(mono(13.0)).color(palette::MUTED));
        ui.label(RichText::new(&s.title).font(body(18.0)).color(palette::TEXT).strong());
    });
    let colour = if s.card.late.is_some() {
        palette::LATE
    } else {
        Color32::from_rgb(0x3d, 0x3c, 0x39)
    };
    ui.label(RichText::new(&s.status).color(colour));
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let c = &s.counts;
        ui.label(
            RichText::new(format!(
                "{} due open, {} needed first",
                c.due_open.len(),
                c.needed.len()
            ))
            .color(palette::TEXT)
            .strong(),
        );
        let mut rest = format!(" · {} closed", c.shipped.len() + c.declined.len());
        if !page.waiting.is_empty() {
            rest.push_str(&format!(" · {} waits on it", page.waiting.len()));
        }
        ui.label(RichText::new(rest).color(Color32::from_rgb(0x3d, 0x3c, 0x39)));
    });
    ui.add_space(4.0);
}

pub fn milestone_page(ui: &mut egui::Ui, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let View::Milestone(id) = &state.view else { return };
    let Some(page) = state.milestone_page() else {
        gone(ui, &format!("Milestone {id}"), actions);
        return;
    };
    let mut taken: Vec<Action> = Vec::new();
    document(ui, state, view, |ui, view| {
        progress(ui, &page.summary.counts);
        ui.add_space(10.0);
        if let Some(g) = state.graph() {
            graph::graph_view(
                ui,
                &g,
                &Node::Milestone(id.clone()),
                state.graph_collapsed,
                view,
                &mut taken,
            );
        }
        ui.add_space(14.0);
        panels(ui, &page, &mut taken);
    });
    actions.extend(taken);
}

/// The progress bar, at most 640px wide, with its words under it. The bar
/// is one widget, so a screen reader hears the count with what is open.
fn progress(ui: &mut egui::Ui, counts: &crate::queue::Counts) {
    let width = ui.available_width().min(TEXT_MAX);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 12.0), Sense::hover());
    super::milestones::progress_bar(ui.painter(), rect, counts);
    let (shipped, declined, total) = counts.progress();
    let label = counts.progress_label();
    response.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, &label);
        info.value = (total > 0).then(|| (shipped + declined) as f64 / total as f64);
        info
    });
    ui.label(RichText::new(counts.progress_text()).color(Color32::from_rgb(0x3d, 0x3c, 0x39)));
}

/// A panel in a column of its own, so its lines run top to bottom inside a
/// row of panels.
fn panel_column(ui: &mut egui::Ui, width: f32, heading: &str, footnote: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.vertical(|ui| panel(ui, width, heading, footnote, add));
}

/// A bordered panel: a heading strip, the contents, and a muted footnote.
fn panel(ui: &mut egui::Ui, width: f32, heading: &str, footnote: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, Color32::from_rgb(0xe6, 0xe5, 0xe0)))
        .corner_radius(4)
        .show(ui, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 4.0;
            egui::Frame::new()
                .fill(palette::HEAD)
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(width - 20.0);
                    ui.label(RichText::new(heading).size(13.0).color(palette::TEXT).strong());
                });
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_width(width - 20.0);
                    add(ui);
                    ui.add_space(4.0);
                    ui.label(RichText::new(footnote).size(11.5).color(palette::MUTED));
                });
        });
}

/// A line of a panel: the id as a link, then the detail.
fn panel_line(
    ui: &mut egui::Ui,
    prefix: &str,
    id: &str,
    detail: &str,
    detail_colour: Color32,
    struck: bool,
    actions: &mut Vec<Action>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        if !prefix.is_empty() {
            ui.label(RichText::new(prefix).color(palette::MUTED));
        }
        let mut text = RichText::new(id);
        if struck {
            text = text.strikethrough();
        }
        if ui.link(text).clicked() {
            actions.push(Action::Msg(Msg::Visit(Node::Item(id.to_string()))));
        }
        if !detail.is_empty() {
            ui.label(RichText::new(format!(" · {detail}")).color(detail_colour));
        }
    });
}

/// One of the panels, drawn when its row comes.
type Part<'a> = Box<dyn FnOnce(&mut egui::Ui, &mut Vec<Action>) + 'a>;

/// Still to land, Closed and Waits on, side by side while each gets 300px.
fn panels(ui: &mut egui::Ui, page: &MilestonePage, actions: &mut Vec<Action>) {
    let m = &page.summary.id;
    let gap = 16.0;
    let available = ui.available_width();
    let across = ((available + gap) / (300.0 + gap)).floor().clamp(1.0, 3.0) as usize;
    let width = (available - gap * (across - 1) as f32) / across as f32;
    let mut parts: Vec<Part> = Vec::new();
    parts.push(Box::new(|ui, actions| {
        panel_column(
            ui,
            width,
            &format!("Still to land: {}", page.still.len()),
            "In the order they can land: dependencies first, then queue order.",
            |ui| {
                if page.still.is_empty() {
                    ui.label(RichText::new("Nothing: every item due for it has closed.").color(palette::FAINT));
                }
                for (n, (landing, detail)) in page.still.iter().enumerate() {
                    let Landing::Item { id, .. } = landing else { continue };
                    panel_line(
                        ui,
                        &format!("{}. ", n + 1),
                        id,
                        &detail.join(" · "),
                        palette::MUTED,
                        false,
                        actions,
                    );
                }
            },
        )
    }));
    parts.push(Box::new(|ui, actions| {
        panel_column(
            ui,
            width,
            &format!("Closed for {m}: {}", page.closed.len()),
            "From the archive and done.md. Declined items count as closed, in grey, never as shipped.",
            |ui| {
                if page.closed.is_empty() {
                    ui.label(RichText::new("Nothing closed yet.").color(palette::FAINT));
                }
                for c in &page.closed {
                    let mut detail = c.outcome.clone();
                    if let Some(date) = &c.closed {
                        detail.push_str(&format!(" · {date}"));
                    }
                    let colour = if c.declined {
                        palette::MUTED
                    } else {
                        palette::SHIPPED_TEXT
                    };
                    panel_line(ui, "", &c.id, &detail, colour, c.declined, actions);
                }
            },
        )
    }));
    parts.push(Box::new(|ui, actions| {
        panel_column(
            ui,
            width,
            &format!("Waits on {m}: {}", page.waiting.len()),
            "Items whose depends_on names the milestone.",
            |ui| {
                if page.waiting.is_empty() {
                    ui.label(RichText::new("Nothing waits on it.").color(palette::FAINT));
                }
                for w in &page.waiting {
                    panel_line(ui, "", &w.id, &w.detail, palette::MUTED, false, actions);
                }
            },
        )
    }));
    let mut parts = parts.into_iter();
    loop {
        let row: Vec<_> = parts.by_ref().take(across).collect();
        if row.is_empty() {
            break;
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for part in row {
                part(ui, actions);
            }
        });
        ui.add_space(gap);
    }
}

fn frontmatter(ui: &mut egui::Ui, page: &ItemPage, raw: bool, actions: &mut Vec<Action>) {
    egui::Frame::new()
        .fill(palette::HEAD)
        .stroke(Stroke::new(1.0, palette::HEAD_RULE))
        .corner_radius(4)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().min(TEXT_MAX + GAP + SIDE));
            ui.horizontal(|ui| {
                ui.label(RichText::new("Frontmatter").color(palette::MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .selectable_label(raw, "raw")
                        .on_hover_text("The TOML as written; Esc closes it")
                        .clicked()
                    {
                        actions.push(Action::Msg(Msg::ToggleRaw));
                    }
                });
            });
            if raw {
                ui.label(
                    RichText::new(&page.frontmatter_raw)
                        .font(mono(12.0))
                        .color(palette::TEXT),
                );
            } else {
                egui::Grid::new("frontmatter")
                    .num_columns(2)
                    .spacing([16.0, 2.0])
                    .show(ui, |ui| {
                        for (key, value) in &page.frontmatter {
                            ui.label(RichText::new(key).font(mono(12.0)).color(palette::MUTED));
                            ui.add(egui::Label::new(RichText::new(value).color(palette::TEXT)).wrap());
                            ui.end_row();
                        }
                    });
            }
        });
}

/// The text, a section at a time, each dated note under a rule and its date.
fn text(ui: &mut egui::Ui, page: &ItemPage, view: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Text").color(palette::MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .small_button("Copy text")
                .on_hover_text("A selection can't span paragraphs; this copies all of it")
                .clicked()
            {
                let all: Vec<String> = page
                    .sections
                    .iter()
                    .map(|s| match &s.label {
                        Some(l) => format!("**{l}:** {}", s.text),
                        None => s.text.clone(),
                    })
                    .collect();
                ui.ctx().copy_text(all.join("\n\n"));
            }
        });
    });
    ui.scope(|ui| {
        let style = ui.style_mut();
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(12.5));
        // egui sets line spacing per font, so paragraphs get the air
        // a 1.55 line height would have given.
        style.spacing.item_spacing.y = 6.0;
        for (n, section) in page.sections.iter().enumerate() {
            if let Some(label) = &section.label {
                ui.add_space(if n == 0 { 2.0 } else { 10.0 });
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().line_segment(
                    [pos2(rect.left(), rect.center().y), pos2(rect.right(), rect.center().y)],
                    Stroke::new(1.0, palette::HEAD_RULE),
                );
                ui.label(RichText::new(label).font(mono(11.5)).color(palette::FAINT));
            }
            CommonMarkViewer::new().show(ui, &mut view.markdown, &section.text);
        }
    });
}

fn still(ui: &mut egui::Ui, page: &ItemPage, actions: &mut Vec<Action>) {
    ui.label(RichText::new(format!("Still to land: {}", page.still.len())).color(palette::MUTED));
    if page.still.is_empty() {
        ui.label(RichText::new("Nothing; it can land now.").color(palette::FAINT));
        return;
    }
    for landing in &page.still {
        let text = match landing {
            Landing::Item { id, title, glyph } => format!("{}  {id} — {title}", glyph_mark(*glyph)),
            Landing::Milestone { id, title } => format!("◇  {id} — {title}"),
        };
        let colour = match landing {
            Landing::Milestone { .. } => palette::MILESTONE_TEXT,
            Landing::Item { .. } => palette::TEXT,
        };
        if ui
            .add(
                egui::Label::new(RichText::new(text).color(colour))
                    .sense(Sense::click())
                    .truncate(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            actions.push(Action::Msg(Msg::Visit(landing.node())));
        }
    }
}

/// A glyph as text, for a line of Still to land.
fn glyph_mark(glyph: crate::queue::Glyph) -> &'static str {
    use crate::queue::Glyph;
    match glyph {
        Glyph::Ready => "●",
        Glyph::Waiting => "○",
        Glyph::Later => "◌",
        Glyph::Blocked => "⊘",
        Glyph::Archived | Glyph::Unknown => "·",
    }
}

/// Take back the link clicks that name an item, and those that go
/// nowhere; leave the browser only http, https and mailto.
fn take_links(ctx: &egui::Context, snapshot: &crate::snapshot::Snapshot, actions: &mut Vec<Action>) {
    ctx.output_mut(|o| {
        o.commands.retain(|command| {
            let OutputCommand::OpenUrl(open) = command else {
                return true;
            };
            match page::link_target(snapshot, &open.url) {
                Link::External(_) => true,
                Link::Item(id) => {
                    actions.push(Action::Msg(Msg::Visit(Node::Item(id))));
                    false
                }
                Link::Ignored => false,
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::super::UiState;
    use super::super::graph::tests::{press, window_with};
    use crate::graph::tests::snap;
    use crate::queue::tests::open;
    use crate::state::{State, View};
    use eframe::egui::{Key, Modifiers};

    type Window = Harness<'static, (State, UiState)>;

    #[test]
    fn short_of_room_the_middle_crumbs_go_then_the_current_name_is_cut() {
        // Every character is 10 wide.
        let width = |text: &str, _: bool| text.chars().count() as f32 * 10.0;
        let labels: Vec<(String, String)> = [("Queue", ""), ("aaaa", ""), ("bbbb", ""), ("long-item-id", "all up")]
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let (shown, current) = super::fit_crumbs(&labels, 1000.0, &width);
        assert_eq!((shown, current.as_str()), (vec![0, 1, 2, 3], "long-item-id · all up"));
        // "Queue › aaaa › bbbb › long-item-id · all up" is 43 characters.
        let (shown, _) = super::fit_crumbs(&labels, 400.0, &width);
        assert_eq!(shown, [0, 2, 3], "the oldest middle crumb goes first");
        let (shown, current) = super::fit_crumbs(&labels, 300.0, &width);
        assert_eq!(shown, [0, 3]);
        assert!(
            current.ends_with("… · all up"),
            "the name is cut, not the suffix: {current}"
        );
        assert!(width("Queue", true) + width(" › … › ", false) + width(&current, true) <= 300.0);
    }

    #[test]
    fn the_breadcrumb_ends_before_the_queue_place() {
        let long = "an-item-with-a-really-very-long-identifier";
        let snapshot = snap(
            vec![
                open("a", "now", 1, &[]),
                open("b", "now", 2, &["a"]),
                open(long, "now", 3, &["b"]),
                open("c", "now", 4, &[long]),
                open("d", "now", 5, &["c"]),
            ],
            vec![],
            vec![],
        );
        let mut h = window_with(snapshot, long, [760.0, 700.0]);
        press(&mut h, Key::Enter);
        h.state_mut().0.update(crate::state::Msg::ShowAll { up: false });
        h.state_mut().0.update(crate::state::Msg::ShowAll { up: true });
        h.run();
        let crumb = h.get_by_label_contains("all up · all down").rect();
        let place = h.get_by_label_contains("Queue (").rect();
        assert!(crumb.right() < place.left(), "{crumb:?} runs into {place:?}");
    }

    /// a ← b ← c in Now, with b's text holding links and dated notes long
    /// enough to scroll.
    fn window(size: [f32; 2]) -> Window {
        let mut b = open("b", "now", 2, &["a"]);
        let filler = "A line of text that makes the page long enough to scroll.\n\n".repeat(40);
        b.body = format!(
            "\nOpening. See [the base](a.md) and [the decisions](../decisions.md).\n\n{filler}\
             **2026-11-23:** a dated note.\n"
        );
        b.frontmatter_raw = "id = \"b\"\ntitle = \"B\"".into();
        b.waits_on = Some(crate::snapshot::WaitsOn {
            items: vec!["a".into()],
            milestones: vec![],
        });
        let s = snap(
            vec![open("a", "now", 1, &[]), b, open("c", "now", 3, &["b"])],
            vec![],
            vec![],
        );
        let mut h = window_with(s, "b", size);
        press(&mut h, Key::Enter);
        h
    }

    fn view(h: &Window) -> View {
        h.state().0.view.clone()
    }

    #[test]
    fn the_page_has_its_header_text_and_still_to_land() {
        let h = window([1400.0, 900.0]);
        assert_eq!(view(&h), View::Item("b".into()));
        h.get_by_label("1 open dependency, 0 needed first");
        h.get_by_label("Still to land: 1");
        h.get_by_label_contains("Waits on a");
        h.get_by_label("2026-11-23");
    }

    #[test]
    fn ctrl_down_opens_the_next_item_and_l_shows_it_in_the_queue() {
        let mut h = window([1400.0, 900.0]);
        h.key_press_modifiers(Modifiers::COMMAND, Key::ArrowDown);
        h.run();
        assert_eq!(view(&h), View::Item("c".into()));
        assert_eq!(h.state().0.history.len(), 2, "in place of b");
        press(&mut h, Key::L);
        assert_eq!(view(&h), View::Queue);
        assert_eq!(h.state().0.selected.as_deref(), Some("c"));
    }

    #[test]
    fn an_item_link_walks_to_it_and_other_relative_links_go_nowhere() {
        let mut h = window([1400.0, 900.0]);
        h.get_by_label("the decisions").click();
        h.run();
        assert_eq!(view(&h), View::Item("b".into()));
        h.get_by_label("the base").click();
        h.run();
        assert_eq!(view(&h), View::Item("a".into()));
    }

    #[test]
    fn raw_shows_the_frontmatter_as_written_and_esc_closes_it() {
        let mut h = window([1400.0, 900.0]);
        assert!(h.query_by_label("id = \"b\"\ntitle = \"B\"").is_none());
        h.get_by_label("raw").click();
        h.run();
        h.get_by_label("id = \"b\"\ntitle = \"B\"");
        press(&mut h, Key::Escape);
        assert!(!h.state().0.raw_frontmatter);
        assert_eq!(view(&h), View::Item("b".into()), "Esc closed raw before going back");
    }

    #[test]
    fn still_to_land_sits_beside_the_text_when_there_is_room() {
        let wide = window([1400.0, 900.0]);
        let (text, still) = (
            wide.get_by_label("Text").rect(),
            wide.get_by_label("Still to land: 1").rect(),
        );
        assert!(still.left() > text.left() + 300.0 && (still.top() - text.top()).abs() < 4.0);

        let narrow = window([800.0, 900.0]);
        let (text, still) = (
            narrow.get_by_label("Text").rect(),
            narrow.get_by_label("Still to land: 1").rect(),
        );
        assert!(still.top() > text.top() + 100.0, "below the text");
    }

    #[test]
    fn back_restores_where_the_page_was_scrolled() {
        let mut h = window([1400.0, 600.0]);
        let b_entry = h.state().0.entry();
        h.get_by_label("the base").click();
        h.run();
        h.state_mut().1.scroll.insert(b_entry, 300.0);
        h.key_press_modifiers(Modifiers::ALT, Key::ArrowLeft);
        h.run();
        assert_eq!(view(&h), View::Item("b".into()));
        assert_eq!(
            h.state().1.scroll.get(&b_entry),
            Some(&300.0),
            "the area took the offset back"
        );
        let a_entry = h.state().0.history[2].id;
        assert_eq!(
            h.state().1.scroll.get(&a_entry),
            Some(&0.0),
            "a new page starts at the top"
        );
    }
}
