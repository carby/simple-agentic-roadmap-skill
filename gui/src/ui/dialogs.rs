//! The edit dialogs, and the alert for an edit that didn't happen. Each
//! dialog collects what its command needs, shows the command, and runs it;
//! while it runs the dialog stays open, read-only, so a refusal returns to
//! the form with everything still filled in. The rules are the CLI's: a
//! dialog only asks it, through `--dry-run`, and shows what it says.

use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Key, Layout, Modifiers, RichText, TextFormat, text::LayoutJob};

use super::queue::{body, mono};
use super::{Action, UiState, describe, palette};
use crate::cli::Problem;
use crate::edit::{self, CloseForm, Field, Outcome, Reason, Write};
use crate::graph::Node;
use crate::page;
use crate::snapshot::Item;
use crate::state::{Msg, Probe, State};

/// How long before "checking…" or "Running…" shows, so a fast answer
/// doesn't flicker.
pub const SETTLE: Duration = Duration::from_millis(300);

const WIDTH: f32 = 600.0;

#[derive(Debug, Clone)]
pub enum Form {
    Later {
        text: String,
    },
    RankAbove {
        find: String,
        /// The highlighted row, by item id.
        cursor: usize,
        /// The search and highlight the dry runs were last asked for.
        asked: Option<String>,
    },
    Split {
        new_id: String,
        title: String,
    },
    Close(Box<Closing>),
}

/// The close dialog's form and its dry run.
#[derive(Debug, Clone, Default)]
pub struct Closing {
    pub form: CloseForm,
    /// The command the form last described, and when it changed.
    key: String,
    changed_at: Option<Instant>,
    /// The command last dry-run.
    probed: Option<String>,
    /// The last answer, kept (greyed) while a newer one is out.
    last: Option<Probe>,
}

#[derive(Debug, Clone)]
pub struct Dialog {
    /// The item it edits.
    pub id: String,
    pub form: Form,
    /// The command it ran, while that runs.
    pub sent: Option<Write>,
    /// Give the first field focus.
    focus: bool,
    /// When its dry runs were last asked for.
    asked_at: Instant,
}

impl Dialog {
    pub fn new(id: &str, form: Form) -> Dialog {
        Dialog {
            id: id.into(),
            form,
            sent: None,
            focus: true,
            asked_at: Instant::now(),
        }
    }
}

/// The dialog, while one shows.
pub fn draw(ctx: &egui::Context, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let Some(mut d) = view.dialog.take() else { return };
    if let Some(sent) = &d.sent
        && state.edit.is_none()
    {
        let refused = state.failed.as_ref().is_some_and(|f| &f.write == sent);
        d.sent = None;
        if !refused {
            // It ran: the dialog's work is done.
            actions.push(Action::Msg(Msg::EndProbes));
            return;
        }
    }
    let running = d.sent.is_some();
    // Keys belong to the dialog, unless the refusal alert is over it.
    let live = state.failed.is_none() && !running;
    let key = |m: Modifiers, k: Key| live && ctx.input_mut(|i| i.consume_key(m, k));
    let mut close = key(Modifiers::NONE, Key::Escape);
    let mut submit: Option<Write> = None;
    let title = match &d.form {
        Form::Later { .. } => format!("Move {} to Later", d.id),
        Form::RankAbove { .. } => format!("Rank {} above…", d.id),
        Form::Split { .. } => format!("Split {}", d.id),
        Form::Close(_) => format!("Close {}", d.id),
    };
    let modal = egui::Modal::new(egui::Id::unique("edit-dialog")).show(ctx, |ui| {
        ui.set_width(WIDTH);
        ui.label(RichText::new(&title).strong().size(14.0));
        ui.add_space(6.0);
        let focus = std::mem::take(&mut d.focus);
        let id = d.id.clone();
        let mut asked_at = d.asked_at;
        let write = ui
            .add_enabled_ui(!running, |ui| match &mut d.form {
                Form::Later { text } => later(ui, &id, text, focus, &key),
                Form::RankAbove { find, cursor, asked } => {
                    rank_above(ui, state, &id, find, cursor, asked, &mut asked_at, focus, &key, actions)
                }
                Form::Split { new_id, title } => split(ui, state, &id, new_id, title, focus, &key),
                Form::Close(c) => close_form(ui, state, &id, c, focus, &key, actions),
            })
            .inner;
        d.asked_at = asked_at;
        ui.add_space(8.0);
        ui.separator();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = match (&d.sent, &write.action) {
                (Some(w), _) => w.kind.running().to_string(),
                (None, label) => label.clone(),
            };
            let run = ui.add_enabled(
                write.ready && !running,
                egui::Button::new(label).fill(palette::LANE.gamma_multiply(0.15)),
            );
            if run.clicked() || (write.submit && write.ready) {
                submit = write.write.clone();
            }
            if ui.add_enabled(!running, egui::Button::new("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if running {
        ctx.request_repaint_after(SETTLE);
    }
    let _ = modal;
    if close && !running {
        actions.push(Action::Msg(Msg::EndProbes));
        return;
    }
    if let Some(w) = submit {
        d.sent = Some(w.clone());
        actions.push(Action::Msg(Msg::Run(w)));
    }
    view.dialog = Some(d);
}

/// What a form offers to run.
struct Offer {
    write: Option<Write>,
    /// Required fields are filled.
    ready: bool,
    /// The form's own key asked to run it (Enter, or Ctrl+Enter for Close).
    submit: bool,
    /// The run button's label.
    action: String,
}

fn will_run(ui: &mut egui::Ui, write: Option<&Write>) {
    ui.add_space(6.0);
    ui.label(RichText::new("Will run").color(palette::MUTED).size(11.5));
    let text = match write {
        Some(w) => {
            let mut t = format!("$ {}", w.command());
            if w.stdin.is_some() {
                t.push_str("\n(the note goes in on stdin)");
            }
            t
        }
        None => "Fill in what it needs to see the command.".into(),
    };
    egui::Frame::new()
        .fill(palette::PAPER)
        .stroke(egui::Stroke::new(1.0, palette::HEAD_RULE))
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(text).font(mono(11.5)).color(palette::MUTED)).wrap());
        });
}

/// A field's label, saying in words whether it is required; the field
/// names itself by it, for screen readers.
fn field_label(ui: &mut egui::Ui, text: &str, required: bool) -> egui::Id {
    ui.add_space(4.0);
    ui.label(
        RichText::new(format!("{text} ({})", if required { "required" } else { "optional" }))
            .strong()
            .size(12.0),
    )
    .id
}

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(palette::MUTED).size(11.5));
}

type Keys<'a> = dyn Fn(Modifiers, Key) -> bool + 'a;

fn later(ui: &mut egui::Ui, id: &str, text: &mut String, focus: bool, key: &Keys) -> Offer {
    let enter = key(Modifiers::NONE, Key::Enter);
    let label = field_label(ui, &format!("What decision is {id} blocked on?"), true);
    let field = ui
        .add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY))
        .labelled_by(label);
    if focus {
        field.request_focus();
    }
    note(ui, "Later needs one: the question whose answer would bring it back.");
    let ready = !text.trim().is_empty();
    let write = ready.then(|| edit::move_to(id, edit::Bucket::Later, Some(text)));
    will_run(ui, write.as_ref());
    Offer {
        write,
        ready,
        submit: enter,
        action: "Move".into(),
    }
}

/// The text of a refusal, one "[rule] message" per problem.
pub fn refusal_text(problem: &Problem) -> String {
    match problem {
        Problem::Refused {
            rule,
            message,
            problems,
            ..
        } => {
            if problems.is_empty() {
                format!("[{rule}] {message}")
            } else {
                // The CLI's message, prefixed with the item it sits on, which
                // the message itself doesn't name.
                problems
                    .iter()
                    .map(|p| match &p.id {
                        Some(id) => format!("{id}: [{}] {}", p.rule, p.message),
                        None => format!("[{}] {}", p.rule, p.message),
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        }
        other => describe(other).0,
    }
}

fn place(item: &Item) -> String {
    let b = item.bucket();
    let mut c = b.chars();
    let bucket: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    format!("{bucket}·{}", item.rank())
}

#[allow(clippy::too_many_arguments)]
fn rank_above(
    ui: &mut egui::Ui,
    state: &State,
    id: &str,
    find: &mut String,
    cursor: &mut usize,
    asked: &mut Option<String>,
    asked_at: &mut Instant,
    focus: bool,
    key: &Keys,
    actions: &mut Vec<Action>,
) -> Offer {
    let down = key(Modifiers::NONE, Key::ArrowDown);
    let up = key(Modifiers::NONE, Key::ArrowUp);
    let enter = key(Modifiers::NONE, Key::Enter);
    let Some(snapshot) = &state.snapshot else {
        return Offer {
            write: None,
            ready: false,
            submit: false,
            action: "Move".into(),
        };
    };
    let me = page::find(snapshot, id);
    let label = ui
        .label(RichText::new("Find the item to go above").strong().size(12.0))
        .id;
    let field = ui
        .add(egui::TextEdit::singleline(find).desired_width(f32::INFINITY))
        .labelled_by(label);
    if focus {
        field.request_focus();
    }
    let needle = find.to_lowercase();
    let list: Vec<&Item> = snapshot
        .items
        .iter()
        .filter(|i| i.id != id)
        .filter(|i| needle.is_empty() || i.id.contains(&needle) || i.title().to_lowercase().contains(&needle))
        .collect();
    if list.is_empty() {
        *cursor = 0;
    } else {
        *cursor = (*cursor).min(list.len() - 1);
        if down {
            *cursor = (*cursor + 1).min(list.len() - 1);
        }
        if up {
            *cursor = cursor.saturating_sub(1);
        }
    }
    // Ask for dry runs: the highlighted row first, then the rest in order.
    let highlighted = list.get(*cursor).map(|i| i.id.clone());
    let wanted = format!("{find}\n{}", highlighted.as_deref().unwrap_or(""));
    let forgotten = highlighted
        .as_ref()
        .is_some_and(|h| !state.probes.contains_key(&edit::rank_above(id, h).key()));
    if asked.as_deref() != Some(&wanted) || (forgotten && asked_at.elapsed() > SETTLE) {
        let mut order: Vec<Write> = vec![];
        if let Some(h) = &highlighted {
            order.push(edit::rank_above(id, h));
        }
        order.extend(
            list.iter()
                .filter(|i| Some(&i.id) != highlighted.as_ref())
                .map(|i| edit::rank_above(id, &i.id)),
        );
        actions.push(Action::Msg(Msg::Probe(order)));
        *asked = Some(wanted);
        *asked_at = Instant::now();
    }
    let settle = asked_at.elapsed() > SETTLE;
    if !settle {
        ui.ctx().request_repaint_after(SETTLE);
    }
    let here = me.map(|i| i.bucket().to_string()).unwrap_or_default();
    let mut refused_here = None;
    let mut go = false;
    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
        for (n, item) in list.iter().enumerate() {
            let probe = state.probes.get(&edit::rank_above(id, &item.id).key());
            let mut job = LayoutJob::default();
            let refused = match probe {
                Some(Probe::Refused(p)) => Some(refusal_text(p)),
                _ => None,
            };
            let colour = if refused.is_some() {
                palette::FAINT
            } else {
                palette::TEXT
            };
            job.append(&item.id, 0.0, TextFormat::simple(mono(11.5), colour));
            job.append(
                &format!("  {}", item.title()),
                0.0,
                TextFormat::simple(body(12.5), colour),
            );
            job.append(
                &format!("  · {}", place(item)),
                0.0,
                TextFormat::simple(body(12.0), palette::MUTED),
            );
            if item.bucket() != here {
                job.append(
                    &format!("  → {}", place(item).split('·').next().unwrap_or("")),
                    0.0,
                    TextFormat::simple(body(12.0), palette::MUTED),
                );
            }
            match (&refused, probe) {
                (Some(text), _) => job.append(
                    &format!("\ncan't go above: {text}"),
                    0.0,
                    TextFormat::simple(body(11.5), palette::FAINT),
                ),
                (None, Some(Probe::Running) | None) if settle => {
                    job.append("  checking…", 0.0, TextFormat::simple(body(11.5), palette::FAINT))
                }
                _ => {}
            }
            let selected = n == *cursor;
            if selected {
                refused_here = refused.clone();
            }
            let row = ui.add(egui::Button::selectable(selected, job).min_size(egui::vec2(ui.available_width(), 0.0)));
            if selected && (down || up) {
                row.scroll_to_me(None);
            }
            if row.clicked() {
                *cursor = n;
            }
            if row.double_clicked() && refused.is_none() {
                *cursor = n;
                go = true;
            }
        }
        if list.is_empty() {
            note(ui, "No other open item matches.");
        }
    });
    note(
        ui,
        "Greyed items can't go above it, as a dry run says; the run itself has the last word. Picking one in another \
         bucket moves it there too.",
    );
    let chosen = list.get(*cursor).map(|i| i.id.clone());
    let write = chosen.as_ref().map(|h| edit::rank_above(id, h));
    let ready = write.is_some() && (refused_here.is_none() || go);
    will_run(ui, write.as_ref());
    Offer {
        write,
        ready,
        submit: enter || go,
        action: "Move".into(),
    }
}

fn split(
    ui: &mut egui::Ui,
    state: &State,
    id: &str,
    new_id: &mut String,
    title: &mut String,
    focus: bool,
    key: &Keys,
) -> Offer {
    let enter = key(Modifiers::NONE, Key::Enter);
    let label = field_label(ui, "New id", true);
    let field = ui
        .add(
            egui::TextEdit::singleline(new_id)
                .font(mono(12.5))
                .desired_width(f32::INFINITY),
        )
        .labelled_by(label);
    if focus {
        field.request_focus();
    }
    let wanted = new_id.trim();
    let used = state
        .snapshot
        .as_ref()
        .is_some_and(|s| s.items.iter().chain(&s.archived).any(|i| i.id == wanted));
    if used {
        ui.label(RichText::new(format!("{wanted} is already used; ids are never reused")).color(palette::LATE));
    }
    let label = field_label(ui, "Title", true);
    ui.add(egui::TextEdit::singleline(title).desired_width(f32::INFINITY))
        .labelled_by(label);
    note(
        ui,
        &format!(
            "The new item copies {id}'s bucket, gate, blocked_on, depends_on, milestone and refs, and lands just below \
             it. Narrow the original's prose in an editor afterwards."
        ),
    );
    let ready = !wanted.is_empty() && !title.trim().is_empty() && !used;
    let write = ready.then(|| edit::split(id, new_id, title));
    will_run(ui, write.as_ref());
    Offer {
        write,
        ready,
        submit: enter,
        action: "Split".into(),
    }
}

/// An item picker: a combo box over `choices`, with "(none)" when optional.
fn pick_item(ui: &mut egui::Ui, label: egui::Id, value: &mut String, choices: &[&Item], optional: bool) {
    let shown = if value.is_empty() {
        "choose an item…".to_string()
    } else {
        value.clone()
    };
    // Keyed by its label, which is unique in the dialog.
    egui::ComboBox::from_id_salt(label)
        .selected_text(RichText::new(shown).font(mono(12.0)))
        .width(WIDTH - 40.0)
        .height(300.0)
        .show_ui(ui, |ui| {
            if optional {
                ui.selectable_value(value, String::new(), "(none)");
            }
            for item in choices {
                ui.selectable_value(value, item.id.clone(), format!("{} · {}", item.id, item.title()));
            }
        })
        .response
        .labelled_by(label);
}

fn close_form(
    ui: &mut egui::Ui,
    state: &State,
    id: &str,
    c: &mut Closing,
    focus: bool,
    key: &Keys,
    actions: &mut Vec<Action>,
) -> Offer {
    let submit = key(Modifiers::COMMAND, Key::Enter);
    let typing = ui.ctx().text_edit_focused();
    let at = Reason::ALL.iter().position(|r| *r == c.form.reason).unwrap_or(0);
    if !typing && key(Modifiers::NONE, Key::ArrowDown) {
        c.form.reason = Reason::ALL[(at + 1).min(Reason::ALL.len() - 1)];
    }
    if !typing && key(Modifiers::NONE, Key::ArrowUp) {
        c.form.reason = Reason::ALL[at.saturating_sub(1)];
    }
    let Some(snapshot) = &state.snapshot else {
        return Offer {
            write: None,
            ready: false,
            submit: false,
            action: "Close item".into(),
        };
    };

    ui.label(RichText::new("Why it closed").color(palette::MUTED).size(11.5));
    for (heading, outcome) in [("Shipped", Outcome::Shipped), ("Declined", Outcome::Declined)] {
        ui.label(RichText::new(heading).strong().size(12.0));
        for r in Reason::ALL.iter().filter(|r| r.spec().outcome == outcome) {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                let radio = ui.radio_value(&mut c.form.reason, *r, RichText::new(r.as_str()).font(mono(12.0)));
                if focus && *r == c.form.reason {
                    radio.request_focus();
                }
                ui.label(RichText::new(r.spec().meaning).color(palette::MUTED).size(12.0));
            });
        }
    }

    let r = c.form.reason;
    if r.takes(Field::As) {
        let label = field_label(ui, "Shipped as (PR, change or release)", r.needs(Field::As));
        ui.add(egui::TextEdit::singleline(&mut c.form.shipped_as).desired_width(240.0))
            .labelled_by(label);
        if r.spec().outcome == Outcome::Shipped && c.form.shipped_as.trim().is_empty() {
            note(
                ui,
                "Left empty, done.md won't say what it shipped as; the archive is append-only, so it can't be added \
                 later.",
            );
        }
    }
    if r.takes(Field::By) {
        let label = field_label(ui, "Superseded by", r.needs(Field::By));
        let choices: Vec<&Item> = snapshot
            .items
            .iter()
            .filter(|i| i.id != id)
            .chain(
                snapshot
                    .archived
                    .iter()
                    .filter(|i| i.text("outcome") == Some("shipped")),
            )
            .collect();
        pick_item(ui, label, &mut c.form.by, &choices, false);
    }
    if r.takes(Field::Note) {
        let label = field_label(ui, "Note: what happened, and why", r.needs(Field::Note));
        ui.add(
            egui::TextEdit::multiline(&mut c.form.note)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        )
        .labelled_by(label);
    }
    let label = field_label(ui, "The rest continues in", false);
    let open: Vec<&Item> = snapshot.items.iter().filter(|i| i.id != id).collect();
    pick_item(ui, label, &mut c.form.rest, &open, true);

    // The dry run: once the form has what the reason needs, and has held
    // still for a moment.
    let missing = c.form.missing();
    let write = missing.is_none().then(|| c.form.write(id));
    let now = Instant::now();
    let key_now = write.as_ref().map(Write::key).unwrap_or_default();
    if key_now != c.key {
        c.key = key_now.clone();
        c.changed_at = Some(now);
    }
    let still = c.changed_at.map_or(Duration::MAX, |t| now - t);
    if let Some(w) = &write {
        if c.probed.as_deref() == Some(&key_now) && !state.probes.contains_key(&key_now) {
            c.probed = None; // forgotten by a reload: ask again
        }
        if still >= SETTLE && c.probed.as_deref() != Some(&key_now) {
            actions.push(Action::Msg(Msg::Probe(vec![w.clone()])));
            c.probed = Some(key_now.clone());
        } else if still < SETTLE {
            ui.ctx().request_repaint_after(SETTLE - still);
        }
    }
    let answer = state.probes.get(&key_now).filter(|p| !matches!(p, Probe::Running));
    if let Some(a) = answer {
        c.last = Some(a.clone());
    }
    let stale = answer.is_none();

    ui.add_space(6.0);
    ui.label(
        RichText::new("The CLI will append to the item's text")
            .color(palette::MUTED)
            .size(11.5),
    );
    let dim = |colour: egui::Color32| if stale { palette::FAINT } else { colour };
    egui::Frame::new()
        .fill(palette::PAPER)
        .stroke(egui::Stroke::new(1.0, palette::HEAD_RULE))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            match (&c.last, missing) {
                (_, Some(_)) => {
                    note(ui, "Fill in what the reason needs to see the paragraph.");
                }
                (Some(Probe::Allowed(done)), None) => {
                    let paragraph = done
                        .change("closed")
                        .and_then(|ch| ch.paragraph.clone())
                        .unwrap_or_default();
                    ui.add(egui::Label::new(RichText::new(paragraph).color(dim(palette::TEXT))).wrap());
                }
                (Some(Probe::Refused(problem)), None) => {
                    ui.add(egui::Label::new(RichText::new(refusal_text(problem)).color(dim(palette::LATE))).wrap());
                    note(ui, "The dry run was refused; the CLI decides again when it runs.");
                }
                _ => {}
            }
            if stale && missing.is_none() && still > SETTLE {
                note(ui, "checking…");
            }
        });

    ui.add_space(6.0);
    egui::Frame::new()
        .fill(palette::HEAD)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(
                    "Closing is permanent. The item moves to archive/ and is listed in done.md. Archived entries are \
                     append-only: you can add a dated note later but never change or remove a line. Nothing is \
                     committed.",
                )
                .size(12.0),
            );
        });
    will_run(ui, write.as_ref());
    Offer {
        ready: write.is_some(),
        write,
        submit,
        action: format!(
            "Close item  {}",
            if cfg!(target_os = "macos") {
                "⌘↩"
            } else {
                "Ctrl+Enter"
            }
        ),
    }
}

/// The alert for an edit that didn't happen, over everything.
pub fn failed(ctx: &egui::Context, state: &State, view: &mut UiState, actions: &mut Vec<Action>) {
    let Some(f) = &state.failed else {
        view.failed_focus = true;
        return;
    };
    let dismiss = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let mut done = dismiss;
    let mut open: Option<String> = None;
    egui::Modal::new(egui::Id::unique("edit-failed")).show(ctx, |ui| {
        ui.set_width(WIDTH);
        let refused = matches!(f.problem, Problem::Refused { .. });
        let title = if refused {
            format!("{} refused", f.write.kind.title())
        } else {
            "The roadmap CLI didn't answer".to_string()
        };
        ui.label(RichText::new(title).strong().size(14.0).color(palette::LATE));
        ui.add_space(6.0);
        let status = match f.status {
            Some(code) => format!("exit {code}"),
            None => "no exit status".into(),
        };
        let mut details = format!("$ {}\n{status} · nothing changed on disk", f.write.command());
        if refused {
            ui.add(egui::Label::new(RichText::new(refusal_text(&f.problem)).size(13.0)).wrap());
            if let Problem::Refused { warnings, .. } = &f.problem {
                for w in warnings {
                    ui.label(RichText::new(format!("warning: {w}")).color(palette::MUTED));
                }
            }
        } else {
            let (headline, detail) = describe(&f.problem);
            ui.add(egui::Label::new(RichText::new(headline).size(13.0)).wrap());
            details = format!("{details}\n{detail}");
        }
        egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            egui::Frame::new()
                .fill(palette::PAPER)
                .stroke(egui::Stroke::new(1.0, palette::HEAD_RULE))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.add(egui::Label::new(RichText::new(&details).font(mono(11.5)).color(palette::MUTED)).wrap());
                });
        });
        if refused {
            note(ui, "The CLI's words, as it gave them. Nothing changed.");
        }
        ui.add_space(6.0);
        ui.separator();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let ok = ui.button("OK");
            if std::mem::take(&mut view.failed_focus) {
                ok.request_focus();
            }
            if ok.clicked() {
                done = true;
            }
            for id in named(state, f).into_iter().rev() {
                if ui.button(format!("Open {id}")).clicked() {
                    open = Some(id);
                }
            }
            let copy = if refused { "Copy command" } else { "Copy details" };
            if ui.button(copy).clicked() {
                ui.ctx()
                    .copy_text(if refused { f.write.command() } else { details.clone() });
            }
        });
    });
    if let Some(id) = open {
        view.dialog = None;
        actions.push(Action::Msg(Msg::DismissFailed));
        actions.push(Action::Msg(Msg::EndProbes));
        actions.push(Action::Msg(Msg::Visit(Node::Item(id))));
    } else if done {
        actions.push(Action::Msg(Msg::DismissFailed));
    }
}

/// The items a refusal names, other than the one edited: up to three that
/// the roadmap has.
pub fn named(state: &State, f: &crate::state::Failed) -> Vec<String> {
    let Problem::Refused { problems, .. } = &f.problem else {
        return vec![];
    };
    let mut ids: Vec<String> = vec![];
    for p in problems {
        for id in p.id.iter().chain(&p.ids) {
            let known = state.snapshot.as_ref().is_some_and(|s| page::find(s, id).is_some());
            if id != &f.write.id && known && !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    ids.truncate(3);
    ids
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::super::UiState;
    use super::super::graph::tests::{press, window_with};
    use super::*;
    use crate::cli::RefusalProblem;
    use crate::graph::tests::snap;
    use crate::queue::tests::open;
    use crate::state::View;

    type Window = Harness<'static, (State, UiState)>;

    fn window(version: &str) -> Window {
        let mut s = snap(
            vec![
                open("a", "now", 1, &[]),
                open("b", "now", 2, &["a"]),
                open("c", "next", 1, &[]),
            ],
            vec![],
            vec![],
        );
        s.version = version.into();
        window_with(s, "a", [1400.0, 900.0])
    }

    fn with_dialog(form: Form) -> Window {
        let mut h = window("3.1.0");
        h.state_mut().1.dialog = Some(Dialog::new("a", form));
        h.run();
        h
    }

    fn args(h: &Window) -> Vec<String> {
        h.state()
            .0
            .edit
            .as_ref()
            .map(|r| r.write.args.clone())
            .unwrap_or_default()
    }

    fn shift_f10(h: &mut Window) {
        h.key_press_modifiers(Modifiers::SHIFT, Key::F10);
        h.run();
    }

    #[test]
    fn shift_f10_opens_the_menu_and_esc_closes_it() {
        let mut h = window("3.1.0");
        shift_f10(&mut h);
        assert!(h.state().1.menu.is_some());
        h.get_by_label_contains("Open item page");
        h.get_by_label_contains("Rank above…");
        press(&mut h, Key::Escape);
        assert!(h.state().1.menu.is_none());
        assert_eq!(h.state().0.view, View::Queue, "Esc closed the menu and nothing else");
    }

    #[test]
    fn the_keyboard_walks_into_move_to_bucket_and_runs_next() {
        let mut h = window("3.1.0");
        shift_f10(&mut h);
        press(&mut h, Key::ArrowDown); // Copy id
        press(&mut h, Key::ArrowDown); // Move to bucket
        press(&mut h, Key::ArrowRight); // Next: Now is a's own bucket
        press(&mut h, Key::Enter);
        assert_eq!(args(&h), ["move", "a", "--bucket", "next"]);
        assert!(h.state().1.menu.is_none());
    }

    #[test]
    fn an_old_cli_disables_edits_and_says_why_in_the_menu() {
        let mut h = window("3.0.0");
        shift_f10(&mut h);
        h.get_by_label("Editing needs roadmap 3.1.0 or later; this roadmap runs 3.0.0");
    }

    #[test]
    fn keys_behind_a_dialog_reach_nothing() {
        let mut h = with_dialog(Form::Later { text: String::new() });
        for key in [Key::J, Key::Enter, Key::F, Key::ArrowDown] {
            press(&mut h, key);
        }
        let (state, view) = h.state();
        assert_eq!(state.selected.as_deref(), Some("a"));
        assert_eq!(state.view, View::Queue);
        assert!(!state.picking && !state.finding);
        assert!(state.edit.is_none(), "Later's Move waits for its question");
        assert!(view.dialog.is_some());
    }

    #[test]
    fn later_runs_once_it_has_its_question_and_esc_cancels() {
        let mut h = with_dialog(Form::Later {
            text: "which way?".into(),
        });
        h.get_by_label_contains("$ roadmap move a --bucket later --blocked-on 'which way?' --json");
        press(&mut h, Key::Enter);
        assert_eq!(
            args(&h),
            ["move", "a", "--bucket", "later", "--blocked-on", "which way?"]
        );
        assert!(
            h.state().1.dialog.as_ref().unwrap().sent.is_some(),
            "open, read-only, while it runs"
        );

        let mut h = with_dialog(Form::Later { text: "x".into() });
        press(&mut h, Key::Escape);
        assert!(h.state().1.dialog.is_none());
        assert!(h.state().0.edit.is_none());
    }

    fn closing(reason: Reason, note: &str) -> Form {
        Form::Close(Box::new(Closing {
            form: CloseForm {
                reason,
                note: note.into(),
                ..CloseForm::default()
            },
            ..Closing::default()
        }))
    }

    #[test]
    fn close_never_submits_on_enter_but_does_on_ctrl_enter() {
        let mut h = with_dialog(closing(Reason::NotWorthIt, "Too costly."));
        press(&mut h, Key::Enter);
        assert!(h.state().0.edit.is_none());
        h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        h.run();
        assert_eq!(args(&h), ["close", "a", "--reason", "not-worth-it", "--note", "-"]);
        let write = h.state().0.edit.as_ref().unwrap().write.clone();
        assert_eq!(write.stdin.as_deref(), Some("Too costly."));
    }

    #[test]
    fn a_refusal_shows_word_for_word_and_returns_to_the_filled_form() {
        let mut h = with_dialog(closing(Reason::NotWorthIt, "Too costly."));
        h.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        h.run();
        let seq = h.state().0.edit.as_ref().unwrap().seq;
        h.state_mut().0.update(Msg::WriteDone {
            seq,
            status: Some(1),
            result: Err(Problem::Refused {
                rule: "refused".into(),
                message: "closing a as declined would break the roadmap".into(),
                warnings: vec![],
                stderr: None,
                problems: vec![RefusalProblem {
                    rule: "depends".into(),
                    message: "b depends on a, which would be declined".into(),
                    id: Some("b".into()),
                    ids: vec!["a".into()],
                    ..RefusalProblem::default()
                }],
            }),
        });
        h.run();
        h.get_by_label("Close refused");
        h.get_by_label("b: [depends] b depends on a, which would be declined");
        h.get_by_label("Open b");
        press(&mut h, Key::Escape);
        let (state, view) = h.state();
        assert!(state.failed.is_none());
        let Some(Dialog {
            form: Form::Close(c),
            sent: None,
            ..
        }) = &view.dialog
        else {
            panic!("the form is back")
        };
        assert_eq!(c.form.note, "Too costly.");
    }

    #[test]
    fn a_dialog_closes_once_its_edit_runs() {
        let mut h = with_dialog(Form::Split {
            new_id: "a2".into(),
            title: "A two".into(),
        });
        press(&mut h, Key::Enter);
        assert_eq!(args(&h), ["split", "a", "a2", "--title", "A two"]);
        let seq = h.state().0.edit.as_ref().unwrap().seq;
        h.state_mut().0.update(Msg::WriteDone {
            seq,
            status: Some(0),
            result: Ok(crate::edit::Done::default()),
        });
        h.run();
        assert!(h.state().1.dialog.is_none());
    }

    #[test]
    fn split_refuses_an_id_already_used() {
        let mut h = with_dialog(Form::Split {
            new_id: "b".into(),
            title: "B again".into(),
        });
        h.get_by_label("b is already used; ids are never reused");
        press(&mut h, Key::Enter);
        assert!(h.state().0.edit.is_none());
    }

    #[test]
    fn rank_above_greys_what_a_dry_run_refuses_and_runs_the_rest() {
        let mut h = with_dialog(Form::RankAbove {
            find: String::new(),
            cursor: 0,
            asked: None,
        });
        let b = edit::rank_above("a", "b").key();
        assert_eq!(
            h.state().0.probes.get(&b),
            Some(&Probe::Running),
            "the highlighted row first"
        );
        let epoch = h.state().0.probe_epoch();
        h.state_mut().0.update(Msg::ProbeDone {
            epoch,
            key: b.clone(),
            result: Err(Problem::Refused {
                rule: "refused".into(),
                message: String::new(),
                warnings: vec![],
                stderr: None,
                problems: vec![RefusalProblem {
                    rule: "depends".into(),
                    message: "b would come before a, which it depends on".into(),
                    ..RefusalProblem::default()
                }],
            }),
        });
        h.run();
        h.get_by_label_contains("can't go above: [depends] b would come before a");
        press(&mut h, Key::Enter);
        assert!(h.state().0.edit.is_none(), "a refused row isn't run");
        press(&mut h, Key::ArrowDown);
        press(&mut h, Key::Enter);
        assert_eq!(args(&h), ["move", "a", "--above", "c"]);
    }
}
