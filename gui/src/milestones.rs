//! The Milestones tab and the milestone page, as data: each milestone's
//! date and state, the one counting phrase, its progress, what is still to
//! land for it and what has closed. Pure, so every state is tested without
//! a window; `ui::milestones` and `ui::item` only paint it.

use jiff::ToSpan;
use jiff::civil::Date;

use crate::graph::{self, MilestoneCard, Node};
use crate::page::{self, Landing};
use crate::queue::{self, Counts, Glyph};
use crate::snapshot::{Item, Milestone, Snapshot};

/// One open item due for a milestone, as its card lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DueLine {
    pub id: String,
    /// "Now·15"
    pub position: String,
    pub glyph: Glyph,
    pub gate: bool,
    /// What it still waits on: ids, and ◇ milestones.
    pub waits: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub card: MilestoneCard,
    /// For a card: "2027-02-01 · in 70 days", "2026-11-20 · late 7 days" or
    /// "√ reached 11-03".
    pub when: String,
    /// For the page: "due 2027-02-01 · in 70 days · not reached".
    pub status: String,
    pub counts: Counts,
    /// The open items due for it, in queue order.
    pub due: Vec<DueLine>,
    /// The closed ones, newest first.
    pub closed: Vec<Closed>,
    /// What waits on it: the ids whose depends_on names it.
    pub waiting: Vec<String>,
}

impl Summary {
    /// What a screen reader says for it.
    pub fn label(&self) -> String {
        format!(
            "milestone, {}, {}, {}, {}",
            self.id,
            self.title,
            self.when,
            self.footer()
        )
    }

    /// The card's footer: the phrase, or "nothing due".
    pub fn footer(&self) -> String {
        if self.counts.progress().2 == 0 {
            "nothing due".into()
        } else {
            self.counts.phrase()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub id: String,
    pub title: String,
    /// "shipped as #48", "shipped" or "declined".
    pub outcome: String,
    pub declined: bool,
    /// The day it closed.
    pub closed: Option<String>,
}

/// An item whose depends_on names the milestone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub id: String,
    pub title: String,
    /// "◌ in Later · can't start before v3 · also waits on drop-mermaid"
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilestonePage {
    pub summary: Summary,
    /// The due open items and what they need first, in an order they can
    /// land in, each with its detail ("● ready", "needed first", "gate").
    pub still: Vec<(Landing, Vec<String>)>,
    /// Closed items due for it, newest first.
    pub closed: Vec<Closed>,
    pub waiting: Vec<Waiting>,
}

/// "1 day", "70 days".
pub fn days(n: i64) -> String {
    if n == 1 { "1 day".into() } else { format!("{n} days") }
}

fn when(m: &Milestone, card: &MilestoneCard, today: Date) -> (String, String) {
    if let Some(reached) = &m.reached {
        return (
            format!("√ reached {}", queue::short_date(reached, today)),
            format!("reached {reached}"),
        );
    }
    if let Some(n) = card.late {
        let text = format!("{} · late {}", m.date, days(n));
        return (text.clone(), format!("due {text}"));
    }
    let ahead = match queue::days_since(&m.date, today) {
        Some(0) => format!("{} · today", m.date),
        Some(n) => format!("{} · in {}", m.date, days(-n)),
        None => m.date.clone(),
    };
    (ahead.clone(), format!("due {ahead} · not reached"))
}

fn closed_line(i: &Item) -> Closed {
    let declined = i.text("outcome") == Some("declined");
    Closed {
        id: i.id.clone(),
        title: i.title().into(),
        outcome: if declined {
            "declined".into()
        } else {
            i.text("shipped_as")
                .map_or("shipped".into(), |pr| format!("shipped as {pr}"))
        },
        declined,
        closed: i.text("closed").map(String::from),
    }
}

fn summary(snapshot: &Snapshot, m: &Milestone, today: Date) -> Summary {
    let card = graph::milestone_card(Some(m), &m.id, today);
    let counts = queue::counts(snapshot, &m.id);
    let due = counts
        .due_open
        .iter()
        .filter_map(|id| page::find(snapshot, id))
        .map(|i| DueLine {
            id: i.id.clone(),
            position: format!("{}·{}", queue::bucket_label(i.bucket()), i.rank()),
            glyph: queue::glyph(i),
            gate: i.text("gate").is_some(),
            waits: page::waits_on(snapshot, i),
        })
        .collect();
    let closed = snapshot
        .archived
        .iter()
        .filter(|i| i.due.iter().any(|d| d == &m.id))
        .map(closed_line)
        .collect();
    let (when, status) = when(m, &card, today);
    Summary {
        id: m.id.clone(),
        title: m.title.clone(),
        when,
        status,
        card,
        counts,
        due,
        closed,
        waiting: m.waiting.clone(),
    }
}

/// Every declared milestone, in date order.
pub fn overview(snapshot: &Snapshot, today: Date) -> Vec<Summary> {
    let mut list: Vec<&Milestone> = snapshot.milestones.iter().collect();
    list.sort_by(|a, b| (&a.date, &a.id).cmp(&(&b.date, &b.id)));
    list.into_iter().map(|m| summary(snapshot, m, today)).collect()
}

pub fn build(snapshot: &Snapshot, id: &str, today: Date) -> Option<MilestonePage> {
    let m = snapshot.milestones.iter().find(|m| m.id == id)?;
    let summary = summary(snapshot, m, today);
    let centre = Node::Milestone(id.into());
    let roots: Vec<&str> = summary.counts.due_open.iter().map(String::as_str).collect();
    let still = page::still_to_land_from(snapshot, &roots, true, false)
        .into_iter()
        .map(|l| {
            let detail = match &l {
                Landing::Item { id, .. } => page::landing_detail(snapshot, id, &centre),
                Landing::Milestone { .. } => vec![],
            };
            (l, detail)
        })
        .collect();
    let waiting = m
        .waiting
        .iter()
        .filter_map(|w| page::find(snapshot, w))
        .map(|i| {
            let mut parts = vec![page::state_words(snapshot, i)];
            if !i.archived {
                parts.push(format!("can't start before {id}"));
                let others: Vec<String> = page::waits_on(snapshot, i)
                    .into_iter()
                    .filter(|w| w != &format!("◇ {id}"))
                    .collect();
                if !others.is_empty() {
                    parts.push(format!("also waits on {}", page::join_and(&others)));
                }
            }
            // The state already says what it waits on; keep it short.
            if parts[0].starts_with("○ waits on") {
                parts[0] = "○ waiting".into();
            }
            Waiting {
                id: i.id.clone(),
                title: i.title().into(),
                detail: parts.join(" · "),
            }
        })
        .collect();
    Some(MilestonePage {
        closed: summary.closed.clone(),
        summary,
        still,
        waiting,
    })
}

/// The Milestones tab's date axis: from the first of the month before the
/// earliest date (or today), to the first of the month after the latest.
#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    pub start: Date,
    pub end: Date,
    /// Each month's first day, as 0..1 across the axis, and its label:
    /// "Feb", or "Jan 2027".
    pub ticks: Vec<(f32, String)>,
}

impl Axis {
    /// Where `date` sits, 0 at the start and 1 at the end.
    pub fn x(&self, date: Date) -> f32 {
        let span = (self.end - self.start).get_days().max(1) as f32;
        ((date - self.start).get_days() as f32 / span).clamp(0.0, 1.0)
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The axis for `dates`, which always takes in today. Dates that won't
/// parse are left out.
pub fn axis(dates: &[&str], today: Date) -> Axis {
    let parsed: Vec<Date> = dates
        .iter()
        .filter_map(|d| d.parse().ok())
        .chain(std::iter::once(today))
        .collect();
    let first = *parsed.iter().min().unwrap();
    let last = *parsed.iter().max().unwrap();
    let start = first.first_of_month().saturating_sub(1.month());
    let end = last.first_of_month().saturating_add(1.month());
    let mut ticks = Vec::new();
    let mut month = start;
    let mut axis = Axis {
        start,
        end,
        ticks: vec![],
    };
    while month <= end {
        let name = MONTHS[month.month() as usize - 1];
        let label = if month.month() == 1 {
            format!("{name} {}", month.year())
        } else {
            name.to_string()
        };
        ticks.push((axis.x(month), label));
        month = month.saturating_add(1.month());
    }
    axis.ticks = ticks;
    axis
}

/// Which row each label goes on, so none overlap: labels centred on `xs`,
/// `widths` wide, at least `gap` apart, on at most `rows` rows. Past that,
/// the top row takes them.
pub fn stack(xs: &[f32], widths: &[f32], gap: f32, rows: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..xs.len()).collect();
    order.sort_by(|a, b| xs[*a].total_cmp(&xs[*b]));
    let mut right: Vec<f32> = vec![f32::NEG_INFINITY; rows.max(1)];
    let mut out = vec![0; xs.len()];
    for i in order {
        let (left, end) = (xs[i] - widths[i] / 2.0, xs[i] + widths[i] / 2.0);
        let row = (0..right.len())
            .find(|r| right[*r] + gap <= left)
            .unwrap_or(right.len() - 1);
        right[row] = right[row].max(end);
        out[i] = row;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::tests::{milestone, snap};
    use crate::queue::tests::{closed, open, today};
    use crate::queue::{Options, build as build_queue};
    use std::collections::BTreeSet;

    fn roadmap() -> Snapshot {
        // v1: a and b due, b waits on c (not due: needed first); old shipped
        // and gone declined for it. v0 reached, v9 far ahead, late passed.
        snap(
            vec![
                open("a", "now", 1, &[]),
                open("b", "now", 2, &["c"]),
                open("c", "next", 1, &[]),
            ],
            vec![closed("old", "shipped", &[], &[]), closed("gone", "declined", &[], &[])],
            vec![
                milestone("v9", "2099-01-01", false, &[], &[]),
                milestone("v1", "2026-12-27", false, &["a", "b", "old", "gone"], &[]),
                milestone("v0", "2026-06-01", true, &[], &[]),
                milestone("late", "2026-11-20", false, &[], &[]),
            ],
        )
    }

    #[test]
    fn the_overview_is_in_date_order_with_each_state() {
        let list = overview(&roadmap(), today());
        let ids: Vec<&str> = list.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["v0", "late", "v1", "v9"]);
        let whens: Vec<&str> = list.iter().map(|s| s.when.as_str()).collect();
        assert_eq!(
            whens,
            [
                "√ reached 11-01",
                "2026-11-20 · late 7 days",
                "2026-12-27 · in 30 days",
                "2099-01-01 · in 26333 days",
            ]
        );
        assert_eq!(list[2].status, "due 2026-12-27 · in 30 days · not reached");
        assert_eq!(list[0].status, "reached 2026-11-01");
        assert_eq!(days(1), "1 day");
        assert!(list[0].card.reached);
        assert_eq!(list[1].card.late, Some(7));
    }

    #[test]
    fn the_phrase_is_the_filter_bars() {
        let s = roadmap();
        let page = build(&s, "v1", today()).unwrap();
        assert_eq!(page.summary.counts.phrase(), "2 due open, 1 needed first · 2 closed");
        let q = build_queue(
            &s,
            &Options {
                filter: Some("v1".into()),
                ..Options::default()
            },
            &BTreeSet::new(),
            &Default::default(),
            today(),
        );
        assert_eq!(q.filter.unwrap().counts, page.summary.counts.phrase());
    }

    #[test]
    fn progress_counts_declined_items_as_closed() {
        let page = build(&roadmap(), "v1", today()).unwrap();
        assert_eq!(page.summary.counts.progress(), (1, 1, 4));
        assert_eq!(
            page.summary.counts.progress_text(),
            "2 of 4 due items closed: 1 shipped, 1 declined"
        );
    }

    #[test]
    fn a_summary_lists_its_due_items_and_what_waits_on_it() {
        let mut s = roadmap();
        s.milestones[1].waiting = vec!["w".into()];
        s.items.push(open("w", "later", 1, &["v1", "a"]));
        let list = overview(&s, today());
        let v1 = list.iter().find(|m| m.id == "v1").unwrap();
        let due: Vec<(&str, &str, Vec<String>)> = v1
            .due
            .iter()
            .map(|d| (d.id.as_str(), d.position.as_str(), d.waits.clone()))
            .collect();
        assert_eq!(due, [("a", "Now·1", vec![]), ("b", "Now·2", vec!["c".to_string()])]);
        assert_eq!(v1.waiting, ["w"]);
        let page = build(&s, "v1", today()).unwrap();
        assert_eq!(
            page.waiting[0].detail,
            "◌ in Later · can't start before v1 · also waits on a"
        );
        assert_eq!(list.iter().find(|m| m.id == "v9").unwrap().footer(), "nothing due");
    }

    #[test]
    fn the_axis_runs_a_month_past_each_end_and_takes_in_today() {
        let a = axis(&["2026-12-31", "2027-02-28", "bad"], today());
        assert_eq!(a.start, "2026-10-01".parse::<Date>().unwrap());
        assert_eq!(a.end, "2027-03-01".parse::<Date>().unwrap());
        let labels: Vec<&str> = a.ticks.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels, ["Oct", "Nov", "Dec", "Jan 2027", "Feb", "Mar"]);
        assert_eq!((a.ticks[0].0, a.ticks[5].0), (0.0, 1.0));
        let t = a.x(today());
        assert!(t > a.ticks[1].0 && t < a.ticks[2].0, "today sits in November");
    }

    #[test]
    fn labels_that_would_overlap_stack() {
        // Two a day apart, one far off, and a fourth that finds no free row.
        assert_eq!(stack(&[100.0, 104.0, 400.0], &[80.0, 80.0, 80.0], 6.0, 3), [0, 1, 0]);
        assert_eq!(stack(&[100.0, 102.0, 104.0], &[80.0, 80.0, 80.0], 6.0, 2), [0, 1, 1]);
    }

    #[test]
    fn still_to_land_has_the_due_items_and_what_they_need_first() {
        let page = build(&roadmap(), "v1", today()).unwrap();
        let still: Vec<(String, Vec<String>)> = page.still.iter().map(|(l, d)| (l.node().key(), d.clone())).collect();
        assert_eq!(
            still,
            [
                ("i:a".into(), vec!["● ready".into()]),
                ("i:c".into(), vec!["● ready".into(), "needed first".into()]),
                ("i:b".into(), vec!["○ waits on c".into()]),
            ]
        );
        let c = &page.summary.counts;
        assert_eq!(page.still.len(), c.due_open.len() + c.needed.len());
    }

    #[test]
    fn the_closed_list_says_how_each_closed() {
        let page = build(&roadmap(), "v1", today()).unwrap();
        let closed: Vec<(&str, &str, bool, Option<&str>)> = page
            .closed
            .iter()
            .map(|c| (c.id.as_str(), c.outcome.as_str(), c.declined, c.closed.as_deref()))
            .collect();
        assert_eq!(
            closed,
            [
                ("old", "shipped as #7", false, Some("2026-11-20")),
                ("gone", "declined", true, Some("2026-11-20"))
            ]
        );
    }

    #[test]
    fn a_milestone_nothing_is_due_for() {
        let page = build(&roadmap(), "v9", today()).unwrap();
        assert!(page.still.is_empty() && page.closed.is_empty());
        assert_eq!(page.summary.counts.phrase(), "0 due open, 0 needed first · 0 closed");
        assert_eq!(page.summary.counts.progress(), (0, 0, 0));
        assert!(build(&roadmap(), "nope", today()).is_none());
    }

    /// The real CLI: every milestone of this repo's roadmap and the fixture
    /// has a page whose phrase is the filter bar's.
    #[test]
    fn the_real_cli_exports_build_every_milestone() {
        let Ok(text) = std::env::var("ROADMAP_CLI") else {
            eprintln!("skipped: set ROADMAP_CLI, e.g. \"node cli/bin/roadmap.js\", to run it");
            return;
        };
        let gui = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let env = crate::cli::Env {
            cli_override: Some(text),
            override_from_env: false,
            path: std::env::var_os("PATH"),
            cwd: gui.into(),
        };
        let cli = crate::cli::resolve(&env).unwrap();
        for dir in [gui.join("../roadmap"), gui.join("tests/fixtures/queue-states/roadmap")] {
            let s = crate::cli::export(&cli, &dir, crate::cli::TIMEOUT).unwrap();
            assert_eq!(overview(&s, today()).len(), s.milestones.len());
            for m in &s.milestones {
                let page = build(&s, &m.id, today()).unwrap();
                let o = Options {
                    filter: Some(m.id.clone()),
                    ..Options::default()
                };
                let q = build_queue(&s, &o, &BTreeSet::new(), &Default::default(), today());
                assert_eq!(q.filter.unwrap().counts, page.summary.counts.phrase(), "{}", m.id);
            }
        }
    }
}
