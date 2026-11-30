//! An item's page: the toolbar with the breadcrumb, a pinned header, and
//! one scrolling document holding the graph, the frontmatter, the text and
//! what is still to land. It paints what `page::build` worked out.
//!
//! The text is Markdown, drawn by egui_commonmark. Its links render as
//! ordinary hyperlinks; after the text is drawn, the page takes back every
//! link click egui is about to send to the browser that names an item, and
//! walks there instead.

use eframe::egui::{
    self, FontId, OutputCommand, RichText, ScrollArea, Sense, Stroke, TextFormat, pos2, text::LayoutJob, vec2,
};
use egui_commonmark::CommonMarkViewer;

use super::queue::{body, chip, mono, tone_colour};
use super::{Action, UiState, graph, gutter, palette};
use crate::graph::Node;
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

fn crumb_label(entry: &Entry) -> String {
    match &entry.view {
        View::Queue => "Queue".into(),
        View::Item(id) => id.clone(),
        View::Graph(node) => format!("◆ {}", node.id()),
    }
}

/// The breadcrumb, where the item is in the queue, and back and forward.
pub fn toolbar(ui: &mut egui::Ui, state: &State, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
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
        // Its root, then the last three crumbs.
        let trail: Vec<usize> = (0..=state.at).collect();
        let shown: Vec<usize> = if trail.len() <= 4 {
            trail
        } else {
            std::iter::once(0).chain(state.at - 2..=state.at).collect()
        };
        for (n, &index) in shown.iter().enumerate() {
            if n > 0 {
                let gap = if index > shown[n - 1] + 1 {
                    " › … › "
                } else {
                    " › "
                };
                ui.label(RichText::new(gap).color(palette::FAINT));
            }
            let label = crumb_label(&state.history[index]);
            if index == state.at {
                ui.label(RichText::new(label).font(mono(12.0)).color(palette::TEXT).strong());
            } else if ui.link(RichText::new(label).font(mono(12.0))).clicked() {
                actions.push(Action::Msg(Msg::Crumb(index)));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let View::Item(id) = &state.view {
                if ui.button("Show in queue  L").clicked() {
                    actions.push(Action::Msg(Msg::ShowInQueue));
                }
                let (_, _, place) = page::neighbours(&state.queue().rows, id);
                ui.label(RichText::new(place).color(palette::FAINT))
                    .on_hover_text("Ctrl+↓ and Ctrl+↑ open the next and previous item");
            }
        });
    });
}

/// The pinned header: glyph, id, title, status, why it waits, and the one
/// counting line.
pub fn header(ui: &mut egui::Ui, page: &ItemPage) {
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
            let (rect, _) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
            chip(ui.painter(), c, rect.left(), rect.center().y, width);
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
pub fn page(ui: &mut egui::Ui, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let View::Item(id) = &state.view else { return };
    let (Some(page), Some(snapshot)) = (state.page(), &state.snapshot) else {
        egui::Frame::new().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.label(RichText::new(format!("{id} is no longer in the roadmap.")).color(palette::MUTED));
            if ui.button("Back  Esc").clicked() {
                actions.push(Action::Msg(Msg::Back));
            }
        });
        return;
    };
    let entry = state.entry();
    let mut area = ScrollArea::vertical().id_salt(("item-page", entry)).auto_shrink(false);
    if let Some(offset) = view.restore.take() {
        area = area.vertical_scroll_offset(offset);
    }
    let output = area.show(ui, |ui| {
        egui::Frame::new()
            .inner_margin(egui::Margin::symmetric(16, 8))
            .show(ui, |ui| {
                if let Some(g) = state.graph() {
                    graph::graph_view(ui, &g, &Node::Item(id.clone()), state.graph_collapsed, view, actions);
                }
                ui.add_space(10.0);
                frontmatter(ui, &page, state.raw_frontmatter, actions);
                ui.add_space(14.0);
                // Beside the text only while the text keeps a readable width.
                let wide = ui.available_width() >= TEXT_MIN + GAP + SIDE;
                if wide {
                    ui.horizontal_top(|ui| {
                        let text_width = (ui.available_width() - GAP - SIDE).min(TEXT_MAX);
                        ui.vertical(|ui| {
                            ui.set_width(text_width);
                            text(ui, &page, view);
                        });
                        ui.add_space(GAP);
                        ui.vertical(|ui| {
                            ui.set_width(SIDE);
                            still(ui, &page, actions);
                        });
                    });
                } else {
                    ui.vertical(|ui| {
                        ui.set_max_width(TEXT_MAX);
                        text(ui, &page, view);
                    });
                    ui.add_space(16.0);
                    still(ui, &page, actions);
                }
            });
    });
    view.scroll.insert(entry, output.state.clamped_offset().y);
    take_links(ui.ctx(), snapshot, actions);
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
