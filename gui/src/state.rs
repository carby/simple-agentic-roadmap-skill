//! What the GUI shows, as a pure state machine with no egui and no I/O:
//! `update` takes a message and returns the effects to carry out. The views
//! that come after the frame add `View` variants and history here.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;

use jiff::civil::Date;

use crate::check::CheckProblem;
use crate::cli::Problem;
use crate::edit::{Done, Write};
use crate::graph::{self, Graph, Node, Opts};
use crate::milestones::{self, MilestonePage};
use crate::page::{self, ItemPage};
use crate::queue::{self, FOLD, Options, Queue, Reveal, RowKind};
use crate::snapshot::Snapshot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Load {
    Idle,
    Running { generation: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    /// The Queue tab (Ctrl+1).
    Queue,
    /// The Milestones tab (Ctrl+2).
    Milestones,
    /// An item's page.
    Item(String),
    /// A milestone's page.
    Milestone(String),
}

impl View {
    /// The two overviews, as opposed to a page.
    pub fn is_overview(&self) -> bool {
        matches!(self, View::Queue | View::Milestones)
    }
}

/// One step of the history: a view, and how it was left.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Never reused, so the drawing can keep a scroll position per entry.
    pub id: u64,
    pub view: View,
    /// The graph's levels and folds, as they were opened on this page.
    pub graph: Opts,
    /// The queue's selection, on a queue entry.
    pub selected: Option<String>,
    /// The Milestones tab's selection, on a tab entry.
    pub milestone: Option<String>,
    /// The graph opened past its page's default: a copy of the entry
    /// before it with other depths, so Back returns to the default.
    pub expanded: bool,
}

/// A move of the selection through the queue's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    By(i64),
    Home,
    End,
}

/// An edit whose command is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Running {
    pub seq: u64,
    pub write: Write,
}

/// An edit that didn't happen: refused, or the CLI didn't answer usefully.
#[derive(Debug, Clone, PartialEq)]
pub struct Failed {
    pub write: Write,
    /// The exit status, when the CLI ran.
    pub status: Option<i32>,
    pub problem: Problem,
}

/// What the status bar says about the last edit, until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub text: String,
    pub refused: bool,
}

/// A dry run's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Probe {
    Running,
    Allowed(Done),
    Refused(Problem),
}

#[derive(Debug)]
pub struct State {
    /// The roadmap being shown; None means "no roadmap here".
    pub roadmap: Option<PathBuf>,
    /// Kept until a new one parses, so a reload never blanks the window.
    pub snapshot: Option<Snapshot>,
    /// When `snapshot` was loaded, as the status bar shows it.
    pub loaded_at: Option<String>,
    pub load: Load,
    generation: u64,
    /// The last load's failure, shown over the kept snapshot.
    pub problem: Option<Problem>,
    /// A folder someone tried to open that holds no roadmap.
    pub not_a_roadmap: Option<PathBuf>,
    /// The files changed on disk since the last load started.
    pub changed: bool,
    pub view: View,
    /// A row key (an item id, `§<section>` or the fold), so a selection
    /// survives a reload.
    pub selected: Option<String>,
    pub options: Options,
    /// Whether the find field is open; `options.find` holds its text.
    pub finding: bool,
    /// The milestone selected on the Milestones tab.
    pub milestone_selected: Option<String>,
    /// Whether the milestone picker F opens is showing.
    pub picking: bool,
    /// Item paths, relative to the roadmap, changed since the last load
    /// started.
    pub changed_files: BTreeSet<String>,
    /// Today, for "late" and "changed N d ago"; the app sets it.
    pub today: Date,
    /// How the graph on this page is opened up.
    pub graph: Opts,
    /// One history for every page; `history[at]` is the one showing, and
    /// `view`, `graph` and (on the queue) `selected` are its live values.
    pub history: Vec<Entry>,
    pub at: usize,
    next_entry: u64,
    /// The item page shows its frontmatter as written.
    pub raw_frontmatter: bool,
    /// G: the graph drawn as one line. Kept from page to page.
    pub graph_collapsed: bool,
    /// The edit running, if any; there is never more than one.
    pub edit: Option<Running>,
    next_edit: u64,
    /// The last edit, when it didn't happen; the refusal dialog shows it.
    pub failed: Option<Failed>,
    pub notice: Option<Notice>,
    /// F5 pressed during an edit: reload once it returns.
    pub reload_pending: bool,
    /// Files the last edit wrote, relative to the roadmap: changes to them
    /// aren't "changed on disk". Cleared by the first load issued after it.
    own_writes: BTreeSet<String>,
    own_until: u64,
    /// Changes seen while an edit runs, sorted out once it returns.
    held_changes: Vec<String>,
    /// The item to select once the next load lands (a split's new item).
    select_after_load: Option<String>,
    /// Dry runs, by `Write::key`; dropped when the snapshot or the dialog
    /// changes.
    pub probes: BTreeMap<String, Probe>,
    probe_queue: VecDeque<Write>,
    probes_running: usize,
    probe_epoch: u64,
    /// The last `check --json` answer: its problems, or why it didn't run.
    /// Kept while the next one runs, like the snapshot.
    pub check: Option<Result<Vec<CheckProblem>, Problem>>,
    /// A check is running; the last answer is greyed meanwhile.
    pub checking: bool,
    check_generation: u64,
}

/// How many dry runs may run at once: node's start-up is slow, worst on
/// Windows, and the person's own edit mustn't queue behind them.
pub const PROBES_AT_ONCE: usize = 3;

#[derive(Debug)]
pub enum Msg {
    Reload,
    LoadDone {
        generation: u64,
        result: Result<Snapshot, Problem>,
        at: String,
    },
    /// Relevant files changed: their paths relative to the roadmap, where
    /// they are inside it.
    FileChanged(Vec<String>),
    /// The person asked to open `requested`; `found` is its roadmap, if any.
    Open {
        requested: PathBuf,
        found: Option<PathBuf>,
    },
    Select(Option<String>),
    /// Ctrl+1: the Queue tab, the only view until gui-milestones.
    Show(View),
    Move(Step),
    /// Collapse or expand a section, or fold or unfold the archived items.
    Toggle(String),
    /// ← and →: collapse (true) or expand the selection's section.
    Collapse(bool),
    ToggleArchived,
    /// F: filter to the selection's earliest unreached milestone, or open
    /// the picker.
    FilterSelected,
    Filter(Option<String>),
    /// Open find (Some) with its text, or close it (None).
    Find(Option<String>),
    FindNext,
    /// Esc: on the queue, close find, then the picker, then clear the
    /// filter. On a page, close the raw view, then go back.
    Escape,
    /// Open a node's page: Enter on a queue row, a graph card, a link, or a
    /// line of Still to land. It pushes a history entry.
    Visit(Node),
    /// Alt+← and Alt+→.
    Back,
    Forward,
    /// Jump to a history entry from the breadcrumb, dropping the forward
    /// history.
    Crumb(usize),
    /// Ctrl+↓ and Ctrl+↑: the next or previous item in the queue, in place
    /// of this page.
    Step(i32),
    /// L: show this page's item in the queue.
    ShowInQueue,
    /// The frontmatter as written, or as rows.
    ToggleRaw,
    /// A move of the Milestones tab's selection.
    MoveMilestone(Step),
    /// A click or Tab onto a milestone on the tab.
    SelectMilestone(String),
    /// F on the tab: the queue, filtered to that milestone.
    FilterTo(String),
    /// Add (+1) or take away (-1) a level on each side: a history step
    /// away from the page's default, or back to it.
    Levels {
        up: i32,
        down: i32,
    },
    /// Show a column's closed upstream items, or fold them: the same
    /// history step as a change of levels.
    ToggleDone(i32),
    /// An end card: every level on that side.
    ShowAll {
        up: bool,
    },
    /// "+n more": every card in a column, past the cap, in the same history
    /// step as a change of levels.
    ShowColumn(i32),
    /// G: collapse the graph to one line, or expand it.
    CollapseGraph,
    /// Run an edit. Ignored while another runs.
    Run(Write),
    WriteDone {
        seq: u64,
        status: Option<i32>,
        result: Result<Done, Problem>,
    },
    /// OK or Esc on the refusal dialog.
    DismissFailed,
    /// Dry-run these, in this order, skipping ones already answered. It
    /// replaces any that are queued but not started.
    Probe(Vec<Write>),
    ProbeDone {
        epoch: u64,
        key: String,
        result: Result<Done, Problem>,
    },
    /// A dialog closed: forget its dry runs.
    EndProbes,
    CheckDone {
        generation: u64,
        result: Result<Vec<CheckProblem>, Problem>,
    },
}

/// What `update` asks the app to do. The only commands it runs are
/// `export`, `check` and the write commands `edit` builds: the GUI never runs
/// `init`, never writes a file itself, and never runs git.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Run `export` for `dir`, and answer with `LoadDone { generation }`.
    Export { generation: u64, dir: PathBuf },
    /// Watch `dir`, replacing any earlier watch.
    Watch(PathBuf),
    /// Run an edit, and answer with `WriteDone { seq }`.
    Write { seq: u64, dir: PathBuf, write: Write },
    /// Run an edit with `--dry-run`, and answer with `ProbeDone`.
    Probe { epoch: u64, dir: PathBuf, write: Write },
    /// Run `check --json` beside the export of the same generation, and
    /// answer with `CheckDone`.
    Check { generation: u64, dir: PathBuf },
}

impl State {
    /// The state at launch, and the effects to start with.
    pub fn new(roadmap: Option<PathBuf>) -> (State, Vec<Effect>) {
        let mut state = State {
            roadmap: None,
            snapshot: None,
            loaded_at: None,
            load: Load::Idle,
            generation: 0,
            problem: None,
            not_a_roadmap: None,
            changed: false,
            view: View::Queue,
            selected: None,
            options: Options::default(),
            finding: false,
            picking: false,
            milestone_selected: None,
            changed_files: BTreeSet::new(),
            today: Date::constant(2026, 1, 1),
            graph: Opts::default(),
            graph_collapsed: false,
            history: vec![Entry {
                id: 0,
                view: View::Queue,
                graph: Opts::default(),
                selected: None,
                milestone: None,
                expanded: false,
            }],
            at: 0,
            next_entry: 1,
            raw_frontmatter: false,
            edit: None,
            next_edit: 0,
            failed: None,
            notice: None,
            reload_pending: false,
            own_writes: BTreeSet::new(),
            own_until: 0,
            held_changes: Vec::new(),
            select_after_load: None,
            probes: BTreeMap::new(),
            probe_queue: VecDeque::new(),
            probes_running: 0,
            probe_epoch: 0,
            check: None,
            checking: false,
            check_generation: 0,
        };
        let effects = match roadmap {
            Some(dir) => state.open(dir),
            None => vec![],
        };
        (state, effects)
    }

    pub fn update(&mut self, msg: Msg) -> Vec<Effect> {
        let before = self.queue();
        let effects = self.apply(msg, &before);
        self.keep_selection(&before);
        self.keep_milestone_selection();
        effects
    }

    fn apply(&mut self, msg: Msg, before: &Queue) -> Vec<Effect> {
        match msg {
            Msg::Reload if self.edit.is_some() => {
                // A load now could read files the CLI has half written.
                self.reload_pending = true;
                vec![]
            }
            Msg::Reload => self.reload(),
            Msg::LoadDone { generation, result, at } => {
                if self.load != (Load::Running { generation }) {
                    return vec![]; // stale: a later load superseded it
                }
                self.load = Load::Idle;
                if generation >= self.own_until {
                    self.own_writes.clear();
                }
                match result {
                    Ok(snapshot) => {
                        if crate::edit::too_old(&snapshot.version) {
                            // Asked before the version was known: its
                            // answer is a usage error, not a check.
                            self.check = None;
                            self.checking = false;
                        }
                        self.snapshot = Some(snapshot);
                        self.loaded_at = Some(at);
                        self.problem = None;
                        self.forget_probes();
                        if let Some(id) = self.select_after_load.take() {
                            self.selected = Some(id);
                        }
                    }
                    Err(problem) => {
                        if matches!(problem, Problem::NoJson { .. }) {
                            // Check got the same non-answer, and the
                            // banner says why; its own would only repeat
                            // it without the version.
                            self.check = None;
                            self.checking = false;
                        }
                        self.problem = Some(problem);
                    }
                }
                vec![]
            }
            Msg::CheckDone { generation, result } => {
                if !self.checking || generation != self.check_generation {
                    return vec![]; // stale, or for a CLI too old to ask
                }
                self.checking = false;
                self.check = Some(result);
                vec![]
            }
            Msg::FileChanged(paths) => {
                if self.edit.is_some() && !paths.is_empty() {
                    self.held_changes.extend(paths);
                } else {
                    self.changes(paths);
                }
                vec![]
            }
            Msg::Run(write) => {
                let Some(dir) = self.roadmap.clone() else {
                    return vec![];
                };
                if self.edit.is_some() {
                    return vec![];
                }
                self.next_edit += 1;
                self.failed = None;
                self.notice = None;
                self.edit = Some(Running {
                    seq: self.next_edit,
                    write: write.clone(),
                });
                vec![Effect::Write {
                    seq: self.next_edit,
                    dir,
                    write,
                }]
            }
            Msg::WriteDone { seq, status, result } => {
                let Some(running) = self.edit.take_if(|r| r.seq == seq) else {
                    return vec![];
                };
                let held = std::mem::take(&mut self.held_changes);
                let reload = std::mem::take(&mut self.reload_pending);
                match result {
                    Ok(done) => {
                        self.own_writes
                            .extend(done.written.iter().chain(&done.removed).cloned());
                        self.own_writes.extend(["README.md".to_string(), "done.md".to_string()]);
                        if let Some(created) = done.change("created").and_then(|c| c.id.clone()) {
                            self.select_after_load = Some(created);
                        }
                        self.notice = Some(Notice {
                            text: done.summary(),
                            refused: false,
                        });
                        self.changes(held);
                        let effects = self.reload();
                        self.own_until = self.generation;
                        effects
                    }
                    Err(problem) => {
                        self.notice = Some(Notice {
                            text: refusal_line(&running.write, &problem),
                            refused: true,
                        });
                        self.failed = Some(Failed {
                            write: running.write,
                            status,
                            problem,
                        });
                        self.changes(held);
                        if reload { self.reload() } else { vec![] }
                    }
                }
            }
            Msg::DismissFailed => {
                self.failed = None;
                vec![]
            }
            Msg::Probe(writes) => {
                self.probe_queue = writes
                    .into_iter()
                    .filter(|w| !self.probes.contains_key(&w.key()))
                    .collect();
                self.start_probes()
            }
            Msg::ProbeDone { epoch, key, result } => {
                self.probes_running = self.probes_running.saturating_sub(1);
                if epoch == self.probe_epoch {
                    let answer = match result {
                        Ok(done) => Probe::Allowed(done),
                        Err(problem) => Probe::Refused(problem),
                    };
                    self.probes.insert(key, answer);
                }
                self.start_probes()
            }
            Msg::EndProbes => {
                self.forget_probes();
                vec![]
            }
            Msg::Open { requested, found } => match found {
                Some(dir) => self.open(dir),
                None => {
                    self.not_a_roadmap = Some(requested);
                    vec![]
                }
            },
            Msg::Select(id) => {
                self.selected = id;
                vec![]
            }
            Msg::Show(view) => {
                // Ctrl+1 pushes the overview as a new entry.
                if self.view != view {
                    self.push(view);
                }
                vec![]
            }
            Msg::Move(step) => {
                let n = before.rows.len() as i64;
                if n > 0 {
                    let at = self.selected.as_deref().and_then(|k| before.position(k));
                    let to = match (step, at) {
                        (Step::Home, _) => 0,
                        (Step::End, _) => n - 1,
                        (Step::By(d), Some(at)) => (at as i64 + d).clamp(0, n - 1),
                        (Step::By(_), None) => 0,
                    };
                    self.selected = Some(before.rows[to as usize].key());
                }
                vec![]
            }
            Msg::Toggle(key) => {
                if key == FOLD {
                    self.options.archived_unfolded = !self.options.archived_unfolded;
                } else if let Some(section) = key.strip_prefix('§')
                    && !self.options.collapsed.remove(section)
                {
                    self.options.collapsed.insert(section.to_string());
                }
                vec![]
            }
            Msg::Collapse(collapse) => {
                let section = self
                    .selected
                    .as_deref()
                    .and_then(|k| before.position(k))
                    .map(|i| before.rows[i].section.clone());
                if let Some(section) = section {
                    if collapse {
                        self.options.collapsed.insert(section.clone());
                        self.selected = Some(format!("§{section}"));
                    } else {
                        self.options.collapsed.remove(&section);
                    }
                }
                vec![]
            }
            Msg::ToggleArchived => {
                self.options.show_archived = !self.options.show_archived;
                vec![]
            }
            Msg::FilterSelected => {
                let target = self
                    .selected_item()
                    .and_then(|item| queue::filter_target(item, self.snapshot.as_ref()?));
                match target {
                    Some(m) => self.options.filter = Some(m),
                    None => self.picking = self.snapshot.as_ref().is_some_and(|s| !s.milestones.is_empty()),
                }
                vec![]
            }
            Msg::Filter(m) => {
                self.options.filter = m;
                self.picking = false;
                vec![]
            }
            Msg::Find(Some(text)) => {
                let fresh = !self.finding || text != self.options.find;
                self.finding = true;
                self.options.find = text;
                if fresh {
                    // Typing selects the first match that shows.
                    let first = self.queue().hits.into_iter().find(|h| h.reveal == Reveal::Shown);
                    if let Some(hit) = first {
                        self.selected = Some(hit.id);
                    }
                }
                vec![]
            }
            Msg::Find(None) => {
                self.finding = false;
                self.options.find.clear();
                vec![]
            }
            Msg::FindNext => {
                let hits = &before.hits;
                if !hits.is_empty() {
                    let at = self
                        .selected
                        .as_deref()
                        .and_then(|k| hits.iter().position(|h| h.id == k));
                    let hit = &hits[at.map_or(0, |i| (i + 1) % hits.len())];
                    match &hit.reveal {
                        Reveal::Shown => {}
                        Reveal::Section(section) => {
                            self.options.collapsed.remove(section);
                        }
                        Reveal::Fold => self.options.archived_unfolded = true,
                    }
                    self.selected = Some(hit.id.clone());
                }
                vec![]
            }
            // Esc on an overview does nothing, and the tab has no find or
            // filter for it to close.
            Msg::Escape if self.view == View::Milestones => vec![],
            Msg::Escape if self.view != View::Queue => {
                if self.raw_frontmatter && matches!(self.view, View::Item(_)) {
                    self.raw_frontmatter = false;
                } else if self.at > 0 {
                    self.go(self.at - 1, false);
                }
                vec![]
            }
            Msg::Visit(node) => {
                let view = match node {
                    Node::Item(id) => View::Item(id),
                    Node::Milestone(m) => View::Milestone(m),
                };
                if view != self.view {
                    self.push(view);
                }
                vec![]
            }
            Msg::Back => {
                if self.at > 0 {
                    self.go(self.at - 1, false);
                }
                vec![]
            }
            Msg::Forward => {
                if self.at + 1 < self.history.len() {
                    self.go(self.at + 1, false);
                }
                vec![]
            }
            Msg::Crumb(index) => {
                if index < self.history.len() && index != self.at {
                    self.go(index, true);
                }
                vec![]
            }
            Msg::Step(by) => {
                if let View::Item(id) = &self.view {
                    let (prev, next, _) = page::neighbours(&before.rows, id);
                    if let Some(to) = if by < 0 { prev } else { next } {
                        self.replace(View::Item(to));
                    }
                }
                vec![]
            }
            Msg::ShowInQueue => {
                if let View::Item(id) = self.view.clone() {
                    self.reveal(&id);
                    self.push(View::Queue);
                    self.selected = Some(id);
                }
                vec![]
            }
            Msg::MoveMilestone(step) => {
                if let Some(snapshot) = &self.snapshot {
                    let ids: Vec<String> = milestones::overview(snapshot, self.today)
                        .into_iter()
                        .map(|s| s.id)
                        .collect();
                    let n = ids.len() as i64;
                    if n > 0 {
                        let at = self
                            .milestone_selected
                            .as_deref()
                            .and_then(|m| ids.iter().position(|i| i == m));
                        let to = match (step, at) {
                            (Step::Home, _) => 0,
                            (Step::End, _) => n - 1,
                            (Step::By(d), Some(at)) => (at as i64 + d).clamp(0, n - 1),
                            (Step::By(_), None) => 0,
                        };
                        self.milestone_selected = Some(ids[to as usize].clone());
                    }
                }
                vec![]
            }
            Msg::SelectMilestone(m) => {
                self.milestone_selected = Some(m);
                vec![]
            }
            Msg::FilterTo(m) => {
                self.options.filter = Some(m);
                self.picking = false;
                self.push(View::Queue);
                vec![]
            }
            Msg::ToggleRaw => {
                self.raw_frontmatter = !self.raw_frontmatter;
                vec![]
            }
            Msg::Levels { up, down } => {
                let (deep_up, deep_down) = self.depths(&self.graph.done_open);
                let add = |n: usize, deep: usize, d: i32| {
                    let n = if n == graph::ALL { deep } else { n };
                    n.saturating_add_signed(d as isize).max(1)
                };
                let (u, d) = (add(self.graph.up, deep_up, up), add(self.graph.down, deep_down, down));
                self.set_graph(u, d, self.graph.done_open.clone(), self.graph.full.clone());
                vec![]
            }
            Msg::ShowAll { up } => {
                let (u, d) = if up {
                    (graph::ALL, self.graph.down)
                } else {
                    (self.graph.up, graph::ALL)
                };
                self.set_graph(u, d, self.graph.done_open.clone(), self.graph.full.clone());
                vec![]
            }
            Msg::ToggleDone(column) => {
                let (u, d) = (self.graph.up, self.graph.down);
                let mut open = self.graph.done_open.clone();
                if !open.remove(&column) {
                    open.insert(column);
                }
                let full = self.graph.full.clone();
                self.set_graph(u, d, open, full);
                vec![]
            }
            Msg::ShowColumn(column) => {
                let (u, d) = (self.graph.up, self.graph.down);
                let mut full = self.graph.full.clone();
                full.insert(column);
                self.set_graph(u, d, self.graph.done_open.clone(), full);
                vec![]
            }
            Msg::CollapseGraph => {
                self.graph_collapsed = !self.graph_collapsed;
                vec![]
            }
            Msg::Escape => {
                if self.picking {
                    self.picking = false;
                } else if self.finding {
                    self.finding = false;
                    self.options.find.clear();
                } else {
                    self.options.filter = None;
                }
                vec![]
            }
        }
    }

    /// The queue as it shows now.
    pub fn queue(&self) -> Queue {
        match &self.snapshot {
            Some(snapshot) => queue::build(
                snapshot,
                &self.options,
                &self.changed_files,
                &crate::check::by_path(self.check_problems()),
                self.today,
            ),
            None => Queue::default(),
        }
    }

    /// The node the page is about; None on the queue.
    pub fn centre(&self) -> Option<Node> {
        match &self.view {
            View::Queue => None,
            View::Item(id) => Some(Node::Item(id.clone())),
            View::Milestone(m) => Some(Node::Milestone(m.clone())),
            View::Milestones => None,
        }
    }

    /// The graph the page shows; None on the queue, before a load, or when
    /// its centre has gone from the roadmap.
    pub fn graph(&self) -> Option<Graph> {
        let (Some(centre), Some(snapshot)) = (self.centre(), &self.snapshot) else {
            return None;
        };
        graph::exists(snapshot, &centre).then(|| graph::build(snapshot, &centre, &self.graph, self.today))
    }

    /// The item page; None off an item page, or when its item is gone.
    pub fn page(&self) -> Option<ItemPage> {
        let (View::Item(id), Some(snapshot)) = (&self.view, &self.snapshot) else {
            return None;
        };
        page::build(snapshot, id, self.today)
    }

    /// The entry showing, for what the drawing keeps per entry.
    pub fn entry(&self) -> u64 {
        self.history[self.at].id
    }

    /// Write the live values back into the entry showing.
    fn save(&mut self) {
        let entry = &mut self.history[self.at];
        entry.view = self.view.clone();
        entry.graph = self.graph.clone();
        entry.selected = (self.view == View::Queue).then(|| self.selected.clone()).flatten();
        entry.milestone = (self.view == View::Milestones)
            .then(|| self.milestone_selected.clone())
            .flatten();
    }

    fn fresh(&mut self, view: View) -> Entry {
        let id = self.next_entry;
        self.next_entry += 1;
        // A milestone's page opens on every level, so its whole path shows.
        let up = match (&view, &self.snapshot) {
            (View::Milestone(_), Some(_)) => graph::ALL,
            _ => 1,
        };
        Entry {
            id,
            selected: None,
            milestone: None,
            expanded: false,
            graph: Opts {
                up,
                done_unfolded: self.options.show_archived,
                ..Opts::default()
            },
            view,
        }
    }

    fn show(&mut self, entry: Entry) {
        self.view = entry.view.clone();
        self.graph = entry.graph.clone();
        if let View::Item(id) = &entry.view
            && self.queue().position(id).is_some()
        {
            // The queue follows the pages you walk through.
            self.selected = Some(id.clone());
        }
        if entry.selected.is_some() {
            self.selected = entry.selected.clone();
        }
        if let View::Milestone(m) = &entry.view {
            self.milestone_selected = Some(m.clone());
        }
        if entry.milestone.is_some() {
            self.milestone_selected = entry.milestone.clone();
        }
    }

    /// The tab's selection is on a milestone that exists: unchanged if it
    /// does, else the first unreached one, else the first.
    fn keep_milestone_selection(&mut self) {
        let Some(snapshot) = &self.snapshot else { return };
        let list = milestones::overview(snapshot, self.today);
        if self
            .milestone_selected
            .as_deref()
            .is_some_and(|m| list.iter().any(|s| s.id == m))
        {
            return;
        }
        self.milestone_selected = list
            .iter()
            .find(|s| !s.card.reached)
            .or(list.first())
            .map(|s| s.id.clone());
    }

    /// The milestone page; None off one, or when its milestone is gone.
    pub fn milestone_page(&self) -> Option<MilestonePage> {
        let (View::Milestone(id), Some(snapshot)) = (&self.view, &self.snapshot) else {
            return None;
        };
        milestones::build(snapshot, id, self.today)
    }

    /// How many levels the page's centre has up and down, all the way
    /// out; at least 1.
    fn depths(&self, done_open: &BTreeSet<i32>) -> (usize, usize) {
        let node = match &self.view {
            View::Item(id) => Node::Item(id.clone()),
            View::Milestone(m) => Node::Milestone(m.clone()),
            _ => return (1, 1),
        };
        match &self.snapshot {
            Some(s) => {
                let opts = Opts {
                    done_open: done_open.clone(),
                    ..self.graph.clone()
                };
                (
                    graph::depth(s, &node, true, &opts),
                    graph::depth(s, &node, false, &opts),
                )
            }
            None => (1, 1),
        }
    }

    /// Show `up` and `down` levels, with the closed items of the columns
    /// in `done_open` shown. Past the default, that is one history step: the first change
    /// pushes an expanded copy of the page, later ones change it in place,
    /// and one back to the default returns to the entry before it. A depth
    /// that reaches the end is kept as `ALL`.
    fn set_graph(&mut self, up: usize, down: usize, done_open: BTreeSet<i32>, full: BTreeSet<i32>) {
        if !matches!(self.view, View::Item(_) | View::Milestone(_)) {
            return;
        }
        let (deep_up, deep_down) = self.depths(&done_open);
        let norm = |n: usize, deep: usize| if n >= deep { graph::ALL } else { n.max(1) };
        let new = (norm(up, deep_up), norm(down, deep_down), done_open, full);
        let now = (
            norm(self.graph.up, deep_up),
            norm(self.graph.down, deep_down),
            self.graph.done_open.clone(),
            self.graph.full.clone(),
        );
        if new == now {
            return;
        }
        let at = self.at;
        if self.history[at].expanded {
            let base = &self.history[at - 1].graph;
            if new
                == (
                    norm(base.up, deep_up),
                    norm(base.down, deep_down),
                    base.done_open.clone(),
                    base.full.clone(),
                )
            {
                // Back at the default: this step goes, with what came after.
                self.history.truncate(at);
                self.at = at - 1;
                let entry = self.history[at - 1].clone();
                self.show(entry);
                return;
            }
        } else {
            self.save();
            self.history.truncate(at + 1);
            let mut entry = self.history[at].clone();
            entry.id = self.next_entry;
            self.next_entry += 1;
            entry.expanded = true;
            self.history.push(entry);
            self.at = at + 1;
        }
        // A side that didn't change keeps its value as it was.
        if new.0 != now.0 {
            self.graph.up = new.0;
        }
        if new.1 != now.1 {
            self.graph.down = new.1;
        }
        self.graph.done_open = new.2;
        self.graph.full = new.3;
        self.save();
    }

    /// A new entry after this one, dropping the forward history.
    fn push(&mut self, view: View) {
        self.save();
        self.history.truncate(self.at + 1);
        let entry = self.fresh(view);
        self.history.push(entry.clone());
        self.at = self.history.len() - 1;
        self.show(entry);
    }

    /// A new entry in place of this one.
    fn replace(&mut self, view: View) {
        let entry = self.fresh(view);
        self.history[self.at] = entry.clone();
        self.show(entry);
    }

    /// Move to entry `index`; `drop_forward` drops what comes after it.
    fn go(&mut self, index: usize, drop_forward: bool) {
        self.save();
        self.at = index;
        if drop_forward {
            self.history.truncate(index + 1);
        }
        let entry = self.history[index].clone();
        self.show(entry);
    }

    /// Open whatever hides `id` in the queue: its bucket, Show archived and
    /// the fold, and a filter that leaves it out.
    fn reveal(&mut self, id: &str) {
        let Some(item) = self.snapshot.as_ref().and_then(|s| page::find(s, id)).cloned() else {
            return;
        };
        if item.archived {
            self.options.show_archived = true;
            self.options.collapsed.remove(queue::ARCHIVED);
            if self.queue().position(id).is_none() {
                self.options.archived_unfolded = true;
            }
        } else {
            let bucket = match item.bucket() {
                b @ ("now" | "next" | "later") => b.to_string(),
                _ => queue::OTHER.to_string(),
            };
            self.options.collapsed.remove(&bucket);
        }
        // Find only highlights, so it never hides a row; a filter can.
        if self.queue().position(id).is_none() {
            self.options.filter = None;
        }
    }

    /// The selected item, open or archived.
    pub fn selected_item(&self) -> Option<&crate::snapshot::Item> {
        let snapshot = self.snapshot.as_ref()?;
        let id = self.selected.as_deref()?;
        snapshot.items.iter().chain(&snapshot.archived).find(|i| i.id == id)
    }

    /// After any change, the selection is on a row that shows: unchanged if
    /// it still does, else the nearest row that was above it and still
    /// shows, else the first row.
    fn keep_selection(&mut self, before: &Queue) {
        let after = self.queue();
        if after.rows.is_empty() {
            return;
        }
        let shows = |k: &str| after.position(k).is_some();
        match self.selected.clone() {
            Some(key) if shows(&key) => {}
            Some(key) => {
                let at = before.position(&key).unwrap_or(0);
                let nearest = before.rows[..at.min(before.rows.len())]
                    .iter()
                    .rev()
                    .chain(before.rows.iter().skip(at))
                    .map(|r| r.key())
                    .find(|k| shows(k));
                self.selected = Some(nearest.unwrap_or_else(|| after.rows[0].key()));
            }
            None => {
                // A fresh load selects the first item, as gitk does.
                let first = after.rows.iter().find(|r| matches!(r.kind, RowKind::Item(_)));
                self.selected = first.map(|r| r.key());
            }
        }
    }

    fn open(&mut self, dir: PathBuf) -> Vec<Effect> {
        if self.roadmap.as_ref() != Some(&dir) {
            self.snapshot = None;
            self.loaded_at = None;
            self.selected = None;
            self.problem = None;
            self.check = None;
            self.checking = false;
        }
        self.not_a_roadmap = None;
        self.roadmap = Some(dir.clone());
        let mut effects = vec![Effect::Watch(dir)];
        effects.extend(self.reload());
        effects
    }

    /// Outside changes raise "changed on disk"; the last edit's own writes
    /// don't.
    fn changes(&mut self, paths: Vec<String>) {
        // No paths: a change the watcher saw outside the item files
        // (roadmap.toml, say), which is never ours.
        if paths.is_empty() {
            self.changed = true;
            return;
        }
        let outside: Vec<String> = paths.into_iter().filter(|p| !self.own_writes.contains(p)).collect();
        if !outside.is_empty() {
            self.changed = true;
            self.changed_files.extend(outside);
        }
    }

    /// Start queued dry runs, up to `PROBES_AT_ONCE`.
    fn start_probes(&mut self) -> Vec<Effect> {
        let Some(dir) = self.roadmap.clone() else {
            return vec![];
        };
        let mut effects = vec![];
        while self.probes_running < PROBES_AT_ONCE
            && let Some(write) = self.probe_queue.pop_front()
        {
            let key = write.key();
            if self.probes.contains_key(&key) {
                continue;
            }
            self.probes.insert(key, Probe::Running);
            self.probes_running += 1;
            effects.push(Effect::Probe {
                epoch: self.probe_epoch,
                dir: dir.clone(),
                write,
            });
        }
        effects
    }

    /// Drop every dry run: those still running answer into a stale epoch.
    fn forget_probes(&mut self) {
        self.probe_epoch += 1;
        self.probes.clear();
        self.probe_queue.clear();
    }

    /// The dry runs' generation; answers from an older one are dropped.
    #[cfg(test)]
    pub fn probe_epoch(&self) -> u64 {
        self.probe_epoch
    }

    /// Whether edits are possible now, or why not, in words.
    pub fn edit_blocker(&self, archived: bool) -> Option<String> {
        if archived {
            return Some("Archived items are read-only".into());
        }
        if self.edit.is_some() {
            return Some("An edit is running".into());
        }
        match &self.snapshot {
            Some(s) => crate::edit::version_gate(&s.version),
            None => Some("The roadmap isn't loaded".into()),
        }
    }

    fn reload(&mut self) -> Vec<Effect> {
        let Some(dir) = self.roadmap.clone() else {
            return vec![];
        };
        self.generation += 1;
        self.load = Load::Running {
            generation: self.generation,
        };
        // Cleared as the load starts, so an edit made during it still shows.
        self.changed = false;
        self.changed_files.clear();
        let mut effects = vec![Effect::Export {
            generation: self.generation,
            dir: dir.clone(),
        }];
        // Not asked of a CLI known to be too old; at launch the version
        // isn't known yet, and LoadDone drops that answer.
        if self.check_gate().is_none() {
            self.checking = true;
            self.check_generation = self.generation;
            effects.push(Effect::Check {
                generation: self.generation,
                dir,
            });
        } else {
            self.checking = false;
        }
        effects
    }

    /// Why check isn't run, for a CLI older than 3.1.0.
    pub fn check_gate(&self) -> Option<String> {
        let (a, b, c) = crate::edit::EDITS_FROM;
        self.snapshot
            .as_ref()
            .filter(|s| crate::edit::too_old(&s.version))
            .map(|_| format!("check needs roadmap {a}.{b}.{c} or later"))
    }

    /// The last check's problems; none while it never ran or failed.
    pub fn check_problems(&self) -> &[CheckProblem] {
        match &self.check {
            Some(Ok(problems)) => problems,
            _ => &[],
        }
    }
}

/// The status bar's line for an edit that didn't happen.
fn refusal_line(write: &Write, problem: &Problem) -> String {
    let what = write.args.iter().take(2).cloned().collect::<Vec<_>>().join(" ");
    match problem {
        Problem::Refused { rule, problems, .. } => {
            let tags: BTreeSet<&str> = problems.iter().map(|p| p.rule.as_str()).collect();
            let tags = if tags.is_empty() {
                format!("[{rule}]")
            } else {
                tags.iter().map(|t| format!("[{t}]")).collect::<Vec<_>>().join(" ")
            };
            format!("{what} refused {tags} · nothing changed")
        }
        _ => format!("{what} failed: the CLI didn't answer"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::RawOutput;
    use crate::snapshot::{Item, State as ItemState};
    use serde_json::json;

    fn dir() -> PathBuf {
        PathBuf::from("/repo/roadmap")
    }

    fn snapshot(ids: &[&str]) -> Snapshot {
        Snapshot {
            schema: 1,
            ok: true,
            items: ids
                .iter()
                .enumerate()
                .map(|(i, id)| Item {
                    id: id.to_string(),
                    path: format!("items/{id}.md"),
                    frontmatter: json!({"title": id.to_uppercase(), "bucket": "now", "rank": i + 1}),
                    state: Some(ItemState::Ready),
                    ..Item::default()
                })
                .collect(),
            ..Snapshot::default()
        }
    }

    fn done(state: &mut State, generation: u64, result: Result<Snapshot, Problem>) {
        state.update(Msg::LoadDone {
            generation,
            result,
            at: "12:00:00".into(),
        });
    }

    fn no_json() -> Problem {
        Problem::NoJson {
            raw: RawOutput {
                stderr: "invalid choice: 'export'".into(),
                status: Some(2),
                ..RawOutput::default()
            },
            asked: None,
        }
    }

    #[test]
    fn launching_in_a_roadmap_watches_it_and_exports_it() {
        let (state, effects) = State::new(Some(dir()));
        assert_eq!(
            effects,
            [
                Effect::Watch(dir()),
                Effect::Export {
                    generation: 1,
                    dir: dir()
                },
                Effect::Check {
                    generation: 1,
                    dir: dir()
                }
            ]
        );
        assert_eq!(state.load, Load::Running { generation: 1 });
        assert!(state.checking);
    }

    #[test]
    fn launching_outside_a_roadmap_runs_nothing() {
        let (mut state, effects) = State::new(None);
        assert!(effects.is_empty());
        assert!(state.update(Msg::Reload).is_empty());
        assert_eq!(state.roadmap, None);
    }

    #[test]
    fn a_reload_keeps_the_snapshot_until_the_new_one_arrives() {
        let (mut state, _) = State::new(Some(dir()));
        done(&mut state, 1, Ok(snapshot(&["a"])));
        state.update(Msg::Reload);
        assert_eq!(items(&state).len(), 1);
        done(&mut state, 2, Ok(snapshot(&["a", "b"])));
        assert_eq!(items(&state).len(), 2);
        assert_eq!(state.load, Load::Idle);
    }

    #[test]
    fn a_stale_load_is_dropped() {
        let (mut state, _) = State::new(Some(dir()));
        state.update(Msg::Reload); // generation 2 supersedes 1
        done(&mut state, 1, Ok(snapshot(&["old"])));
        assert!(state.snapshot.is_none());
        assert_eq!(state.load, Load::Running { generation: 2 });
        done(&mut state, 2, Ok(snapshot(&["new"])));
        assert_eq!(items(&state), ["new"]);
    }

    #[test]
    fn changed_clears_when_a_load_starts_and_an_edit_during_it_sets_it_again() {
        let (mut state, _) = State::new(Some(dir()));
        state.update(Msg::FileChanged(vec!["items/a.md".into()]));
        assert!(state.changed);
        assert_eq!(state.changed_files.len(), 1);
        state.update(Msg::Reload);
        assert!(!state.changed);
        assert!(state.changed_files.is_empty());
        state.update(Msg::FileChanged(vec![]));
        done(&mut state, 2, Ok(snapshot(&["a"])));
        assert!(state.changed);
    }

    #[test]
    fn a_failure_keeps_the_old_snapshot_and_a_success_clears_it() {
        let (mut state, _) = State::new(Some(dir()));
        done(&mut state, 1, Ok(snapshot(&["a"])));
        state.update(Msg::Reload);
        done(&mut state, 2, Err(no_json()));
        assert_eq!(state.problem, Some(no_json()));
        assert_eq!(items(&state).len(), 1);
        state.update(Msg::Reload);
        done(&mut state, 3, Ok(snapshot(&["a"])));
        assert_eq!(state.problem, None);
    }

    #[test]
    fn the_selection_survives_a_reload_by_id() {
        let (mut state, _) = State::new(Some(dir()));
        done(&mut state, 1, Ok(snapshot(&["a", "b"])));
        state.update(Msg::Select(Some("b".into())));
        state.update(Msg::Reload);
        done(&mut state, 2, Ok(snapshot(&["b", "a"])));
        assert_eq!(state.selected.as_deref(), Some("b"));
    }

    #[test]
    fn opening_a_folder_without_a_roadmap_keeps_the_current_one() {
        let (mut state, _) = State::new(Some(dir()));
        let effects = state.update(Msg::Open {
            requested: "/tmp".into(),
            found: None,
        });
        assert!(effects.is_empty());
        assert_eq!(state.roadmap, Some(dir()));
        assert_eq!(state.not_a_roadmap, Some(PathBuf::from("/tmp")));
    }

    #[test]
    fn opening_another_roadmap_starts_afresh() {
        let (mut state, _) = State::new(Some(dir()));
        done(&mut state, 1, Ok(snapshot(&["a"])));
        state.update(Msg::Select(Some("a".into())));
        let other = PathBuf::from("/other/roadmap");
        let effects = state.update(Msg::Open {
            requested: other.clone(),
            found: Some(other.clone()),
        });
        assert_eq!(
            effects,
            [
                Effect::Watch(other.clone()),
                Effect::Export {
                    generation: 2,
                    dir: other.clone()
                },
                Effect::Check {
                    generation: 2,
                    dir: other
                }
            ]
        );
        assert_eq!(state.check, None);
        assert!(state.snapshot.is_none());
        assert_eq!(state.selected, None);
    }

    fn items(state: &State) -> Vec<String> {
        state
            .queue()
            .rows
            .iter()
            .filter(|r| matches!(r.kind, RowKind::Item(_)))
            .map(|r| r.key())
            .collect()
    }

    fn loaded(ids: &[&str]) -> State {
        let (mut state, _) = State::new(Some(dir()));
        done(&mut state, 1, Ok(snapshot(ids)));
        state
    }

    #[test]
    fn a_load_selects_the_first_item() {
        let state = loaded(&["a", "b"]);
        assert_eq!(state.selected.as_deref(), Some("a"));
        assert_eq!(items(&state), ["a", "b"]);
    }

    #[test]
    fn move_walks_every_row_and_clamps() {
        // Rows: §now, a, b, c.
        let mut state = loaded(&["a", "b", "c"]);
        state.update(Msg::Move(Step::By(1)));
        assert_eq!(state.selected.as_deref(), Some("b"));
        state.update(Msg::Move(Step::By(10)));
        assert_eq!(state.selected.as_deref(), Some("c"));
        state.update(Msg::Move(Step::Home));
        assert_eq!(state.selected.as_deref(), Some("§now"));
        state.update(Msg::Move(Step::By(-3)));
        assert_eq!(state.selected.as_deref(), Some("§now"));
        state.update(Msg::Move(Step::End));
        assert_eq!(state.selected.as_deref(), Some("c"));
    }

    #[test]
    fn collapsing_moves_the_selection_to_the_separator_and_expanding_keeps_it() {
        let mut state = loaded(&["a", "b"]);
        state.update(Msg::Select(Some("b".into())));
        state.update(Msg::Collapse(true));
        assert_eq!(state.selected.as_deref(), Some("§now"));
        assert!(items(&state).is_empty());
        state.update(Msg::Toggle("§now".into()));
        assert_eq!(items(&state), ["a", "b"]);
        assert_eq!(state.selected.as_deref(), Some("§now"));
    }

    #[test]
    fn a_selection_that_disappears_moves_to_the_nearest_row_above() {
        let mut state = loaded(&["a", "b", "c"]);
        state.update(Msg::Select(Some("c".into())));
        state.update(Msg::Reload);
        done(&mut state, 2, Ok(snapshot(&["a", "b"])));
        assert_eq!(state.selected.as_deref(), Some("b"));
    }

    #[test]
    fn find_selects_the_first_match_and_find_next_reveals_hidden_ones() {
        let mut state = loaded(&["apple", "berry", "apricot"]);
        state.update(Msg::Find(Some("ap".into())));
        assert_eq!(state.selected.as_deref(), Some("apple"));
        state.update(Msg::FindNext);
        assert_eq!(state.selected.as_deref(), Some("apricot"));
        state.update(Msg::Collapse(true));
        assert!(items(&state).is_empty());
        state.update(Msg::FindNext);
        assert_eq!(state.selected.as_deref(), Some("apple"));
        assert_eq!(items(&state).len(), 3, "find expanded the bucket");
    }

    #[test]
    fn escape_closes_find_then_the_picker_then_clears_the_filter() {
        let mut state = loaded(&["a"]);
        state.options.filter = Some("m".into());
        state.update(Msg::Find(Some("x".into())));
        state.picking = true;
        state.update(Msg::Escape);
        assert!(!state.picking && state.finding);
        state.update(Msg::Escape);
        assert!(!state.finding && state.options.find.is_empty());
        assert!(state.options.filter.is_some());
        state.update(Msg::Escape);
        assert_eq!(state.options.filter, None);
        state.update(Msg::Escape); // at the root, nothing
    }

    #[test]
    fn f_filters_to_the_selections_milestone_or_opens_the_picker() {
        let mut state = loaded(&["a", "b"]);
        let snapshot = state.snapshot.as_mut().unwrap();
        snapshot.items[0].due = vec!["m".into()];
        snapshot.milestones = vec![crate::snapshot::Milestone {
            id: "m".into(),
            date: "2026-12-31".into(),
            ..Default::default()
        }];
        state.update(Msg::FilterSelected);
        assert_eq!(state.options.filter.as_deref(), Some("m"));
        assert_eq!(items(&state), ["a"]);
        state.update(Msg::Filter(None));
        state.update(Msg::Select(Some("b".into())));
        state.update(Msg::FilterSelected);
        assert!(state.picking);
        state.update(Msg::Filter(Some("m".into())));
        assert!(!state.picking);
        assert_eq!(state.selected.as_deref(), Some("a"), "b was filtered out");
    }

    #[test]
    fn show_archived_and_the_fold_toggle() {
        let mut state = loaded(&["a"]);
        state.snapshot.as_mut().unwrap().archived = vec![crate::queue::tests::closed("old", "shipped", &[], &[])];
        state.update(Msg::ToggleArchived);
        assert!(state.options.show_archived);
        state.update(Msg::Toggle(FOLD.into()));
        assert!(items(&state).contains(&"old".to_string()));
    }

    fn visit(state: &mut State, id: &str) {
        state.update(Msg::Visit(Node::Item(id.into())));
    }

    #[test]
    fn a_visit_pushes_a_page_and_back_and_forward_walk_the_history() {
        let mut state = loaded(&["a", "b", "c"]);
        state.options.show_archived = true;
        visit(&mut state, "b");
        assert_eq!(state.view, View::Item("b".into()));
        assert_eq!(state.selected.as_deref(), Some("b"), "the queue follows the page");
        assert!(state.graph.done_unfolded, "Show archived sets the default");
        assert_eq!(state.graph().unwrap().cards[0].key, "i:b");
        assert_eq!(state.page().unwrap().id, "b");

        visit(&mut state, "c");
        state.update(Msg::Back);
        assert_eq!(state.view, View::Item("b".into()));
        state.update(Msg::Forward);
        assert_eq!(state.view, View::Item("c".into()));
        state.update(Msg::Forward);
        assert_eq!(state.view, View::Item("c".into()), "nothing ahead");

        // A visit from the middle drops what was ahead.
        state.update(Msg::Back);
        visit(&mut state, "a");
        assert_eq!(state.history.len(), 3);
        state.update(Msg::Forward);
        assert_eq!(state.view, View::Item("a".into()));
        let ids: Vec<u64> = state.history.iter().map(|e| e.id).collect();
        assert_eq!(ids, [0, 1, 3], "entry ids are never reused");
    }

    #[test]
    fn back_to_the_queue_restores_its_selection() {
        let mut state = loaded(&["a", "b", "c"]);
        state.update(Msg::Select(Some("c".into())));
        visit(&mut state, "a");
        assert_eq!(state.selected.as_deref(), Some("a"));
        state.update(Msg::Back);
        assert_eq!(state.view, View::Queue);
        assert_eq!(state.selected.as_deref(), Some("c"));
    }

    #[test]
    fn step_replaces_the_page_with_the_next_item_in_the_queue() {
        let mut state = loaded(&["a", "b", "c"]);
        visit(&mut state, "b");
        state.update(Msg::Step(1));
        assert_eq!(state.view, View::Item("c".into()));
        state.update(Msg::Step(1));
        assert_eq!(state.view, View::Item("c".into()), "the last stays");
        assert_eq!(state.history.len(), 2, "replaced, not pushed");
        state.update(Msg::Step(-1));
        state.update(Msg::Step(-1));
        assert_eq!(state.view, View::Item("a".into()));
    }

    #[test]
    fn a_crumb_jumps_back_and_drops_the_forward_history() {
        let mut state = loaded(&["a", "b", "c"]);
        visit(&mut state, "a");
        visit(&mut state, "b");
        visit(&mut state, "c");
        state.update(Msg::Crumb(1));
        assert_eq!(state.view, View::Item("a".into()));
        assert_eq!(state.history.len(), 2);
        state.update(Msg::Show(View::Queue));
        assert_eq!((state.at, state.history.len()), (2, 3), "Ctrl+1 pushes the queue");
    }

    #[test]
    fn l_shows_the_item_in_the_queue_past_whatever_hides_it() {
        let mut state = loaded(&["a", "b"]);
        let snapshot = state.snapshot.as_mut().unwrap();
        snapshot.archived = vec![crate::queue::tests::closed("old", "shipped", &[], &[])];
        snapshot.items[0].due = vec!["m".into()];
        state.options.filter = Some("m".into());
        state.options.collapsed.insert("now".into());
        visit(&mut state, "b");
        state.update(Msg::ShowInQueue);
        assert_eq!(state.view, View::Queue);
        assert_eq!(state.selected.as_deref(), Some("b"));
        assert_eq!(state.options.filter, None, "the filter hid it");
        assert!(state.queue().position("b").is_some());

        visit(&mut state, "old");
        state.update(Msg::ShowInQueue);
        assert!(state.options.show_archived && state.options.archived_unfolded);
        assert_eq!(state.selected.as_deref(), Some("old"));
    }

    #[test]
    fn esc_closes_the_raw_view_then_goes_back_but_never_from_the_queue() {
        let mut state = loaded(&["a", "b"]);
        visit(&mut state, "a");
        visit(&mut state, "b");
        state.update(Msg::ToggleRaw);
        state.update(Msg::Escape);
        assert!(!state.raw_frontmatter);
        assert_eq!(state.view, View::Item("b".into()));
        state.update(Msg::Escape);
        assert_eq!(state.view, View::Item("a".into()));
        state.update(Msg::Escape);
        assert_eq!(state.view, View::Queue);
        state.update(Msg::Forward);
        state.update(Msg::Show(View::Queue));
        state.update(Msg::Escape);
        assert_eq!(state.view, View::Queue, "Esc on an overview goes nowhere");
    }

    #[test]
    fn a_page_whose_item_is_gone_after_a_reload_draws_nothing() {
        let mut state = loaded(&["a", "b"]);
        visit(&mut state, "b");
        state.update(Msg::Reload);
        done(&mut state, 2, Ok(snapshot(&["a"])));
        assert_eq!(state.view, View::Item("b".into()));
        assert!(state.page().is_none() && state.graph().is_none());
    }

    #[test]
    fn g_is_kept_from_page_to_page() {
        let mut state = loaded(&["a", "b"]);
        visit(&mut state, "a");
        state.update(Msg::CollapseGraph);
        visit(&mut state, "b");
        assert!(state.graph_collapsed);
        state.update(Msg::Levels { up: 0, down: -1 });
        assert_eq!(state.graph.down, 1, "never below one");
        assert_eq!(state.history.len(), 3, "and no step for nothing");
    }

    /// a ← b ← c ← d ← e: d is two levels from either end of it.
    fn chain() -> State {
        use crate::queue::tests::open;
        let (mut state, _) = State::new(Some(dir()));
        let s = crate::graph::tests::snap(
            vec![
                open("a", "now", 1, &[]),
                open("b", "now", 2, &["a"]),
                open("c", "now", 3, &["b"]),
                open("d", "now", 4, &["c"]),
                open("e", "now", 5, &["d"]),
            ],
            vec![],
            vec![],
        );
        done(&mut state, 1, Ok(s));
        visit(&mut state, "d");
        state
    }

    #[test]
    fn a_depth_change_is_one_history_step_that_back_undoes() {
        let mut state = chain();
        assert_eq!(state.history.len(), 2);
        state.update(Msg::Levels { up: 1, down: 0 });
        assert_eq!((state.history.len(), state.at), (3, 2), "the first change pushes");
        assert!(state.history[2].expanded);
        assert_eq!(state.graph.up, 2);
        state.update(Msg::Levels { up: 1, down: 0 });
        assert_eq!(state.history.len(), 3, "later ones change it in place");
        assert_eq!(state.graph.up, graph::ALL, "every level, kept as all");
        state.update(Msg::Levels { up: 1, down: 0 });
        assert_eq!(state.graph.up, graph::ALL, "no further than all");

        state.update(Msg::Back);
        assert_eq!((state.view.clone(), state.graph.up), (View::Item("d".into()), 1));
        state.update(Msg::Forward);
        assert_eq!(state.graph.up, graph::ALL, "Forward re-expands");
        state.update(Msg::Escape);
        assert_eq!((state.at, state.graph.up), (1, 1), "Esc is Back");
        state.update(Msg::Escape);
        assert_eq!(state.view, View::Queue);
    }

    #[test]
    fn a_change_after_back_pushes_a_fresh_step_in_place_of_the_old() {
        let mut state = chain();
        state.update(Msg::ShowAll { up: true });
        let old = state.history[2].id;
        state.update(Msg::Back);
        state.update(Msg::Levels { up: 1, down: 0 });
        assert_eq!(state.history.len(), 3);
        assert_ne!(state.history[2].id, old, "the old Forward step is gone");
        assert_eq!(state.graph.up, 2);
        state.update(Msg::Levels { up: 0, down: 1 });
        assert_eq!(state.graph.up, 2, "one level down is all there is: nothing changes");
    }

    #[test]
    fn taking_away_back_to_the_default_returns_to_it() {
        let mut state = chain();
        state.update(Msg::Levels { up: 1, down: 0 });
        state.update(Msg::Levels { up: -1, down: 0 });
        assert_eq!((state.history.len(), state.at), (2, 1), "the step is gone");
        assert!(!state.history[1].expanded);
        assert_eq!(state.graph.up, 1);
    }

    #[test]
    fn a_depth_change_keeps_what_was_opened_in_the_same_step() {
        let mut state = chain();
        state.update(Msg::ShowColumn(-1));
        assert!(state.graph.full.contains(&-1));
        assert_eq!(state.history.len(), 3, "+n more is a step");
        state.update(Msg::ShowAll { up: true });
        assert!(state.graph.full.contains(&-1), "what was opened stays open");
        assert_eq!(state.history.len(), 3, "in the same step");
        state.update(Msg::ToggleDone(-1));
        assert_eq!(state.history.len(), 3, "unfolding stays in the same step");
        assert!(state.graph.done_open.contains(&-1) && state.graph.up == graph::ALL);
    }

    #[test]
    fn more_then_every_level_down_stays_open_and_one_back_folds_both() {
        let mut state = chain();
        state.update(Msg::ShowColumn(1));
        state.update(Msg::ShowAll { up: false });
        state.update(Msg::ShowAll { up: true });
        assert!(state.graph.full.contains(&1));
        assert_eq!((state.history.len(), state.at), (3, 2));
        state.update(Msg::Back);
        assert!(state.graph.full.is_empty() && state.graph.up == 1 && state.graph.down == 1);
    }

    #[test]
    fn showing_the_closed_items_is_a_step_that_back_folds() {
        let mut state = chain();
        state.update(Msg::ToggleDone(-1));
        assert_eq!((state.history.len(), state.at), (3, 2));
        assert!(state.history[2].expanded);
        state.update(Msg::ToggleDone(-2));
        assert_eq!(state.history.len(), 3, "a second fold joins the step");
        assert_eq!(state.graph.done_open, BTreeSet::from([-1, -2]));
        assert!(state.history[1].graph.done_open.is_empty(), "the default stays folded");
        state.update(Msg::Back);
        assert!(state.graph.done_open.is_empty(), "one Back folds them all");
        state.update(Msg::Forward);
        assert_eq!(state.graph.done_open.len(), 2);
        state.update(Msg::ToggleDone(-2));
        state.update(Msg::ToggleDone(-1));
        assert_eq!(
            (state.history.len(), state.at),
            (2, 1),
            "folding again returns to the default"
        );
    }

    #[test]
    fn all_up_stays_all_when_the_roadmap_grows() {
        let mut state = chain();
        state.update(Msg::ShowAll { up: true });
        let mut s = state.snapshot.clone().unwrap();
        s.items[0].depends_on = vec!["z".into()];
        s.items.push(crate::queue::tests::open("z", "now", 6, &[]));
        let s = crate::graph::tests::snap(s.items, vec![], vec![]);
        state.update(Msg::Reload);
        let g = state.generation;
        done(&mut state, g, Ok(s));
        assert_eq!(state.graph.up, graph::ALL);
        let graph = state.graph().unwrap();
        assert!(graph.position("further-up").is_none(), "no end card at all");
        assert!(graph.position("i:z").is_some());
    }

    fn with_milestones(state: &mut State) {
        let snapshot = state.snapshot.as_mut().unwrap();
        snapshot.items[0].due = vec!["v1".into()];
        let m = |id: &str, date: &str, reached: bool| crate::snapshot::Milestone {
            id: id.into(),
            title: id.to_uppercase(),
            date: date.into(),
            reached: reached.then(|| "2026-01-02".into()),
            due: if id == "v1" { vec!["a".into()] } else { vec![] },
            ..Default::default()
        };
        snapshot.milestones = vec![
            m("v1", "2026-12-31", false),
            m("v0", "2026-01-01", true),
            m("v2", "2027-03-01", false),
        ];
        state.update(Msg::Reload);
        let (s, g) = (state.snapshot.clone().unwrap(), state.generation);
        done(state, g, Ok(s));
    }

    #[test]
    fn ctrl_2_pushes_the_tab_with_the_first_unreached_milestone_selected() {
        let mut state = loaded(&["a", "b"]);
        with_milestones(&mut state);
        assert_eq!(state.milestone_selected.as_deref(), Some("v1"));
        state.update(Msg::Show(View::Milestones));
        assert_eq!((state.view.clone(), state.at), (View::Milestones, 1));
        state.update(Msg::MoveMilestone(Step::Home));
        assert_eq!(state.milestone_selected.as_deref(), Some("v0"));
        state.update(Msg::MoveMilestone(Step::End));
        assert_eq!(state.milestone_selected.as_deref(), Some("v2"));
        state.update(Msg::MoveMilestone(Step::By(-1)));
        assert_eq!(state.milestone_selected.as_deref(), Some("v1"));
    }

    #[test]
    fn a_milestone_page_opens_on_every_level_and_back_restores_the_tab() {
        let mut state = loaded(&["a", "b"]);
        with_milestones(&mut state);
        state.update(Msg::Select(Some("b".into())));
        state.update(Msg::Show(View::Milestones));
        state.update(Msg::MoveMilestone(Step::End));
        state.update(Msg::Visit(Node::Milestone("v1".into())));
        assert_eq!(state.view, View::Milestone("v1".into()));
        assert_eq!(state.graph.up, graph::ALL);
        assert_eq!(state.milestone_page().unwrap().summary.id, "v1");
        state.update(Msg::Back);
        assert_eq!(state.view, View::Milestones);
        assert_eq!(
            state.milestone_selected.as_deref(),
            Some("v2"),
            "the tab's own selection"
        );
        state.update(Msg::Back);
        assert_eq!(state.selected.as_deref(), Some("b"), "and the queue's, separately");
    }

    #[test]
    fn f_on_the_tab_pushes_a_filtered_queue_and_esc_there_does_nothing() {
        let mut state = loaded(&["a", "b"]);
        with_milestones(&mut state);
        state.options.filter = Some("v2".into());
        state.update(Msg::Show(View::Milestones));
        state.update(Msg::Escape);
        assert_eq!(state.view, View::Milestones, "Esc on an overview goes nowhere");
        assert_eq!(
            state.options.filter.as_deref(),
            Some("v2"),
            "nor clears the queue's filter"
        );
        state.update(Msg::FilterTo("v1".into()));
        assert_eq!(state.view, View::Queue);
        assert_eq!(state.options.filter.as_deref(), Some("v1"));
        assert_eq!(state.at, 2);
    }

    #[test]
    fn a_milestone_gone_after_a_reload() {
        let mut state = loaded(&["a", "b"]);
        with_milestones(&mut state);
        state.update(Msg::Show(View::Milestones));
        state.update(Msg::MoveMilestone(Step::End));
        state.update(Msg::Visit(Node::Milestone("v2".into())));
        state.update(Msg::Reload);
        let mut s = state.snapshot.clone().unwrap();
        s.milestones.retain(|m| m.id != "v2");
        let g = state.generation;
        done(&mut state, g, Ok(s));
        assert!(state.milestone_page().is_none());
        assert_eq!(
            state.milestone_selected.as_deref(),
            Some("v1"),
            "the selection moves off it"
        );
    }

    // --- edits ---------------------------------------------------------------

    use crate::cli::RefusalProblem;
    use crate::edit::{self, Bucket};

    fn ran(state: &mut State, write: Write) -> u64 {
        let effects = state.update(Msg::Run(write.clone()));
        let [Effect::Write { seq, dir: d, write: w }] = effects.as_slice() else {
            panic!("expected one Write, got {effects:?}")
        };
        assert_eq!((d, w), (&dir(), &write));
        *seq
    }

    fn written(id: &str, files: &[&str]) -> Done {
        Done {
            lines: vec![format!("Moved {id}.")],
            written: files.iter().map(|f| f.to_string()).collect(),
            ..Done::default()
        }
    }

    fn refused() -> Problem {
        Problem::Refused {
            rule: "refused".into(),
            message: "move a would break the roadmap".into(),
            warnings: vec![],
            stderr: None,
            problems: vec![RefusalProblem {
                rule: "depends".into(),
                message: "b would come before a, which it depends on".into(),
                id: Some("b".into()),
                ids: vec!["a".into()],
                ..RefusalProblem::default()
            }],
        }
    }

    #[test]
    fn one_edit_at_a_time_and_success_reloads() {
        let mut state = loaded(&["a", "b"]);
        let seq = ran(&mut state, edit::move_to("a", Bucket::Next, None));
        assert!(
            state
                .update(Msg::Run(edit::move_to("b", Bucket::Next, None)))
                .is_empty()
        );
        assert_eq!(state.edit_blocker(false).as_deref(), Some("An edit is running"));
        let effects = state.update(Msg::WriteDone {
            seq,
            status: Some(0),
            result: Ok(written("a", &["items/a.md"])),
        });
        assert!(matches!(effects.as_slice(), [Effect::Export { generation: 2, .. }]));
        assert!(state.edit.is_none());
        assert_eq!(state.notice.as_ref().unwrap().text, "Moved a.");
    }

    #[test]
    fn f5_during_an_edit_waits_for_it() {
        let mut state = loaded(&["a"]);
        let seq = ran(&mut state, edit::move_to("a", Bucket::Next, None));
        assert!(state.update(Msg::Reload).is_empty());
        assert!(state.reload_pending);
        // Even a refusal, which changes nothing, then runs the reload asked for.
        let effects = state.update(Msg::WriteDone {
            seq,
            status: Some(1),
            result: Err(refused()),
        });
        assert!(matches!(effects.as_slice(), [Effect::Export { .. }]));
        assert!(!state.reload_pending);
    }

    #[test]
    fn a_refusal_keeps_the_snapshot_and_says_why() {
        let mut state = loaded(&["a", "b"]);
        let seq = ran(&mut state, edit::move_to("a", Bucket::Next, None));
        let effects = state.update(Msg::WriteDone {
            seq,
            status: Some(1),
            result: Err(refused()),
        });
        assert!(effects.is_empty());
        assert!(state.snapshot.is_some());
        let failed = state.failed.as_ref().unwrap();
        assert_eq!((failed.status, failed.write.id.as_str()), (Some(1), "a"));
        assert_eq!(
            state.notice,
            Some(Notice {
                text: "move a refused [depends] · nothing changed".into(),
                refused: true
            })
        );
        state.update(Msg::DismissFailed);
        assert!(state.failed.is_none());
        assert_eq!(state.selected.as_deref(), Some("a"));
    }

    #[test]
    fn our_own_writes_are_not_changes_on_disk_but_others_are() {
        let mut state = loaded(&["a"]);
        let seq = ran(&mut state, edit::move_to("a", Bucket::Next, None));
        // The watcher sees the write before the CLI answers.
        state.update(Msg::FileChanged(vec!["items/a.md".into(), "README.md".into()]));
        assert!(!state.changed);
        state.update(Msg::WriteDone {
            seq,
            status: Some(0),
            result: Ok(written("a", &["items/a.md"])),
        });
        assert!(!state.changed);
        // ... and after it, until the load it started lands.
        state.update(Msg::FileChanged(vec!["items/a.md".into()]));
        assert!(!state.changed);
        state.update(Msg::FileChanged(vec!["items/b.md".into()]));
        assert!(state.changed);
        done(&mut state, 2, Ok(snapshot(&["a"])));
        state.update(Msg::FileChanged(vec!["items/a.md".into()]));
        assert!(state.changed_files.contains("items/a.md"));
    }

    #[test]
    fn a_load_issued_before_the_edit_returned_keeps_its_writes_ours() {
        let mut state = loaded(&["a"]);
        state.update(Msg::Reload); // generation 2, still running
        let seq = ran(&mut state, edit::move_to("a", Bucket::Next, None));
        state.update(Msg::WriteDone {
            seq,
            status: Some(0),
            result: Ok(written("a", &["items/a.md"])),
        }); // generation 3
        done(&mut state, 2, Ok(snapshot(&["a"]))); // stale, dropped
        state.update(Msg::FileChanged(vec!["items/a.md".into()]));
        assert!(!state.changed);
    }

    #[test]
    fn a_split_selects_the_new_item_once_it_loads() {
        let mut state = loaded(&["a", "b"]);
        let seq = ran(&mut state, edit::split("a", "a2", "A two"));
        let mut result = written("a", &["items/a2.md"]);
        result.changes.push(edit::Change {
            id: Some("a2".into()),
            change: "created".into(),
            ..edit::Change::default()
        });
        state.update(Msg::WriteDone {
            seq,
            status: Some(0),
            result: Ok(result),
        });
        done(&mut state, 2, Ok(snapshot(&["a", "a2", "b"])));
        assert_eq!(state.selected.as_deref(), Some("a2"));
    }

    #[test]
    fn dry_runs_go_three_at_a_time_and_stale_ones_are_dropped() {
        let mut state = loaded(&["a", "b", "c", "d", "e"]);
        let writes: Vec<Write> = ["b", "c", "d", "e"].iter().map(|o| edit::rank_above("a", o)).collect();
        let effects = state.update(Msg::Probe(writes.clone()));
        assert_eq!(effects.len(), PROBES_AT_ONCE);
        let Effect::Probe { epoch, .. } = effects[0].clone() else {
            panic!()
        };
        let next = state.update(Msg::ProbeDone {
            epoch,
            key: writes[0].key(),
            result: Err(refused()),
        });
        assert!(matches!(next.as_slice(), [Effect::Probe { write, .. }] if *write == writes[3]));
        assert!(matches!(state.probes.get(&writes[0].key()), Some(Probe::Refused(_))));
        state.update(Msg::EndProbes);
        state.update(Msg::ProbeDone {
            epoch,
            key: writes[1].key(),
            result: Ok(Done::default()),
        });
        assert!(state.probes.is_empty());
    }

    #[test]
    fn edits_are_off_until_the_roadmap_loads() {
        let (state, _) = State::new(Some(dir()));
        assert_eq!(state.edit_blocker(false).as_deref(), Some("The roadmap isn't loaded"));
    }

    #[test]
    fn edits_are_off_for_archived_items_and_old_clis() {
        let mut state = loaded(&["a"]);
        assert_eq!(
            state.edit_blocker(true).as_deref(),
            Some("Archived items are read-only")
        );
        assert!(state.edit_blocker(false).unwrap().contains("needs roadmap 3.1.0"));
        state.snapshot.as_mut().unwrap().version = "3.1.0".into();
        assert_eq!(state.edit_blocker(false), None);
    }

    fn checked(version: &str) -> State {
        let (mut state, _) = State::new(Some(dir()));
        let mut s = snapshot(&["a"]);
        s.version = version.into();
        done(&mut state, 1, Ok(s));
        state
    }

    fn check_problem(path: &str) -> CheckProblem {
        CheckProblem {
            rule: "links".into(),
            message: "links to nope.md".into(),
            path: Some(path.into()),
            ..CheckProblem::default()
        }
    }

    #[test]
    fn check_answers_its_own_load_and_a_stale_one_is_dropped() {
        let mut state = checked("3.1.0");
        let effects = state.update(Msg::Reload);
        assert!(matches!(
            effects.as_slice(),
            [
                Effect::Export { generation: 2, .. },
                Effect::Check { generation: 2, .. }
            ]
        ));
        // Generation 1's answer arrives late.
        state.update(Msg::CheckDone {
            generation: 1,
            result: Ok(vec![check_problem("items/a.md")]),
        });
        assert!(state.checking);
        assert_eq!(state.check_problems(), []);
        state.update(Msg::CheckDone {
            generation: 2,
            result: Ok(vec![check_problem("items/a.md")]),
        });
        assert!(!state.checking);
        assert_eq!(state.check_problems().len(), 1);
        // The next load keeps it, greyed, until its own answer.
        state.update(Msg::Reload);
        assert!(state.checking);
        assert_eq!(state.check_problems().len(), 1);
    }

    #[test]
    fn a_cli_older_than_3_1_0_isnt_asked_and_its_first_answer_is_dropped() {
        let mut state = checked("3.0.0");
        assert!(!state.checking);
        state.update(Msg::CheckDone {
            generation: 1,
            result: Err(no_json()),
        });
        assert_eq!(state.check, None);
        assert_eq!(
            state.check_gate().as_deref(),
            Some("check needs roadmap 3.1.0 or later")
        );
        let effects = state.update(Msg::Reload);
        assert!(matches!(effects.as_slice(), [Effect::Export { .. }]));
    }

    #[test]
    fn a_load_without_json_drops_the_checks_answer_whichever_comes_first() {
        // The load fails first, then check's own non-answer arrives.
        let (mut state, _) = State::new(Some(dir()));
        assert!(state.checking);
        done(&mut state, 1, Err(no_json()));
        assert!(!state.checking);
        state.update(Msg::CheckDone {
            generation: 1,
            result: Err(no_json()),
        });
        assert_eq!(state.check, None);
        assert!(state.problem.is_some());
        // Check answers first.
        let (mut state, _) = State::new(Some(dir()));
        state.update(Msg::CheckDone {
            generation: 1,
            result: Err(no_json()),
        });
        done(&mut state, 1, Err(no_json()));
        assert_eq!(state.check, None);
    }

    #[test]
    fn a_check_that_fails_keeps_the_snapshot_and_has_no_problems() {
        let mut state = checked("3.1.0");
        state.update(Msg::CheckDone {
            generation: 1,
            result: Err(no_json()),
        });
        assert!(state.snapshot.is_some());
        assert_eq!(state.problem, None);
        assert!(matches!(state.check, Some(Err(_))));
        assert_eq!(state.check_problems(), []);
    }

    #[test]
    fn a_rows_problems_tag_it_by_path() {
        let mut state = checked("3.1.0");
        state.update(Msg::CheckDone {
            generation: 1,
            result: Ok(vec![check_problem("items/a.md")]),
        });
        let q = state.queue();
        let tags: Vec<_> = q
            .rows
            .iter()
            .filter_map(|r| match &r.kind {
                RowKind::Item(item) => Some(item.tags.iter().map(|t| t.text.clone()).collect::<Vec<_>>()),
                _ => None,
            })
            .collect();
        assert_eq!(tags, [vec!["problem".to_string()]]);
    }
}
