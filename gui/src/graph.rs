//! The dependency graph both detail pages draw, as data: which nodes show
//! around a centre, in which column and order, what is cut off at each end,
//! where each card sits, and how the arrow keys move between cards. Pure, so
//! every case is tested without a window; `ui::graph` only paints it.
//!
//! Columns run left to right: what the centre waits on to its left (negative
//! columns), what waits on it to its right. A node sits at its longest-path
//! level among the nodes shown, so every edge runs left to right.

use std::collections::{BTreeSet, HashMap, HashSet};

use jiff::civil::Date;

use crate::queue::{self, Glyph};
use crate::snapshot::{Item, Milestone, Snapshot};

pub const CARD_W: f32 = 180.0;
pub const CARD_H: f32 = 64.0;
/// From one column's left edge to the next.
pub const PITCH: f32 = 240.0;
/// Between two cards in a column.
pub const GAP: f32 = 12.0;
/// Cards a column shows before "+n more in this level".
pub const CAP: usize = 3;
/// A depth that shows every level on its side, however deep it goes.
pub const ALL: usize = usize::MAX;

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Node {
    Item(String),
    Milestone(String),
}

impl Node {
    pub fn id(&self) -> &str {
        match self {
            Node::Item(id) | Node::Milestone(id) => id,
        }
    }

    /// The key of the card that stands for it.
    pub fn key(&self) -> String {
        match self {
            Node::Item(id) => format!("i:{id}"),
            Node::Milestone(id) => format!("m:{id}"),
        }
    }
}

/// How the graph is opened up, as the person set it on this page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opts {
    /// Levels shown each way; at least 1, or `ALL`, which stays "every
    /// level" when the roadmap grows.
    pub up: usize,
    pub down: usize,
    /// Whether every column's closed upstream items show one by one, not
    /// folded: Show archived.
    pub done_unfolded: bool,
    /// Columns whose closed items show one by one. The graph walks on past
    /// them, so what they wait on shows in the next column out.
    pub done_open: BTreeSet<i32>,
    /// Columns that show every card, past `CAP`.
    pub full: BTreeSet<i32>,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            up: 1,
            down: 1,
            done_unfolded: false,
            done_open: BTreeSet::new(),
            full: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MilestoneCard {
    pub title: String,
    pub date: Option<String>,
    pub reached: bool,
    /// Days past its date, unreached.
    pub late: Option<i64>,
    /// How its work stands; only on a milestone at the centre.
    pub counts: Option<crate::queue::Counts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Item {
        glyph: Glyph,
        title: String,
        needed_first: bool,
        /// "shipped #7" or "declined", on a closed item.
        outcome: Option<String>,
        declined: bool,
    },
    Milestone(MilestoneCard),
    /// Closed upstream items, folded: "√ n done" (or "closed", around a
    /// milestone). Enter shows them in its place, as a history step that
    /// Back undoes.
    Done {
        count: usize,
    },
    /// "+n more in this level"; Enter shows them all in its place, as a
    /// history step that Back undoes. `first` is the key of the first card
    /// it hides, which takes the focus.
    More {
        count: usize,
        first: String,
    },
    /// The end of one side: what is cut off beyond it, every level of it.
    /// Enter shows them all.
    Further {
        up: bool,
        /// Levels beyond the deepest column shown.
        levels: usize,
        detail: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub kind: Kind,
    /// The node it stands for; None for folds and end cards.
    pub node: Option<Node>,
    pub column: i32,
    /// Its place in the column, from the top.
    pub row: usize,
    /// Stable across frames and reloads, for focus.
    pub key: String,
    /// What a screen reader says, and what Enter does.
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    Open,
    /// From a closed item.
    Done,
    /// To or from a milestone.
    Milestone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Edge {
    /// Card indexes: `from` is to the left of `to`.
    pub from: usize,
    pub to: usize,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Graph {
    /// In reading order: column by column, left to right, top to bottom.
    /// The centre is one of them, in column 0.
    pub cards: Vec<Card>,
    pub edges: Vec<Edge>,
    pub centre: usize,
    /// The one line G collapses the graph to: "↑ 3 · ↓ 2 · ◆ v3".
    pub summary: String,
    /// Around a milestone, what each run of columns holds.
    pub headings: Vec<Heading>,
}

/// A heading over columns `from..=to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub from: i32,
    pub to: i32,
    pub text: String,
}

/// Whether `centre` is in the snapshot.
pub fn exists(snapshot: &Snapshot, centre: &Node) -> bool {
    match centre {
        Node::Item(id) => snapshot.items.iter().chain(&snapshot.archived).any(|i| &i.id == id),
        Node::Milestone(id) => snapshot.milestones.iter().any(|m| &m.id == id),
    }
}

struct Index<'a> {
    items: HashMap<&'a str, &'a Item>,
    milestones: HashMap<&'a str, &'a Milestone>,
    /// Queue order for open items, then archived ones newest first.
    order: HashMap<&'a str, usize>,
}

impl<'a> Index<'a> {
    fn new(s: &'a Snapshot) -> Self {
        let all = s.items.iter().chain(&s.archived);
        Index {
            items: all.clone().map(|i| (i.id.as_str(), i)).collect(),
            milestones: s.milestones.iter().map(|m| (m.id.as_str(), m)).collect(),
            order: all.enumerate().map(|(n, i)| (i.id.as_str(), n)).collect(),
        }
    }

    /// A name in `depends_on` or `due` as a node: a milestone if one is
    /// declared by that id, else an item. Unknown names are dropped.
    fn node(&self, id: &str) -> Option<Node> {
        if self.milestones.contains_key(id) {
            Some(Node::Milestone(id.into()))
        } else if self.items.contains_key(id) {
            Some(Node::Item(id.into()))
        } else {
            None
        }
    }

    fn item(&self, node: &Node) -> Option<&'a Item> {
        match node {
            Node::Item(id) => self.items.get(id.as_str()).copied(),
            Node::Milestone(_) => None,
        }
    }

    fn closed(&self, node: &Node) -> bool {
        self.item(node).is_some_and(|i| i.archived)
    }
}

/// The two directions of the graph, around one centre.
struct Walk<'a, 'b> {
    ix: &'b Index<'a>,
    centre: &'b Node,
    /// Closed items shown one by one, which the walk goes on past.
    pass: &'b HashSet<Node>,
}

impl Walk<'_, '_> {
    /// What `node` waits on, as the graph draws it. Milestones and closed
    /// items are end points: neither is expanded.
    fn up(&self, node: &Node) -> Vec<Node> {
        match (node, self.centre) {
            (Node::Milestone(m), Node::Milestone(c)) if m == c => {
                let mut due: Vec<Node> = self
                    .ix
                    .items
                    .values()
                    .filter(|i| i.due.iter().any(|d| d == m))
                    .map(|i| Node::Item(i.id.clone()))
                    .collect();
                due.sort();
                due
            }
            (Node::Milestone(_), _) => vec![],
            (Node::Item(_), centre) => {
                let Some(item) = self.ix.item(node) else { return vec![] };
                if item.archived && node != centre && !self.pass.contains(node) {
                    return vec![];
                }
                let deps = item.depends_on.iter().filter_map(|d| self.ix.node(d));
                match centre {
                    // Around a milestone: what its due items wait on, open
                    // or due for it too; not other milestones.
                    // Past a closed item, everything it waited on.
                    Node::Milestone(m) => deps
                        .filter(|d| match self.ix.item(d) {
                            Some(i) => !i.archived || item.archived || i.due.iter().any(|x| x == m),
                            None => false,
                        })
                        .collect(),
                    Node::Item(_) => deps.collect(),
                }
            }
        }
    }

    /// What waits on `node`.
    fn down(&self, node: &Node) -> Vec<Node> {
        match node {
            Node::Milestone(m) if node == self.centre => {
                let waiting = self.ix.milestones.get(m.as_str()).map(|ms| ms.waiting.clone());
                waiting
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|w| self.ix.node(w))
                    .collect()
            }
            Node::Milestone(_) => vec![],
            Node::Item(_) => {
                let Some(item) = self.ix.item(node) else { return vec![] };
                item.dependents
                    .iter()
                    .chain(&item.due)
                    .filter_map(|d| self.ix.node(d))
                    .collect()
            }
        }
    }

    fn next(&self, node: &Node, up: bool) -> Vec<Node> {
        if up { self.up(node) } else { self.down(node) }
    }
}

/// One side of the graph: the nodes shown, at their longest-path level, and
/// everything cut off beyond them.
struct Side {
    levels: HashMap<Node, usize>,
    cut: Vec<Node>,
}

fn side(walk: &Walk, up: bool, limit: usize, exclude: &HashSet<Node>) -> Side {
    // Shortest distances decide what shows.
    let mut dist: HashMap<Node, usize> = HashMap::new();
    let mut frontier = vec![walk.centre.clone()];
    let mut depth = 0;
    let mut cut: Vec<Node> = Vec::new();
    let mut seen: HashSet<Node> = HashSet::from([walk.centre.clone()]);
    while !frontier.is_empty() {
        depth += 1;
        let mut next = Vec::new();
        // An opened fold's items show what they waited on, past the limit:
        // the next column out, with its edges. They go first, so what
        // they reach shows even when another path reaches it too.
        let opened: HashSet<Node> = frontier
            .iter()
            .filter(|n| up && walk.pass.contains(*n) && (*n == walk.centre || dist.contains_key(*n)))
            .cloned()
            .collect();
        frontier.sort_by_key(|n| !opened.contains(n));
        for node in &frontier {
            let past = opened.contains(node);
            for n in walk.next(node, up) {
                if exclude.contains(&n) || !seen.insert(n.clone()) {
                    continue;
                }
                if depth <= limit || past {
                    dist.insert(n.clone(), depth);
                } else {
                    cut.push(n.clone());
                }
                next.push(n);
            }
        }
        frontier = next;
    }
    // Longest paths among what shows, relaxed at most once per node, so a
    // cycle in a broken roadmap can't loop.
    let mut levels: HashMap<Node, usize> = dist.clone();
    for _ in 0..=levels.len() {
        let mut changed = false;
        let mut sources: Vec<(Node, usize)> = levels.iter().map(|(n, l)| (n.clone(), *l)).collect();
        sources.push((walk.centre.clone(), 0));
        for (node, level) in sources {
            for n in walk.next(&node, up) {
                if let Some(l) = levels.get_mut(&n)
                    && *l < level + 1
                {
                    *l = level + 1;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    Side { levels, cut }
}

/// "2 open, 1 done, 1 ◇": what an end card counts, each kind once.
fn breakdown(ix: &Index, nodes: &[Node], up: bool) -> String {
    let (mut open, mut done, mut milestones) = (0, 0, 0);
    for n in nodes {
        match n {
            Node::Milestone(_) => milestones += 1,
            n if ix.closed(n) => done += 1,
            _ => open += 1,
        }
    }
    let diamond = if up { "◇" } else { "◆" };
    [
        (open, "open".to_string()),
        (done, "done".to_string()),
        (milestones, diamond.to_string()),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| format!("{n} {what}"))
    .collect::<Vec<_>>()
    .join(", ")
}

/// A breakdown in words, for a screen reader: "1 ◇" is "1 milestone".
fn spoken(detail: &str) -> String {
    detail
        .split(", ")
        .map(|part| match part.split_once(' ') {
            Some(("1", "◇" | "◆")) => "1 milestone".to_string(),
            Some((n, "◇" | "◆")) => format!("{n} milestones"),
            _ => part.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The milestones an upstream item is needed first for: around an item due
/// for milestones, an open item upstream that isn't due for any of them;
/// around a milestone, an open item upstream that isn't due for it.
fn needed_first(ix: &Index, centre: &Node, node: &Node) -> bool {
    let Some(item) = ix.item(node).filter(|i| !i.archived) else {
        return false;
    };
    let targets: Vec<&String> = match centre {
        Node::Milestone(m) => vec![m],
        Node::Item(_) => match ix.item(centre) {
            Some(c) => c.due.iter().collect(),
            None => vec![],
        },
    };
    !targets.is_empty() && !item.due.iter().any(|d| targets.contains(&d))
}

/// How many levels `centre` has on one side, all the way out, with the
/// folds `opts` opens walked past.
pub fn depth(snapshot: &Snapshot, centre: &Node, up: bool, opts: &Opts) -> usize {
    let ix = Index::new(snapshot);
    let pass = passed(&ix, centre, opts);
    let walk = Walk {
        ix: &ix,
        centre,
        pass: &pass,
    };
    // Downstream leaves out what is upstream, as `build` does.
    let exclude: HashSet<Node> = if up {
        HashSet::new()
    } else {
        side(&walk, true, ALL, &HashSet::new()).levels.into_keys().collect()
    };
    side(&walk, up, ALL, &exclude)
        .levels
        .values()
        .copied()
        .max()
        .unwrap_or(1)
        .max(1)
}

/// Whether `id` is needed first around `centre`, by the one rule the graph
/// tints its cards by.
pub fn is_needed_first(snapshot: &Snapshot, centre: &Node, id: &str) -> bool {
    needed_first(&Index::new(snapshot), centre, &Node::Item(id.into()))
}

pub fn milestone_card(m: Option<&Milestone>, id: &str, today: Date) -> MilestoneCard {
    let reached = m.is_some_and(|m| m.reached.is_some());
    let date = m.map(|m| m.date.clone());
    let late = match (&date, reached) {
        (Some(d), false) => queue::days_since(d, today).filter(|&n| n > 0),
        _ => None,
    };
    MilestoneCard {
        title: m.map_or_else(|| id.to_string(), |m| m.title.clone()),
        date,
        reached,
        late,
        counts: None,
    }
}

fn node_card(ix: &Index, centre: &Node, node: &Node, column: i32, today: Date) -> Card {
    let (kind, label) = match node {
        Node::Milestone(id) => {
            let m = milestone_card(ix.milestones.get(id.as_str()).copied(), id, today);
            let state = if m.reached {
                "reached".to_string()
            } else if let Some(days) = m.late {
                format!("late {days} days")
            } else {
                m.date.clone().map_or("undeclared".into(), |d| format!("due {d}"))
            };
            let label = format!("milestone, {id}, {}, {state}", m.title);
            (Kind::Milestone(m), label)
        }
        Node::Item(id) => {
            let item = ix.item(node);
            let glyph = item.map_or(Glyph::Unknown, queue::glyph);
            let title = item.map_or(id.as_str(), |i| i.title()).to_string();
            let declined = item.and_then(|i| i.text("outcome")) == Some("declined");
            let outcome = item.filter(|i| i.archived).map(|i| {
                if declined {
                    "declined".to_string()
                } else {
                    i.text("shipped_as")
                        .map_or("shipped".into(), |pr| format!("shipped {pr}"))
                }
            });
            let needed = column < 0 && needed_first(ix, centre, node);
            let mut label = format!("{}, {id}, {title}", glyph.word());
            if let Some(o) = &outcome {
                label.push_str(&format!(", {o}"));
            }
            if needed {
                label.push_str(", needed first");
            }
            (
                Kind::Item {
                    glyph,
                    title,
                    needed_first: needed,
                    outcome,
                    declined,
                },
                label,
            )
        }
    };
    Card {
        kind,
        key: node.key(),
        node: Some(node.clone()),
        column,
        row: 0,
        label,
    }
}

/// The closed items the walk goes on past: those in columns whose fold is
/// open. Walking past them can open up more, so it goes on until nothing
/// new shows. Every level counts, so `depth` and the end cards agree with
/// what an open fold reveals.
fn passed(ix: &Index, centre: &Node, opts: &Opts) -> HashSet<Node> {
    let open = |column: i32| opts.done_unfolded || opts.done_open.contains(&column);
    let mut pass: HashSet<Node> = HashSet::new();
    if !opts.done_unfolded && opts.done_open.is_empty() {
        return pass;
    }
    loop {
        let walk = Walk {
            ix,
            centre,
            pass: &pass,
        };
        let up = side(&walk, true, ALL, &HashSet::new());
        let columns = upstream_columns(ix, centre, &up, &pass);
        let more: Vec<Node> = columns
            .iter()
            .filter(|(c, _)| open(**c))
            .flat_map(|(_, nodes)| nodes)
            .filter(|n| ix.closed(n) && *n != centre && !pass.contains(*n))
            .cloned()
            .collect();
        if more.is_empty() {
            return pass;
        }
        pass.extend(more);
    }
}

/// The upstream side's columns. Around a milestone, every closed item due
/// for it that isn't walked past folds into one card, in the leftmost
/// column: such items have nothing upstream, so their edges still run left
/// to right.
fn upstream_columns(ix: &Index, centre: &Node, up: &Side, pass: &HashSet<Node>) -> HashMap<i32, Vec<Node>> {
    let mut columns: HashMap<i32, Vec<Node>> = HashMap::new();
    for (n, l) in &up.levels {
        columns.entry(-(*l as i32)).or_default().push(n.clone());
    }
    if matches!(centre, Node::Milestone(_))
        && let Some(&leftmost) = columns.keys().min()
    {
        let mut closed: Vec<Node> = Vec::new();
        for nodes in columns.values_mut() {
            closed.extend(nodes.extract_if(.., |n| ix.closed(n) && !pass.contains(n)));
        }
        columns.retain(|_, nodes| !nodes.is_empty());
        columns.entry(leftmost).or_default().extend(closed);
    }
    columns
}

pub fn build(snapshot: &Snapshot, centre: &Node, opts: &Opts, today: Date) -> Graph {
    let ix = Index::new(snapshot);
    let open = |column: i32| opts.done_unfolded || opts.done_open.contains(&column);
    let pass = passed(&ix, centre, opts);
    let walk = Walk {
        ix: &ix,
        centre,
        pass: &pass,
    };
    let up = side(&walk, true, opts.up.max(1), &HashSet::new());
    // A node on both sides (a cycle) shows on the left only.
    let upstream: HashSet<Node> = up.levels.keys().cloned().collect();
    let down = side(&walk, false, opts.down.max(1), &upstream);

    // Columns of nodes, ordered: open items in queue order, closed ones,
    // then milestones by date.
    let mut columns = upstream_columns(&ix, centre, &up, &pass);
    for (n, l) in &down.levels {
        columns.entry(*l as i32).or_default().push(n.clone());
    }
    let sort_key = |n: &Node| match n {
        Node::Item(id) => (
            0,
            ix.closed(n),
            ix.order.get(id.as_str()).copied().unwrap_or(usize::MAX),
            String::new(),
        ),
        Node::Milestone(id) => (
            1,
            false,
            0,
            ix.milestones.get(id.as_str()).map_or("~".into(), |m| m.date.clone()) + id,
        ),
    };
    let done_word = if matches!(centre, Node::Milestone(_)) {
        "closed"
    } else {
        "done"
    };

    // Each column's cards, with the node each card stands for, so edges can
    // find the card a folded or capped node went into.
    let mut cards: Vec<Card> = Vec::new();
    let mut card_of: HashMap<Node, usize> = HashMap::new();
    let mut keys: Vec<i32> = columns.keys().copied().collect();
    keys.push(0);
    let (min, max) = (*keys.iter().min().unwrap(), *keys.iter().max().unwrap());
    let far_up = (!up.cut.is_empty()).then_some(min - 1);
    let far_down = (!down.cut.is_empty()).then_some(max + 1);
    let first = far_up.unwrap_or(min);
    let last = far_down.unwrap_or(max);
    for column in first..=last {
        let mut list: Vec<(Card, Vec<Node>)> = Vec::new();
        if column == 0 {
            let mut card = node_card(&ix, centre, centre, 0, today);
            card.label = format!("{}, the centre", card.label);
            list.push((card, vec![centre.clone()]));
        } else if Some(column) == far_up || Some(column) == far_down {
            let is_up = column < 0;
            let shown = if is_up { &up } else { &down };
            let word = if is_up { "up" } else { "down" };
            // Everything beyond, at every level, counted once.
            let exclude = if is_up { HashSet::new() } else { upstream.clone() };
            let all = side(&walk, is_up, ALL, &exclude);
            let beyond: Vec<Node> = all
                .levels
                .keys()
                .filter(|n| !shown.levels.contains_key(*n))
                .cloned()
                .collect();
            let deepest_all = all.levels.values().copied().max().unwrap_or(0);
            let deepest = shown.levels.values().copied().max().unwrap_or(0);
            let levels = deepest_all.saturating_sub(deepest).max(1);
            let detail = breakdown(&ix, &beyond, is_up);
            let plural = if levels == 1 { "level" } else { "levels" };
            list.push((
                Card {
                    label: format!(
                        "{levels} more {plural} {word}: {}. Enter shows them; Back returns",
                        spoken(&detail)
                    ),
                    kind: Kind::Further {
                        up: is_up,
                        levels,
                        detail,
                    },
                    node: None,
                    column,
                    row: 0,
                    key: format!("further-{word}"),
                },
                vec![],
            ));
        } else {
            let mut nodes = columns.remove(&column).unwrap_or_default();
            nodes.sort_by_key(|n| sort_key(n));
            let (closed, rest): (Vec<Node>, Vec<Node>) = nodes
                .into_iter()
                .partition(|n| column < 0 && ix.closed(n) && n != centre);
            let (items, milestones): (Vec<Node>, Vec<Node>) =
                rest.into_iter().partition(|n| matches!(n, Node::Item(_)));
            for n in &items {
                list.push((node_card(&ix, centre, n, column, today), vec![n.clone()]));
            }
            // Where unfolded closed items go: they never count against the
            // cap, so one Enter shows them all.
            let mut closed_at = None;
            if !closed.is_empty() && open(column) {
                closed_at = Some(list.len());
            } else if !closed.is_empty() {
                let count = closed.len();
                list.push((
                    Card {
                        label: format!("{count} {done_word}. Enter shows them; Back folds them"),
                        kind: Kind::Done { count },
                        node: None,
                        column,
                        row: 0,
                        key: format!("done{column}"),
                    },
                    closed.clone(),
                ));
            }
            for n in &milestones {
                list.push((node_card(&ix, centre, n, column, today), vec![n.clone()]));
            }
            if list.len() > CAP && !opts.full.contains(&column) {
                let hidden: Vec<(Card, Vec<Node>)> = list.split_off(CAP - 1);
                let first = hidden[0].0.key.clone();
                let mut count: usize = hidden
                    .iter()
                    .map(|(c, _)| match c.kind {
                        Kind::Done { count } => count,
                        _ => 1,
                    })
                    .sum();
                let mut hidden: Vec<Node> = hidden.into_iter().flat_map(|(_, nodes)| nodes).collect();
                // Unfolded closed items past the cut go with the open ones.
                if closed_at.is_some_and(|at| at >= CAP - 1) {
                    count += closed.len();
                    hidden.extend(closed.iter().cloned());
                    closed_at = None;
                }
                list.push((
                    Card {
                        label: format!("{count} more in this level. Enter shows them"),
                        kind: Kind::More { count, first },
                        node: None,
                        column,
                        row: 0,
                        key: format!("more{column}"),
                    },
                    hidden,
                ));
            }
            if let Some(at) = closed_at {
                let cards: Vec<(Card, Vec<Node>)> = closed
                    .iter()
                    .map(|n| (node_card(&ix, centre, n, column, today), vec![n.clone()]))
                    .collect();
                list.splice(at..at, cards);
            }
        }
        for (row, (mut card, nodes)) in list.into_iter().enumerate() {
            card.row = row;
            card.column = column;
            for n in nodes {
                card_of.insert(n, cards.len());
            }
            cards.push(card);
        }
    }

    // Edges, between the cards the two ends went into.
    let shown: Vec<Node> = card_of.keys().cloned().collect();
    let mut edges: Vec<Edge> = Vec::new();
    for to in &shown {
        let Some(&t) = card_of.get(to) else { continue };
        let column = cards[t].column;
        // Upstream edges into nodes at or left of the centre, downstream out
        // of nodes at or right of it.
        let mut pairs: Vec<(Node, Node)> = Vec::new();
        if column <= 0 {
            pairs.extend(walk.up(to).into_iter().map(|from| (from, to.clone())));
        }
        if column >= 0 {
            pairs.extend(walk.down(to).into_iter().map(|next| (to.clone(), next)));
        }
        for (from, into) in pairs {
            let (Some(&f), Some(&i)) = (card_of.get(&from), card_of.get(&into)) else {
                continue;
            };
            if f == i || cards[f].column >= cards[i].column {
                continue;
            }
            let kind = if matches!(from, Node::Milestone(_)) || matches!(into, Node::Milestone(_)) {
                EdgeKind::Milestone
            } else if ix.closed(&from) {
                EdgeKind::Done
            } else {
                EdgeKind::Open
            };
            let edge = Edge { from: f, to: i, kind };
            if !edges.iter().any(|e| e.from == f && e.to == i) {
                edges.push(edge);
            }
        }
    }
    // An end card continues the cards that lead past it: an edge from each
    // card whose node goes on into what it holds, grey like a closed one.
    for (end, up) in [("further-up", true), ("further-down", false)] {
        let Some(e) = cards.iter().position(|c| c.key == end) else {
            continue;
        };
        for (node, &c) in &card_of {
            // Its own side of the graph only, and nothing a cycle put on
            // the other side.
            let side_ok = if up { cards[c].column <= 0 } else { cards[c].column >= 0 };
            let hidden = |n: &Node| !card_of.contains_key(n) && (up || !upstream.contains(n));
            if !side_ok || !walk.next(node, up).iter().any(hidden) {
                continue;
            }
            let (from, to) = if up { (e, c) } else { (c, e) };
            if !edges.iter().any(|x| x.from == from && x.to == to) {
                edges.push(Edge {
                    from,
                    to,
                    kind: EdgeKind::Done,
                });
            }
        }
    }
    edges.sort_by_key(|e| (e.from, e.to));

    let centre_index = cards.iter().position(|c| c.column == 0).unwrap_or(0);
    let mut headings = Vec::new();
    if let Node::Milestone(m) = centre {
        if let Kind::Milestone(card) = &mut cards[centre_index].kind {
            card.counts = Some(crate::queue::counts(snapshot, m));
        }
        headings = column_headings(&ix, &cards, m);
    }
    Graph {
        summary: summary(&walk, &ix),
        cards,
        edges,
        centre: centre_index,
        headings,
    }
}

/// Around milestone `m`: each column left of it reads "Due for m" when it
/// holds an item due for it (or the closed fold), else "Needed first · not
/// due for m", with neighbours that read the same merged; everything right
/// of it reads "Waits on m". End cards take no heading of their own.
fn column_headings(ix: &Index, cards: &[Card], m: &str) -> Vec<Heading> {
    let ends = |c: &Card| matches!(c.kind, Kind::Further { .. });
    let mut columns: Vec<i32> = cards
        .iter()
        .filter(|c| c.column < 0 && !ends(c))
        .map(|c| c.column)
        .collect();
    columns.sort();
    columns.dedup();
    let mut out: Vec<Heading> = Vec::new();
    for column in columns {
        let due = cards
            .iter()
            .filter(|c| c.column == column)
            .any(|c| match (&c.kind, &c.node) {
                (Kind::Done { .. }, _) => true,
                (_, Some(n)) => ix.item(n).is_some_and(|i| i.due.iter().any(|d| d == m)),
                _ => false,
            });
        let text = if due {
            format!("Due for {m}")
        } else {
            format!("Needed first · not due for {m}")
        };
        match out.last_mut() {
            Some(h) if h.text == text && h.to + 1 == column => h.to = column,
            _ => out.push(Heading {
                from: column,
                to: column,
                text,
            }),
        }
    }
    let right: Vec<i32> = cards.iter().filter(|c| c.column > 0).map(|c| c.column).collect();
    if let (Some(&from), Some(&to)) = (right.iter().min(), right.iter().max()) {
        out.push(Heading {
            from,
            to,
            text: format!("Waits on {m}"),
        });
    }
    out
}

fn summary(walk: &Walk, ix: &Index) -> String {
    let up = walk.up(walk.centre).len();
    let down = walk.down(walk.centre);
    let (milestones, items): (Vec<Node>, Vec<Node>) = down.into_iter().partition(|n| matches!(n, Node::Milestone(_)));
    let mut parts = vec![format!("↑ {up}"), format!("↓ {}", items.len())];
    for m in milestones {
        let reached = ix.milestones.get(m.id()).is_some_and(|m| m.reached.is_some());
        parts.push(format!("{} {}", if reached { "√" } else { "◆" }, m.id()));
    }
    parts.join(" · ")
}

impl Graph {
    pub fn columns(&self) -> (i32, i32) {
        let min = self.cards.iter().map(|c| c.column).min().unwrap_or(0);
        let max = self.cards.iter().map(|c| c.column).max().unwrap_or(0);
        (min, max)
    }

    fn column_len(&self, column: i32) -> usize {
        self.cards.iter().filter(|c| c.column == column).count()
    }

    /// The tallest column's height, which the centre card spans.
    pub fn height(&self) -> f32 {
        let (min, max) = self.columns();
        let rows = (min..=max)
            .filter(|&c| c != 0)
            .map(|c| self.column_len(c))
            .max()
            .unwrap_or(0)
            .max(1);
        // A milestone at the centre has its counts to show.
        let least = if matches!(self.cards.get(self.centre).map(|c| &c.kind), Some(Kind::Milestone(_))) {
            3
        } else {
            1
        };
        let rows = rows.max(least);
        rows as f32 * CARD_H + (rows - 1) as f32 * GAP
    }

    /// Where a card sits, as its top-left corner and size, with the centre
    /// card's left edge at x = 0 and the graph's top at y = 0. Each column is
    /// centred on the centre card.
    pub fn rect(&self, index: usize) -> ([f32; 2], [f32; 2]) {
        let card = &self.cards[index];
        let height = self.height();
        if card.column == 0 {
            return ([0.0, 0.0], [CARD_W, height]);
        }
        let n = self.column_len(card.column) as f32;
        let column_height = n * CARD_H + (n - 1.0) * GAP;
        let top = (height - column_height) / 2.0 + card.row as f32 * (CARD_H + GAP);
        ([card.column as f32 * PITCH, top], [CARD_W, CARD_H])
    }

    #[cfg(test)]
    pub fn position(&self, key: &str) -> Option<usize> {
        self.cards.iter().position(|c| c.key == key)
    }

    /// The card an arrow key moves to from `from`: ↑ ↓ within the column,
    /// ← → to the nearest card in the next column that has any (the middle
    /// one, coming from the centre). None at an edge.
    pub fn step(&self, from: usize, dir: Dir) -> Option<usize> {
        let card = &self.cards[from];
        match dir {
            Dir::Up | Dir::Down => {
                let row = if dir == Dir::Up {
                    card.row.checked_sub(1)?
                } else {
                    card.row + 1
                };
                self.cards.iter().position(|c| c.column == card.column && c.row == row)
            }
            Dir::Left | Dir::Right => {
                let (min, max) = self.columns();
                let step = if dir == Dir::Left { -1 } else { 1 };
                let mut column = card.column + step;
                while (min..=max).contains(&column) {
                    let ys: Vec<(usize, f32)> = self
                        .cards
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.column == column)
                        .map(|(i, _)| (i, self.rect(i).0[1]))
                        .collect();
                    if !ys.is_empty() {
                        if card.column == 0 {
                            return Some(ys[(ys.len() - 1) / 2].0);
                        }
                        let y = self.rect(from).0[1];
                        return ys
                            .into_iter()
                            .min_by(|a, b| (a.1 - y).abs().total_cmp(&(b.1 - y).abs()))
                            .map(|(i, _)| i);
                    }
                    column += step;
                }
                None
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::queue::tests::{closed, open, today};
    use crate::snapshot::State as ItemState;

    pub fn milestone(id: &str, date: &str, reached: bool, due: &[&str], waiting: &[&str]) -> Milestone {
        Milestone {
            id: id.into(),
            title: id.to_uppercase(),
            date: date.into(),
            reached: reached.then(|| "2026-11-01".into()),
            due: due.iter().map(|s| s.to_string()).collect(),
            waiting: waiting.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// A snapshot with `dependents` and `due` filled in from `depends_on`
    /// and the milestones, as the CLI's export does.
    pub fn snap(mut items: Vec<Item>, mut archived: Vec<Item>, milestones: Vec<Milestone>) -> Snapshot {
        let edges: Vec<(String, String)> = items
            .iter()
            .chain(&archived)
            .flat_map(|i| i.depends_on.iter().map(|d| (d.clone(), i.id.clone())))
            .collect();
        for item in items.iter_mut().chain(archived.iter_mut()) {
            item.dependents = edges
                .iter()
                .filter(|(d, _)| d == &item.id)
                .map(|(_, x)| x.clone())
                .collect();
            item.due = milestones
                .iter()
                .filter(|m| m.due.contains(&item.id))
                .map(|m| m.id.clone())
                .collect();
        }
        Snapshot {
            schema: 1,
            ok: true,
            items,
            archived,
            milestones,
            ..Snapshot::default()
        }
    }

    fn item(id: &str, deps: &[&str]) -> Item {
        open(id, "now", 1, deps)
    }

    fn at(g: &Graph, column: i32) -> Vec<String> {
        g.cards
            .iter()
            .filter(|c| c.column == column)
            .map(|c| c.key.clone())
            .collect()
    }

    fn graph(s: &Snapshot, centre: &str, opts: &Opts) -> Graph {
        build(s, &Node::Item(centre.into()), opts, today())
    }

    #[test]
    fn one_level_each_way_with_the_centre_in_column_zero() {
        let s = snap(
            vec![item("a", &[]), item("b", &["a"]), item("c", &["b"])],
            vec![],
            vec![],
        );
        let g = graph(&s, "b", &Opts::default());
        assert_eq!(at(&g, -1), ["i:a"]);
        assert_eq!(at(&g, 0), ["i:b"]);
        assert_eq!(at(&g, 1), ["i:c"]);
        assert_eq!(g.cards[g.centre].key, "i:b");
        assert_eq!(g.edges.len(), 2);
        assert!(g.edges.iter().all(|e| g.cards[e.from].column < g.cards[e.to].column));
    }

    #[test]
    fn a_node_reached_by_two_paths_sits_at_its_longest_path_level() {
        // d depends on a directly and through b: a sits left of b.
        let s = snap(
            vec![item("a", &[]), item("b", &["a"]), item("d", &["a", "b"])],
            vec![],
            vec![],
        );
        let g = graph(&s, "d", &Opts::default());
        assert_eq!(at(&g, -1), ["i:b"]);
        assert_eq!(at(&g, -2), ["i:a"]);
        assert!(g.edges.iter().all(|e| g.cards[e.from].column < g.cards[e.to].column));
        assert_eq!(g.edges.len(), 3, "a→b, a→d, b→d");
    }

    #[test]
    fn the_ends_count_what_is_cut_off_once_each() {
        // e waits on c and d, which both wait on b, which waits on a and v1.
        let s = snap(
            vec![
                item("a", &[]),
                item("b", &["a", "v1"]),
                item("c", &["b"]),
                item("d", &["b"]),
                item("e", &["c", "d"]),
            ],
            vec![],
            vec![milestone("v1", "2099-01-01", false, &[], &["b"])],
        );
        let g = graph(&s, "e", &Opts::default());
        let further = g.cards.iter().find(|c| c.key == "further-up").unwrap();
        assert_eq!(
            further.kind,
            Kind::Further {
                up: true,
                levels: 2,
                detail: "2 open, 1 ◇".into()
            }
        );
        assert_eq!(further.column, -2);
        assert_eq!(
            further.label,
            "2 more levels up: 2 open, 1 milestone. Enter shows them; Back returns"
        );

        let g = graph(
            &s,
            "e",
            &Opts {
                up: 2,
                ..Opts::default()
            },
        );
        assert_eq!(at(&g, -2), ["i:b"]);
        let further = g.cards.iter().find(|c| c.key == "further-up").unwrap();
        assert_eq!(
            further.kind,
            Kind::Further {
                up: true,
                levels: 1,
                detail: "1 open, 1 ◇".into()
            }
        );

        let g = graph(
            &s,
            "e",
            &Opts {
                up: 5,
                ..Opts::default()
            },
        );
        assert!(g.position("further-up").is_none());
        assert!(at(&g, -4).is_empty(), "nothing past the last level");
        let all = graph(
            &s,
            "e",
            &Opts {
                up: ALL,
                ..Opts::default()
            },
        );
        assert_eq!(all.columns(), g.columns(), "all is every level");
        assert_eq!(depth(&s, &Node::Item("e".into()), true, &Opts::default()), 3);
    }

    #[test]
    fn a_column_shows_three_cards_then_more() {
        let s = snap(
            vec![
                item("a", &[]),
                item("b", &[]),
                item("c", &[]),
                item("d", &[]),
                item("e", &[]),
                item("x", &["a", "b", "c", "d", "e"]),
            ],
            vec![],
            vec![],
        );
        let g = graph(&s, "x", &Opts::default());
        assert_eq!(at(&g, -1), ["i:a", "i:b", "more-1"]);
        let more = &g.cards[g.position("more-1").unwrap()];
        assert_eq!(
            more.kind,
            Kind::More {
                count: 3,
                first: "i:c".into()
            }
        );
        assert_eq!(
            g.edges.iter().filter(|e| e.to == g.centre).count(),
            3,
            "one edge from more"
        );

        let full = Opts {
            full: BTreeSet::from([-1]),
            ..Opts::default()
        };
        let g = graph(&s, "x", &full);
        assert_eq!(
            at(&g, -1),
            ["i:a", "i:b", "i:c", "i:d", "i:e"],
            "every card, and no card to fold them: Back does"
        );
    }

    #[test]
    fn milestones_are_end_points() {
        let s = snap(
            vec![item("a", &[]), item("b", &["v1"]), item("c", &["b"])],
            vec![],
            vec![milestone("v1", "2099-01-01", false, &["a"], &["b"])],
        );
        let g = graph(
            &s,
            "c",
            &Opts {
                up: 3,
                ..Opts::default()
            },
        );
        assert_eq!(at(&g, -2), ["m:v1"]);
        assert!(g.position("i:a").is_none(), "v1 doesn't pull in what is due for it");
        assert_eq!(g.edges.iter().filter(|e| e.kind == EdgeKind::Milestone).count(), 1);

        // Downstream, what an item is due for is a milestone card too.
        let g = graph(&s, "a", &Opts::default());
        assert_eq!(at(&g, 1), ["m:v1"]);
        assert_eq!(g.summary, "↑ 0 · ↓ 0 · ◆ v1");
    }

    #[test]
    fn closed_upstream_items_fold_into_one_card() {
        let s = snap(
            vec![item("x", &["old", "older", "a"]), item("a", &[])],
            vec![
                closed("old", "shipped", &[], &[]),
                closed("older", "declined", &["oldest"], &[]),
                closed("oldest", "shipped", &[], &[]),
            ],
            vec![],
        );
        let g = graph(&s, "x", &Opts::default());
        assert_eq!(at(&g, -1), ["i:a", "done-1"]);
        assert_eq!(g.cards[g.position("done-1").unwrap()].kind, Kind::Done { count: 2 });
        assert!(g.position("further-up").is_none(), "closed items aren't expanded past");
        assert!(
            g.edges
                .iter()
                .any(|e| g.cards[e.from].key == "done-1" && e.kind == EdgeKind::Done)
        );

        let g = graph(
            &s,
            "x",
            &Opts {
                done_unfolded: true,
                ..Opts::default()
            },
        );
        assert_eq!(
            at(&g, -1),
            ["i:a", "i:old", "i:older"],
            "unfolded, they show in the fold card's place, all of them"
        );
        let older = &g.cards[g.position("i:older").unwrap()];
        assert!(matches!(&older.kind, Kind::Item { declined: true, outcome: Some(o), .. } if o == "declined"));

        // The open cards alone go past the cap: they fold, the fold card
        // with them, and opening the column shows the closed ones too.
        let s = snap(
            vec![
                item("x", &["old", "older", "a", "b", "c", "d"]),
                item("a", &[]),
                item("b", &[]),
                item("c", &[]),
                item("d", &[]),
            ],
            vec![
                closed("old", "shipped", &[], &[]),
                closed("older", "declined", &[], &[]),
            ],
            vec![],
        );
        let unfolded = Opts {
            done_unfolded: true,
            ..Opts::default()
        };
        let g = graph(&s, "x", &unfolded);
        assert_eq!(at(&g, -1), ["i:a", "i:b", "more-1"]);
        assert!(
            matches!(g.cards[g.position("more-1").unwrap()].kind, Kind::More { count: 4, .. }),
            "c, d and the two closed ones"
        );
        let full = Opts {
            full: BTreeSet::from([-1]),
            ..unfolded
        };
        let g = graph(&s, "x", &full);
        assert_eq!(at(&g, -1), ["i:a", "i:b", "i:c", "i:d", "i:old", "i:older"]);
    }

    #[test]
    fn an_opened_fold_walks_on_one_column_at_a_time() {
        // x waits on old (closed), which waits on older (closed), which
        // waits on oldest (closed) and on a (open).
        let s = snap(
            vec![item("x", &["old"]), item("a", &[])],
            vec![
                closed("old", "shipped", &["older"], &[]),
                closed("older", "shipped", &["oldest", "a"], &[]),
                closed("oldest", "shipped", &[], &[]),
            ],
            vec![],
        );
        let all = Opts {
            up: ALL,
            ..Opts::default()
        };
        let g = graph(&s, "x", &all);
        assert_eq!(at(&g, -1), ["done-1"]);
        assert!(at(&g, -2).is_empty(), "nothing past a folded card");

        let one = Opts {
            done_open: BTreeSet::from([-1]),
            ..all.clone()
        };
        let g = graph(&s, "x", &one);
        assert_eq!(at(&g, -1), ["i:old"]);
        assert_eq!(at(&g, -2), ["done-2"], "what it waited on, folded in turn");
        assert!(at(&g, -3).is_empty());

        let two = Opts {
            done_open: BTreeSet::from([-1, -2]),
            ..all.clone()
        };
        let g = graph(&s, "x", &two);
        assert_eq!(at(&g, -2), ["i:older"]);
        assert_eq!(at(&g, -3), ["i:a", "done-3"]);
        assert!(g.edges.iter().all(|e| g.cards[e.from].column < g.cards[e.to].column));

        // At one level, the opened fold still shows the next column, with
        // its edge, and no end card.
        let g = graph(
            &s,
            "x",
            &Opts {
                done_open: BTreeSet::from([-1]),
                ..Opts::default()
            },
        );
        assert_eq!(at(&g, -1), ["i:old"]);
        assert_eq!(at(&g, -2), ["done-2"]);
        assert!(g.position("further-up").is_none());
        let (old, fold) = (g.position("i:old").unwrap(), g.position("done-2").unwrap());
        assert!(g.edges.iter().any(|e| e.from == fold && e.to == old), "the arrow");
        let g = graph(
            &s,
            "x",
            &Opts {
                done_open: BTreeSet::from([-1, -2]),
                ..Opts::default()
            },
        );
        assert_eq!(at(&g, -3), ["i:a", "done-3"], "and so on, a column per fold");
    }

    #[test]
    fn an_end_card_is_joined_to_the_cards_that_lead_past_it() {
        // x ← y ← z down; a ← b ← x up; y has three siblings past the cap.
        let s = snap(
            vec![
                item("a", &[]),
                item("b", &["a"]),
                item("x", &["b"]),
                item("y", &["x"]),
                item("z", &["y"]),
                item("p", &["x"]),
                item("q", &["x"]),
                item("r", &["x"]),
            ],
            vec![],
            vec![],
        );
        let g = graph(&s, "x", &Opts::default());
        let ix = |k: &str| g.position(k).unwrap();
        let joined = |from: usize, to: usize| g.edges.iter().any(|e| e.from == from && e.to == to);
        assert!(joined(ix("further-up"), ix("i:b")), "b waits on what is past it");
        // y sorts after p and q? Whichever card holds y leads on.
        let y_card = if g.position("i:y").is_some() {
            ix("i:y")
        } else {
            ix("more1")
        };
        assert!(joined(y_card, ix("further-down")));
        assert!(
            !joined(ix("i:p"), ix("further-down")),
            "p leads nowhere further, so no edge from it"
        );
        assert!(g.edges.iter().all(|e| g.cards[e.from].column < g.cards[e.to].column));
    }

    #[test]
    fn needed_first_is_what_the_centres_milestones_need_that_isnt_due() {
        let s = snap(
            vec![item("a", &[]), item("b", &[]), item("x", &["a", "b"])],
            vec![],
            vec![milestone("v1", "2099-01-01", false, &["x", "a"], &[])],
        );
        let g = graph(&s, "x", &Opts::default());
        let needed = |key: &str| {
            matches!(
                g.cards[g.position(key).unwrap()].kind,
                Kind::Item { needed_first: true, .. }
            )
        };
        assert!(!needed("i:a"), "due for v1 too");
        assert!(needed("i:b"));
        assert!(g.cards[g.position("i:b").unwrap()].label.ends_with("needed first"));

        // Without a milestone, nothing is needed first.
        let g = graph(&s, "b", &Opts::default());
        assert!(
            g.cards
                .iter()
                .all(|c| !matches!(c.kind, Kind::Item { needed_first: true, .. }))
        );
    }

    #[test]
    fn later_items_keep_their_glyph() {
        let mut later = open("l", "later", 1, &[]);
        later.state = Some(ItemState::Later);
        let s = snap(vec![later, item("x", &["l"])], vec![], vec![]);
        let g = graph(&s, "x", &Opts::default());
        assert!(matches!(
            g.cards[g.position("i:l").unwrap()].kind,
            Kind::Item {
                glyph: Glyph::Later,
                ..
            }
        ));
    }

    #[test]
    fn a_milestone_centre_draws_its_path() {
        // v1: a and b due; b waits on c (open, not due: needed first) and on
        // done (closed, not due: left out); w waits on v1.
        let s = snap(
            vec![
                item("a", &[]),
                item("b", &["c", "done"]),
                item("c", &[]),
                item("w", &["v1"]),
            ],
            vec![
                closed("shipped-due", "shipped", &[], &[]),
                closed("done", "shipped", &[], &[]),
            ],
            vec![milestone("v1", "2026-11-01", false, &["a", "b", "shipped-due"], &["w"])],
        );
        let centre = Node::Milestone("v1".into());
        let all = Opts {
            up: usize::MAX,
            ..Opts::default()
        };
        let g = build(&s, &centre, &all, today());
        assert_eq!(at(&g, 0), ["m:v1"]);
        assert_eq!(at(&g, -1), ["i:a", "i:b"]);
        assert_eq!(at(&g, -2), ["i:c", "done-2"], "the closed fold, leftmost");
        assert!(matches!(
            g.cards[g.position("i:c").unwrap()].kind,
            Kind::Item { needed_first: true, .. }
        ));
        assert_eq!(
            g.cards[g.position("done-2").unwrap()].label,
            "1 closed. Enter shows them; Back folds them"
        );
        assert_eq!(at(&g, 1), ["i:w"]);
        assert!(g.position("i:done").is_none());
        assert!(matches!(&g.cards[g.centre].kind, Kind::Milestone(m) if m.late == Some(26)));
    }

    #[test]
    fn a_node_with_no_edges_is_the_centre_alone() {
        let s = snap(vec![item("a", &[])], vec![], vec![]);
        let g = graph(&s, "a", &Opts::default());
        assert_eq!(g.cards.len(), 1);
        assert_eq!(g.summary, "↑ 0 · ↓ 0");
        assert_eq!(g.height(), CARD_H);
        assert_eq!(g.step(0, Dir::Left), None);
    }

    #[test]
    fn the_centre_spans_the_tallest_column_and_others_centre_on_it() {
        let s = snap(
            vec![
                item("a", &[]),
                item("b", &[]),
                item("x", &["a", "b"]),
                item("y", &["x"]),
            ],
            vec![],
            vec![],
        );
        let g = graph(&s, "x", &Opts::default());
        assert_eq!(g.height(), 2.0 * CARD_H + GAP);
        assert_eq!(g.rect(g.centre), ([0.0, 0.0], [CARD_W, g.height()]));
        let y = g.position("i:y").unwrap();
        assert_eq!(g.rect(y).0, [PITCH, (g.height() - CARD_H) / 2.0]);
        assert_eq!(g.rect(g.position("i:a").unwrap()).0, [-PITCH, 0.0]);
    }

    #[test]
    fn arrows_move_within_a_column_and_to_the_nearest_card_beside_it() {
        let s = snap(
            vec![
                item("a", &[]),
                item("b", &[]),
                item("c", &[]),
                item("x", &["a", "b", "c"]),
                item("y", &["x"]),
            ],
            vec![],
            vec![],
        );
        let g = graph(&s, "x", &Opts::default());
        let [a, b, c, y] = ["i:a", "i:b", "i:c", "i:y"].map(|k| g.position(k).unwrap());
        assert_eq!(g.step(g.centre, Dir::Left), Some(b), "the middle one, from the centre");
        assert_eq!(g.step(g.centre, Dir::Right), Some(y));
        assert_eq!(g.step(a, Dir::Down), Some(b));
        assert_eq!(g.step(a, Dir::Up), None);
        assert_eq!(g.step(c, Dir::Down), None);
        assert_eq!(g.step(c, Dir::Right), Some(g.centre));
        assert_eq!(g.step(y, Dir::Left), Some(g.centre));
        assert_eq!(g.step(y, Dir::Right), None);
    }

    #[test]
    fn reading_order_is_column_by_column() {
        let s = snap(
            vec![
                item("a", &[]),
                item("b", &[]),
                item("x", &["a", "b"]),
                item("y", &["x"]),
            ],
            vec![],
            vec![],
        );
        let g = graph(&s, "x", &Opts::default());
        let order: Vec<(i32, usize)> = g.cards.iter().map(|c| (c.column, c.row)).collect();
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(order, sorted);
        assert_eq!(
            g.cards.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(),
            [
                "ready, a, A",
                "ready, b, B",
                "waiting, x, X, the centre",
                "waiting, y, Y"
            ]
        );
    }

    #[test]
    fn around_a_milestone_every_closed_due_item_folds_into_one_card() {
        // v1: a and old due; a waits on older, also due and closed. Open
        // all the way, older would sit a level further out than old.
        let s = snap(
            vec![item("a", &["older"]), item("b", &["a"])],
            vec![
                closed("old", "shipped", &[], &[]),
                closed("older", "declined", &[], &[]),
            ],
            vec![milestone("v1", "2099-01-01", false, &["a", "b", "old", "older"], &[])],
        );
        let centre = Node::Milestone("v1".into());
        let up = depth(&s, &centre, true, &Opts::default());
        assert_eq!(up, 3, "b ← a ← older");
        let g = build(&s, &centre, &Opts { up, ..Opts::default() }, today());
        let folds: Vec<&Card> = g.cards.iter().filter(|c| c.key.starts_with("done")).collect();
        assert_eq!(folds.len(), 1);
        assert_eq!(folds[0].kind, Kind::Done { count: 2 });
        assert_eq!(folds[0].column, -3, "the leftmost column of items");
        assert!(g.edges.iter().all(|e| g.cards[e.from].column < g.cards[e.to].column));
        assert!(g.position("further-up").is_none());
    }

    #[test]
    fn around_a_milestone_the_columns_get_headings_from_what_they_hold() {
        // v1: a and b due, b waits on a (so a sits further left, still due)
        // and on n (not due: needed first); w waits on v1.
        let s = snap(
            vec![item("n", &[]), item("a", &["n"]), item("b", &["a"]), item("w", &["v1"])],
            vec![],
            vec![milestone("v1", "2099-01-01", false, &["a", "b"], &["w"])],
        );
        let centre = Node::Milestone("v1".into());
        let up = depth(&s, &centre, true, &Opts::default());
        let g = build(&s, &centre, &Opts { up, ..Opts::default() }, today());
        let headings: Vec<(i32, i32, &str)> = g.headings.iter().map(|h| (h.from, h.to, h.text.as_str())).collect();
        assert_eq!(
            headings,
            [
                (-3, -3, "Needed first · not due for v1"),
                (-2, -1, "Due for v1"),
                (1, 1, "Waits on v1"),
            ]
        );
        assert!(matches!(&g.cards[g.centre].kind, Kind::Milestone(m) if m.counts.is_some()));
        assert_eq!(
            g.height(),
            3.0 * CARD_H + 2.0 * GAP,
            "a milestone centre is three rows tall"
        );
        assert!(
            graph(&s, "b", &Opts::default()).headings.is_empty(),
            "no headings around an item"
        );
    }

    /// The real CLI: every item and milestone of the linked and queue-states
    /// fixtures draws a graph whose edges run left to right, at one level and
    /// at every level.
    #[test]
    #[ignore = "needs ROADMAP_CLI; run with -- --include-ignored"]
    fn the_real_cli_exports_draw_every_node() {
        let gui = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let cli = crate::cli::real_cli();
        for dir in [
            gui.join("tests/fixtures/linked/roadmap"),
            gui.join("tests/fixtures/queue-states/roadmap"),
        ] {
            let s = crate::cli::export(&cli, &dir, crate::cli::TIMEOUT).unwrap();
            let nodes = s
                .items
                .iter()
                .chain(&s.archived)
                .map(|i| Node::Item(i.id.clone()))
                .chain(s.milestones.iter().map(|m| Node::Milestone(m.id.clone())));
            for node in nodes {
                for opts in [
                    Opts::default(),
                    Opts {
                        up: usize::MAX,
                        down: usize::MAX,
                        done_unfolded: true,
                        ..Opts::default()
                    },
                ] {
                    let g = build(&s, &node, &opts, today());
                    assert_eq!(g.cards[g.centre].node.as_ref(), Some(&node));
                    for e in &g.edges {
                        assert!(g.cards[e.from].column < g.cards[e.to].column, "{node:?}: {e:?}");
                    }
                }
            }
        }

        // The linked fixture: two closed items are due for public-beta, one of
        // them needed by the open timeline, and they fold into one card.
        let s = crate::cli::export(&cli, &gui.join("tests/fixtures/linked/roadmap"), crate::cli::TIMEOUT).unwrap();
        let centre = Node::Milestone("public-beta".into());
        let up = depth(&s, &centre, true, &Opts::default());
        let g = build(&s, &centre, &Opts { up, ..Opts::default() }, today());
        let folds: Vec<(usize, i32)> = g
            .cards
            .iter()
            .filter_map(|c| match c.kind {
                Kind::Done { count } => Some((count, c.column)),
                _ => None,
            })
            .collect();
        assert_eq!(folds, [(2, g.columns().0)], "one closed fold, leftmost");
        // albums waits on the open timeline, and is due for public-beta.
        let g = build(&s, &Node::Item("albums".into()), &Opts::default(), today());
        assert!(g.position("i:timeline").is_some());
        assert!(g.position("m:public-beta").is_some());
        // share-album's dependencies go five levels up, from open into archived.
        let opts = Opts {
            up: usize::MAX,
            done_unfolded: true,
            ..Opts::default()
        };
        let g = build(&s, &Node::Item("share-album".into()), &opts, today());
        assert_eq!(g.columns().0, -5);
        assert!(g.position("i:store-photos").is_some());
    }
}
