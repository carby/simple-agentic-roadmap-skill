//! The Milestones tab and the milestone page, as data: each milestone's
//! date and state, the one counting phrase, its progress, what is still to
//! land for it and what has closed. Pure, so every state is tested without
//! a window; `ui::milestones` and `ui::item` only paint it.

use jiff::civil::Date;

use crate::graph::{self, MilestoneCard};
use crate::page::{self, Landing};
use crate::queue::{self, Counts};
use crate::snapshot::{Milestone, Snapshot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub id: String,
    pub title: String,
    pub card: MilestoneCard,
    /// "due 12-31 · in 31 d", "late 4 d" or "reached 12-03".
    pub when: String,
    pub counts: Counts,
}

impl Summary {
    /// What a screen reader says for it.
    pub fn label(&self) -> String {
        format!(
            "milestone, {}, {}, {}, {}",
            self.id,
            self.title,
            self.when,
            self.counts.phrase()
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closed {
    pub id: String,
    pub title: String,
    /// "shipped #48" or "declined".
    pub outcome: String,
    pub declined: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilestonePage {
    pub summary: Summary,
    /// The due open items and what they need first, in an order they can
    /// land in; `needed` marks the ones not due for it.
    pub still: Vec<(Landing, bool)>,
    /// Closed items due for it, newest first.
    pub closed: Vec<Closed>,
}

fn when(m: &Milestone, card: &MilestoneCard, today: Date) -> String {
    if let Some(reached) = &m.reached {
        return format!("reached {}", queue::short_date(reached, today));
    }
    if let Some(days) = card.late {
        return format!("late {days} d");
    }
    match queue::days_since(&m.date, today) {
        Some(0) => format!("due {} · today", queue::short_date(&m.date, today)),
        Some(n) => format!("due {} · in {} d", queue::short_date(&m.date, today), -n),
        None => format!("due {}", m.date),
    }
}

fn summary(snapshot: &Snapshot, m: &Milestone, today: Date) -> Summary {
    let card = graph::milestone_card(Some(m), &m.id, today);
    Summary {
        id: m.id.clone(),
        title: m.title.clone(),
        when: when(m, &card, today),
        card,
        counts: queue::counts(snapshot, &m.id),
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
    let roots: Vec<&str> = summary.counts.due_open.iter().map(String::as_str).collect();
    let still = page::still_to_land_from(snapshot, &roots, true, false)
        .into_iter()
        .map(|l| {
            let needed = matches!(&l, Landing::Item { id, .. } if summary.counts.needed.contains(id));
            (l, needed)
        })
        .collect();
    let closed = snapshot
        .archived
        .iter()
        .filter(|i| i.due.iter().any(|d| d == id))
        .map(|i| {
            let declined = i.text("outcome") == Some("declined");
            Closed {
                id: i.id.clone(),
                title: i.title().into(),
                outcome: if declined {
                    "declined".into()
                } else {
                    i.text("shipped_as")
                        .map_or("shipped".into(), |pr| format!("shipped {pr}"))
                },
                declined,
            }
        })
        .collect();
    Some(MilestonePage { summary, still, closed })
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
        assert_eq!(whens[..3], ["reached 11-01", "late 7 d", "due 12-27 · in 30 d"]);
        assert!(
            whens[3].starts_with("due 2099-01-01 · in "),
            "another year: the full date"
        );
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
            today(),
        );
        assert_eq!(q.filter.unwrap().counts, page.summary.counts.phrase());
    }

    #[test]
    fn progress_leaves_declined_items_out() {
        let page = build(&roadmap(), "v1", today()).unwrap();
        assert_eq!(page.summary.counts.progress(), (1, 3));
        assert_eq!(
            page.summary.counts.progress_text(),
            "1 shipped of 3 · 1 declined, not counted"
        );
    }

    #[test]
    fn still_to_land_has_the_due_items_and_what_they_need_first() {
        let page = build(&roadmap(), "v1", today()).unwrap();
        let still: Vec<(String, bool)> = page.still.iter().map(|(l, n)| (l.node().key(), *n)).collect();
        assert_eq!(
            still,
            [("i:a".into(), false), ("i:c".into(), true), ("i:b".into(), false)]
        );
        let c = &page.summary.counts;
        assert_eq!(page.still.len(), c.due_open.len() + c.needed.len());
    }

    #[test]
    fn the_closed_list_says_how_each_closed() {
        let page = build(&roadmap(), "v1", today()).unwrap();
        let closed: Vec<(&str, &str, bool)> = page
            .closed
            .iter()
            .map(|c| (c.id.as_str(), c.outcome.as_str(), c.declined))
            .collect();
        assert_eq!(closed, [("old", "shipped #7", false), ("gone", "declined", true)]);
    }

    #[test]
    fn a_milestone_nothing_is_due_for() {
        let page = build(&roadmap(), "v9", today()).unwrap();
        assert!(page.still.is_empty() && page.closed.is_empty());
        assert_eq!(page.summary.counts.phrase(), "0 due open, 0 needed first · 0 closed");
        assert_eq!(page.summary.counts.progress(), (0, 0));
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
                let q = build_queue(&s, &o, &BTreeSet::new(), today());
                assert_eq!(q.filter.unwrap().counts, page.summary.counts.phrase(), "{}", m.id);
            }
        }
    }
}
