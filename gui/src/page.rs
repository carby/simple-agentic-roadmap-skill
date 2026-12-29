//! The item page as data: the header, what still has to land first, the
//! frontmatter, the text in sections split at its dated notes, and where
//! the text's links go. Pure, so every state is tested without a window;
//! `ui::item` only paints it.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::Date;
use serde_json::Value;

use crate::graph::{self, Node};
use crate::queue::{self, Chip, Glyph, Row, RowKind, Tone};
use crate::snapshot::{Item, Milestone, Snapshot};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Landing {
    Item {
        id: String,
        title: String,
        glyph: Glyph,
    },
    /// ◇: a milestone not yet reached that something here waits on.
    Milestone {
        id: String,
        title: String,
    },
}

impl Landing {
    pub fn node(&self) -> Node {
        match self {
            Landing::Item { id, .. } => Node::Item(id.clone()),
            Landing::Milestone { id, .. } => Node::Milestone(id.clone()),
        }
    }
}

/// One stretch of the text: the opening, or a dated note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// "2026-11-23, from the plan review"; None for the opening.
    pub label: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemPage {
    pub id: String,
    pub title: String,
    pub glyph: Glyph,
    pub archived: bool,
    /// "Next · rank 3 · filed 11-25 · changed 2 d ago", or
    /// "shipped #48 · closed 11-27".
    pub status: String,
    pub chips: Vec<Chip>,
    /// Why it waits, in full: what it waits on, its gate and its
    /// blocked_on, as the strip says it.
    pub reason: Vec<(String, Tone)>,
    /// "2 open dependencies, 1 needed first".
    pub summary: String,
    /// Everything still to land before it, in an order it can land in.
    pub still: Vec<Landing>,
    /// Key and value, in the file's order.
    pub frontmatter: Vec<(String, String)>,
    pub frontmatter_raw: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    Item(String),
    /// http, https or mailto: for the browser.
    External(String),
    /// A relative link to something that isn't an item, such as
    /// decisions.md: shown, but it goes nowhere.
    Ignored,
}

pub fn find<'a>(snapshot: &'a Snapshot, id: &str) -> Option<&'a Item> {
    snapshot.items.iter().chain(&snapshot.archived).find(|i| i.id == id)
}

pub fn build(snapshot: &Snapshot, id: &str, today: Date) -> Option<ItemPage> {
    let item = find(snapshot, id)?;
    let milestones: HashMap<&str, &Milestone> = snapshot.milestones.iter().map(|m| (m.id.as_str(), m)).collect();
    let strip = queue::strip(item, snapshot, today);
    let still = still_to_land(snapshot, item);
    Some(ItemPage {
        id: item.id.clone(),
        title: item.title().to_string(),
        glyph: queue::glyph(item),
        archived: item.archived,
        status: status(item, today),
        chips: if item.archived {
            vec![]
        } else {
            queue::chips(item, &milestones, today)
        },
        reason: if item.archived { vec![] } else { strip.reason },
        summary: summary(snapshot, item, &still),
        still,
        frontmatter: rows(&item.frontmatter),
        frontmatter_raw: item.frontmatter_raw.clone(),
        sections: sections(&item.body),
    })
}

fn status(item: &Item, today: Date) -> String {
    let mut parts: Vec<String> = Vec::new();
    if item.archived {
        parts.push(match (item.text("outcome"), item.text("shipped_as")) {
            (Some("declined"), _) => "declined".into(),
            (_, Some(pr)) => format!("shipped {pr}"),
            _ => "shipped".into(),
        });
        if let Some(d) = item.text("closed") {
            parts.push(format!("closed {}", queue::short_date(d, today)));
        }
    } else {
        parts.push(queue::bucket_label(item.bucket()));
        parts.push(format!("rank {}", item.rank()));
        if let Some(d) = item.text("filed") {
            parts.push(format!("filed {}", queue::short_date(d, today)));
        }
    }
    if let Some(days) = item.committed.as_deref().and_then(|d| queue::days_since(d, today)) {
        parts.push(match days {
            ..=0 => "changed today".into(),
            1 => "changed 1 d ago".into(),
            n => format!("changed {n} d ago"),
        });
    }
    parts.join(" · ")
}

/// Every open item `item` waits on, all the way up, and the unreached
/// milestones those name: dependencies first, queue order breaking ties,
/// and a milestone after the items due for it.
pub fn still_to_land(snapshot: &Snapshot, item: &Item) -> Vec<Landing> {
    still_to_land_from(snapshot, &[item.id.as_str()], false, true)
}

/// The same, from several `roots`: with `include_roots`, the open roots are
/// listed too, and with `with_milestones` false, milestones are left out.
pub fn still_to_land_from(
    snapshot: &Snapshot,
    roots: &[&str],
    include_roots: bool,
    with_milestones: bool,
) -> Vec<Landing> {
    let open: HashMap<&str, (usize, &Item)> = snapshot
        .items
        .iter()
        .enumerate()
        .map(|(n, i)| (i.id.as_str(), (n, i)))
        .collect();
    let milestones: HashMap<&str, (usize, &Milestone)> = snapshot
        .milestones
        .iter()
        .enumerate()
        .filter(|(_, m)| with_milestones && m.reached.is_none())
        .map(|(n, m)| (m.id.as_str(), (n, m)))
        .collect();

    // What it waits on, all the way up, through open items only.
    let mut items: Vec<&str> = Vec::new();
    let mut named: Vec<&str> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut stack: Vec<&str> = Vec::new();
    for root in roots {
        if include_roots {
            stack.push(root);
        } else {
            seen.insert(root);
            if let Some(r) = find(snapshot, root) {
                stack.extend(r.depends_on.iter().map(String::as_str));
            }
        }
    }
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some((_, dep)) = open.get(id) {
            items.push(id);
            stack.extend(dep.depends_on.iter().map(String::as_str));
        } else if milestones.contains_key(id) {
            named.push(id);
        }
    }

    // Kahn's algorithm, with each node's place in the queue (items, then
    // milestones by date) as its priority.
    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    enum Key {
        Item(usize),
        Milestone(usize),
    }
    let key = |id: &str| match open.get(id) {
        Some((n, _)) => Key::Item(*n),
        None => Key::Milestone(milestones[id].0),
    };
    let nodes: Vec<&str> = items.iter().chain(&named).copied().collect();
    let set: HashSet<&str> = nodes.iter().copied().collect();
    // Edges, before → after: a dependency before what depends on it, and
    // an item due for a milestone before the milestone.
    let mut before: BTreeMap<&str, HashSet<&str>> = nodes.iter().map(|n| (*n, HashSet::new())).collect();
    for id in &items {
        let it = open[id].1;
        for dep in &it.depends_on {
            if set.contains(dep.as_str()) {
                before.get_mut(id).unwrap().insert(dep.as_str());
            }
        }
        for m in &it.due {
            if set.contains(m.as_str()) {
                before.get_mut(m.as_str()).unwrap().insert(id);
            }
        }
    }
    let mut order: Vec<&str> = Vec::new();
    let mut left: Vec<&str> = nodes.clone();
    while !left.is_empty() {
        let ready = left
            .iter()
            .copied()
            .filter(|n| before[n].iter().all(|b| order.contains(b)))
            .min_by_key(|n| key(n))
            // A cycle, in a roadmap that fails check: take the first left.
            .or_else(|| left.iter().copied().min_by_key(|n| key(n)))
            .unwrap();
        order.push(ready);
        left.retain(|n| *n != ready);
    }
    order
        .into_iter()
        .map(|id| match open.get(id) {
            Some((_, i)) => Landing::Item {
                id: id.into(),
                title: i.title().into(),
                glyph: queue::glyph(i),
            },
            None => Landing::Milestone {
                id: id.into(),
                title: milestones[id].1.title.clone(),
            },
        })
        .collect()
}

fn summary(snapshot: &Snapshot, item: &Item, still: &[Landing]) -> String {
    if item.depends_on.is_empty() && item.dependents.is_empty() {
        return "No dependencies; nothing waits on it".into();
    }
    let open: Vec<&str> = still
        .iter()
        .filter_map(|l| match l {
            Landing::Item { id, .. } => Some(id.as_str()),
            Landing::Milestone { .. } => None,
        })
        .collect();
    if open.is_empty() {
        return "No open dependencies".into();
    }
    let centre = Node::Item(item.id.clone());
    let needed = open
        .iter()
        .filter(|id| graph::is_needed_first(snapshot, &centre, id))
        .count();
    let n = open.len();
    let noun = if n == 1 { "dependency" } else { "dependencies" };
    format!("{n} open {noun}, {needed} needed first")
}

fn rows(frontmatter: &Value) -> Vec<(String, String)> {
    let Some(map) = frontmatter.as_object() else {
        return vec![];
    };
    map.iter()
        .map(|(k, v)| {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Array(list) => list
                    .iter()
                    .map(|x| x.as_str().map_or_else(|| x.to_string(), String::from))
                    .collect::<Vec<_>>()
                    .join(", "),
                other => other.to_string(),
            };
            (k.clone(), text)
        })
        .collect()
}

/// The bolded date a dated note opens with: `**2026-11-23:**`,
/// `**2026-11-27: declined.**` or `**2026-11-23, from the plan review:**`.
/// Returns the label, what the bold says after the date, and the rest of
/// the line.
fn dated(line: &str) -> Option<(String, String, &str)> {
    let rest = line.strip_prefix("**")?;
    let end = rest.find("**")?;
    let (inner, after) = (&rest[..end], &rest[end + 2..]);
    let date = inner.get(..10)?;
    let bytes = date.as_bytes();
    let shape = bytes.iter().enumerate().all(|(i, b)| {
        if i == 4 || i == 7 {
            *b == b'-'
        } else {
            b.is_ascii_digit()
        }
    });
    if !shape {
        return None;
    }
    let more = &inner[10..];
    let (label, prefix) = if more.starts_with(',') {
        (
            format!("{date}{}", more.trim_end().trim_end_matches(':')),
            String::new(),
        )
    } else {
        (date.to_string(), more.trim_start_matches(':').trim().to_string())
    };
    Some((label, prefix, after.trim_start()))
}

/// The text split at each paragraph that opens with a bolded date. The date
/// becomes the section's label; anything else in the bold stays, in bold.
pub fn sections(body: &str) -> Vec<Section> {
    let mut out: Vec<Section> = vec![Section {
        label: None,
        text: String::new(),
    }];
    let mut paragraph_start = true;
    for line in body.lines() {
        if paragraph_start && let Some((label, prefix, rest)) = dated(line) {
            let text = match (prefix.is_empty(), rest.is_empty()) {
                (true, _) => rest.to_string(),
                (false, true) => format!("**{prefix}**"),
                (false, false) => format!("**{prefix}** {rest}"),
            };
            out.push(Section {
                label: Some(label),
                text: format!("{text}\n"),
            });
        } else {
            let last = out.last_mut().unwrap();
            last.text.push_str(line);
            last.text.push('\n');
        }
        paragraph_start = line.trim().is_empty();
    }
    for s in &mut out {
        s.text = s.text.trim().to_string();
    }
    if out[0].text.is_empty() && out.len() > 1 {
        out.remove(0);
    }
    out
}

/// "a", "a and b", "a, b and c".
pub fn join_and(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What an open item still waits on: its open dependencies, and the
/// milestones its depends_on names that nobody has reached, as ◇.
pub fn waits_on(snapshot: &Snapshot, item: &Item) -> Vec<String> {
    item.depends_on
        .iter()
        .filter_map(|d| {
            if snapshot.items.iter().any(|i| &i.id == d) {
                Some(d.clone())
            } else if snapshot.milestones.iter().any(|m| &m.id == d && m.reached.is_none()) {
                Some(format!("◇ {d}"))
            } else {
                None
            }
        })
        .collect()
}

/// An item's state in words: "● ready", "○ waits on a and ◇ m",
/// "◌ in Later", "⊘ blocked on a question", or "archived".
pub fn state_words(snapshot: &Snapshot, item: &Item) -> String {
    match queue::glyph(item) {
        Glyph::Archived => "archived".into(),
        Glyph::Later => "◌ in Later".into(),
        Glyph::Blocked => "⊘ blocked on a question".into(),
        Glyph::Ready => "● ready".into(),
        Glyph::Waiting | Glyph::Unknown => {
            let waits = waits_on(snapshot, item);
            if waits.is_empty() {
                "○ waiting".into()
            } else {
                format!("○ waits on {}", join_and(&waits))
            }
        }
    }
}

/// A line of Still to land's detail, around `centre`: its state, then
/// "needed first" and "gate" where they apply. The parts, to join with " · ".
pub fn landing_detail(snapshot: &Snapshot, id: &str, centre: &Node) -> Vec<String> {
    let Some(item) = find(snapshot, id) else {
        return vec![];
    };
    let mut parts = vec![state_words(snapshot, item)];
    if graph::is_needed_first(snapshot, centre, id) {
        parts.push("needed first".into());
    }
    if item.text("gate").is_some() {
        parts.push("gate".into());
    }
    parts
}

/// Where a link in an item's text goes.
pub fn link_target(snapshot: &Snapshot, dest: &str) -> Link {
    let dest = dest.trim();
    let lower = dest.to_ascii_lowercase();
    if ["http://", "https://", "mailto:"].iter().any(|s| lower.starts_with(s)) {
        return Link::External(dest.to_string());
    }
    let path = dest.split('#').next().unwrap_or("");
    let Some(stem) = path.rsplit('/').next().and_then(|f| f.strip_suffix(".md")) else {
        return Link::Ignored;
    };
    if find(snapshot, stem).is_some() {
        Link::Item(stem.to_string())
    } else {
        Link::Ignored
    }
}

/// The items before and after `id` among the queue's rows as they show,
/// and where it is: "Queue (6 of 8)".
pub fn neighbours(rows: &[Row], id: &str) -> (Option<String>, Option<String>, String) {
    let ids: Vec<&str> = rows
        .iter()
        .filter_map(|r| match &r.kind {
            RowKind::Item(i) => Some(i.id.as_str()),
            _ => None,
        })
        .collect();
    match ids.iter().position(|i| *i == id) {
        Some(at) => (
            at.checked_sub(1).map(|p| ids[p].to_string()),
            ids.get(at + 1).map(|s| s.to_string()),
            format!("Queue ({} of {})", at + 1, ids.len()),
        ),
        None => (None, None, "Queue".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::tests::{milestone, snap};
    use crate::queue::tests::{closed, open, today};
    use crate::queue::{Options, build as build_queue};
    use serde_json::json;
    use std::collections::BTreeSet;

    fn item(id: &str, bucket: &str, rank: i64, deps: &[&str]) -> Item {
        open(id, bucket, rank, deps)
    }

    #[test]
    fn the_status_line_open_and_archived() {
        let mut a = item("a", "next", 3, &[]);
        a.committed = Some("2026-11-25".into());
        let s = snap(vec![a], vec![closed("old", "shipped", &[], &[])], vec![]);
        let page = build(&s, "a", today()).unwrap();
        assert_eq!(page.status, "Next · rank 3 · filed 11-12 · changed 2 d ago");
        let page = build(&s, "old", today()).unwrap();
        assert_eq!(page.status, "shipped #7 · closed 11-20");
        assert!(page.archived);
        assert!(build(&s, "gone", today()).is_none());
    }

    #[test]
    fn still_to_land_is_in_an_order_it_can_land_in() {
        // x (now·1) waits on b (next·1), which waits on c (next·2): c ranks
        // below b, so queue order alone would be wrong. b also waits on v1,
        // which a is due for.
        let s = snap(
            vec![
                item("x", "now", 1, &["b", "a"]),
                item("a", "now", 2, &[]),
                item("b", "next", 1, &["c", "v1"]),
                item("c", "next", 2, &[]),
            ],
            vec![],
            vec![milestone("v1", "2099-01-01", false, &["a"], &["b"])],
        );
        let x = find(&s, "x").unwrap();
        let order: Vec<String> = still_to_land(&s, x).iter().map(|l| l.node().key()).collect();
        assert_eq!(order, ["i:a", "i:c", "m:v1", "i:b"]);
    }

    #[test]
    fn still_to_land_skips_closed_items_and_reached_milestones() {
        let s = snap(
            vec![item("x", "now", 1, &["old", "done"])],
            vec![closed("old", "shipped", &[], &[])],
            vec![milestone("done", "2026-01-01", true, &[], &[])],
        );
        assert!(still_to_land(&s, find(&s, "x").unwrap()).is_empty());
        assert_eq!(build(&s, "x", today()).unwrap().summary, "No open dependencies");
    }

    #[test]
    fn the_summary_counts_what_still_has_to_land() {
        let s = snap(
            vec![
                item("x", "now", 1, &["a", "b"]),
                item("a", "now", 2, &[]),
                item("b", "now", 3, &["c"]),
                item("c", "now", 4, &[]),
            ],
            vec![],
            vec![milestone("v1", "2099-01-01", false, &["x", "a"], &[])],
        );
        let page = build(&s, "x", today()).unwrap();
        assert_eq!(page.still.len(), 3);
        assert_eq!(page.summary, "3 open dependencies, 2 needed first");
        let page = build(&s, "b", today()).unwrap();
        assert_eq!(page.summary, "1 open dependency, 0 needed first");
        let lone = snap(vec![item("a", "now", 1, &[])], vec![], vec![]);
        assert_eq!(
            build(&lone, "a", today()).unwrap().summary,
            "No dependencies; nothing waits on it"
        );
    }

    #[test]
    fn the_frontmatter_keeps_the_files_order() {
        let mut a = item("a", "now", 1, &[]);
        a.frontmatter = json!({"id": "a", "title": "A", "bucket": "now", "depends_on": ["b", "c"], "rank": 1});
        a.frontmatter_raw = "id = \"a\"".into();
        let s = snap(vec![a], vec![], vec![]);
        let page = build(&s, "a", today()).unwrap();
        let keys: Vec<&str> = page.frontmatter.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["id", "title", "bucket", "depends_on", "rank"]);
        assert_eq!(page.frontmatter[3].1, "b, c");
        assert_eq!(page.frontmatter_raw, "id = \"a\"");
    }

    #[test]
    fn the_text_splits_at_each_shape_of_dated_note() {
        let body = "\nOpening.\n\nMore.\n\n**2026-11-23:** plain.\nSecond line.\n\n\
                    **2026-11-27: declined.** Because.\n\n\
                    **2026-11-23, from the plan review:** reviewed.\n\n\
                    **2026-11-24, what the work corrected:**\n- a list\n\n\
                    Not **2026-01-01:** mid-paragraph.\n";
        let s = sections(body);
        let labels: Vec<Option<&str>> = s.iter().map(|x| x.label.as_deref()).collect();
        assert_eq!(
            labels,
            [
                None,
                Some("2026-11-23"),
                Some("2026-11-27"),
                Some("2026-11-23, from the plan review"),
                Some("2026-11-24, what the work corrected"),
            ]
        );
        assert_eq!(s[0].text, "Opening.\n\nMore.");
        assert_eq!(s[1].text, "plain.\nSecond line.");
        assert_eq!(s[2].text, "**declined.** Because.");
        assert_eq!(s[3].text, "reviewed.");
        assert!(s[4].text.starts_with("- a list"));
        assert!(s[4].text.ends_with("Not **2026-01-01:** mid-paragraph."));

        let notes_only = sections("**2026-11-23:** only.\n");
        assert_eq!(notes_only.len(), 1);
        assert_eq!(notes_only[0].label.as_deref(), Some("2026-11-23"));
    }

    #[test]
    fn links_go_to_items_the_browser_or_nowhere() {
        let s = snap(
            vec![item("a", "now", 1, &[])],
            vec![closed("old", "shipped", &[], &[])],
            vec![],
        );
        for dest in ["a.md", "../items/a.md", "items/a.md", "a.md#why"] {
            assert_eq!(link_target(&s, dest), Link::Item("a".into()), "{dest}");
        }
        assert_eq!(link_target(&s, "../archive/old.md"), Link::Item("old".into()));
        for dest in ["https://x.org/a.md", "http://x.org", "mailto:me@x.org"] {
            assert_eq!(link_target(&s, dest), Link::External(dest.into()));
        }
        for dest in [
            "../decisions.md",
            "../../cli/docs/json.md",
            "../README.md",
            "#top",
            "../cli",
        ] {
            assert_eq!(link_target(&s, dest), Link::Ignored, "{dest}");
        }
    }

    #[test]
    fn neighbours_in_the_queue_as_it_shows() {
        let s = snap(
            vec![
                item("a", "now", 1, &[]),
                item("b", "now", 2, &[]),
                item("c", "next", 1, &[]),
            ],
            vec![],
            vec![],
        );
        let q = build_queue(&s, &Options::default(), &BTreeSet::new(), &Default::default(), today());
        assert_eq!(
            neighbours(&q.rows, "b"),
            (Some("a".into()), Some("c".into()), "Queue (2 of 3)".into())
        );
        assert_eq!(neighbours(&q.rows, "a").0, None);
        assert_eq!(neighbours(&q.rows, "zz"), (None, None, "Queue".into()));
    }

    /// The real CLI: every item of the linked and queue-states fixtures has
    /// a page, and every Markdown link in its text is an item or knowingly
    /// goes nowhere. The linked fixture has links of every kind to follow.
    #[test]
    #[ignore = "needs ROADMAP_CLI; run with -- --include-ignored"]
    fn the_real_cli_exports_build_every_page() {
        let gui = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let cli = crate::cli::real_cli();
        for dir in [
            gui.join("tests/fixtures/linked/roadmap"),
            gui.join("tests/fixtures/queue-states/roadmap"),
        ] {
            let s = crate::cli::export(&cli, &dir, crate::cli::TIMEOUT).unwrap();
            for item in s.items.iter().chain(&s.archived) {
                let page = build(&s, &item.id, today()).unwrap();
                assert!(!page.frontmatter_raw.is_empty(), "{}", item.id);
                for dest in md_links(&item.body) {
                    match link_target(&s, &dest) {
                        Link::Item(_) | Link::External(_) => {}
                        Link::Ignored => {
                            // A link that looks like an item's must be one.
                            let path = dest.split('#').next().unwrap_or("");
                            let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
                            let item_like = path.ends_with(".md")
                                && ["", "items", "archive", "../items", "../archive"].contains(&dir)
                                && !["README.md", "done.md", "decisions.md"]
                                    .iter()
                                    .any(|f| path.ends_with(f));
                            assert!(!item_like, "{}: {dest} names no item", item.id);
                        }
                    }
                }
            }
        }

        let s = crate::cli::export(&cli, &gui.join("tests/fixtures/linked/roadmap"), crate::cli::TIMEOUT).unwrap();
        let targets = |items: &[Item]| -> Vec<Link> {
            let dests = items.iter().flat_map(|i| md_links(&i.body));
            dests.map(|d| link_target(&s, &d)).collect()
        };
        let (open, archived) = (targets(&s.items), targets(&s.archived));
        assert!(open.iter().any(|l| matches!(l, Link::Item(_))), "open to an item");
        assert!(
            archived.iter().any(|l| matches!(l, Link::Item(_))),
            "archived to an item"
        );
        let all = || open.iter().chain(&archived);
        assert!(all().any(|l| matches!(l, Link::External(_))), "to the web");
        assert!(all().any(|l| matches!(l, Link::Ignored)), "to decisions.md");
        let noted = build(&s, "thumbnail-cache", today()).unwrap();
        let labels: Vec<Option<&str>> = noted.sections.iter().map(|x| x.label.as_deref()).collect();
        assert_eq!(labels, [None, Some("2026-10-02, from the review"), Some("2026-10-10")]);
    }

    /// The destinations of `[text](dest)` links.
    fn md_links(body: &str) -> Vec<String> {
        body.split("](")
            .skip(1)
            .filter_map(|rest| rest.split(')').next().map(String::from))
            .collect()
    }

    #[test]
    fn landing_detail_says_the_state_and_why_it_matters_here() {
        let mut gated = item("g", "now", 3, &["a", "v1"]);
        gated.frontmatter = json!({"title": "G", "bucket": "now", "rank": 3, "gate": "when ready"});
        let s = snap(
            vec![
                item("a", "now", 1, &[]),
                gated,
                item("x", "now", 4, &["a", "g"]),
                item("l", "later", 1, &[]),
            ],
            vec![],
            vec![
                milestone("v1", "2099-01-01", false, &["x"], &[]),
                milestone("v0", "2026-01-01", true, &[], &[]),
            ],
        );
        let around = |c: &str| Node::Item(c.into());
        assert_eq!(landing_detail(&s, "a", &around("x")), ["● ready", "needed first"]);
        assert_eq!(
            landing_detail(&s, "g", &around("x")),
            ["○ waits on a and ◇ v1", "needed first", "gate"]
        );
        assert_eq!(
            landing_detail(&s, "l", &around("x")),
            ["◌ in Later", "needed first"],
            "not due for v1, so needed first, though nothing here waits on it"
        );
        let m = Node::Milestone("v1".into());
        assert_eq!(landing_detail(&s, "x", &m), ["○ waits on a and g"]);
        assert_eq!(landing_detail(&s, "a", &m), ["● ready", "needed first"]);
        assert_eq!(join_and(&["a".into(), "b".into(), "c".into()]), "a, b and c");
    }
}
