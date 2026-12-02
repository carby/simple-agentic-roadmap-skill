//! What an edit runs. Every edit is one CLI command, built here and only
//! here, so its arguments are pinned by tests; the CLI decides whether it is
//! allowed, and the GUI shows its answer.

use serde::Deserialize;
use serde_json::Value;

/// The release whose write commands answer in JSON and whose `close` takes
/// a reason. Below it, every edit entry is disabled.
pub const EDITS_FROM: (u64, u64, u64) = (3, 1, 0);

/// Why editing is off for this CLI, or None when it is on.
pub fn version_gate(version: &str) -> Option<String> {
    let (a, b, c) = EDITS_FROM;
    too_old(version).then(|| format!("Editing needs roadmap {a}.{b}.{c} or later; this roadmap runs {version}"))
}

/// Whether `version` is older than 3.1.0, the first release with
/// `check --json` and the JSON write results; one that won't parse is too.
pub fn too_old(version: &str) -> bool {
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|p| p.parse::<u64>().ok());
    let triple = (parts.next().flatten(), parts.next().flatten(), parts.next().flatten());
    match triple {
        (Some(a), Some(b), Some(c)) => (a, b, c) < EDITS_FROM,
        _ => true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bucket {
    Now,
    Next,
    Later,
}

impl Bucket {
    pub const ALL: [Bucket; 3] = [Bucket::Now, Bucket::Next, Bucket::Later];

    pub fn as_str(self) -> &'static str {
        match self {
            Bucket::Now => "now",
            Bucket::Next => "next",
            Bucket::Later => "later",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Bucket::Now => "Now",
            Bucket::Next => "Next",
            Bucket::Later => "Later",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    Shipped,
    Declined,
    /// An outcome this GUI doesn't know.
    #[serde(other)]
    Unknown,
}

/// Why an item closed, as `close --reason` takes it. Each implies its
/// outcome; see the CLI's `REASON_SPECS`, which this mirrors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    Completed,
    AsPlanned,
    Changed,
    Rejected,
    NotWorthIt,
    Superseded,
    Obsolete,
    /// A reason a newer CLI added: shown as its outcome alone.
    #[serde(other)]
    Unknown,
}

/// A close flag a reason needs or takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    As,
    By,
    Note,
}

pub struct ReasonSpec {
    pub outcome: Outcome,
    pub needs: &'static [Field],
    pub takes: &'static [Field],
    /// One line on what it means, for the close dialog.
    pub meaning: &'static str,
}

impl Reason {
    /// Every reason the dialog offers, shipped ones first.
    pub const ALL: [Reason; 7] = [
        Reason::Completed,
        Reason::AsPlanned,
        Reason::Changed,
        Reason::Rejected,
        Reason::NotWorthIt,
        Reason::Superseded,
        Reason::Obsolete,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Completed => "completed",
            Reason::AsPlanned => "as-planned",
            Reason::Changed => "changed",
            Reason::Rejected => "rejected",
            Reason::NotWorthIt => "not-worth-it",
            Reason::Superseded => "superseded",
            Reason::Obsolete => "obsolete",
            Reason::Unknown => "unknown",
        }
    }

    pub fn spec(self) -> ReasonSpec {
        use Field::*;
        let (outcome, needs, takes, meaning): (Outcome, &'static [Field], &'static [Field], &'static str) = match self {
            Reason::Completed => (Outcome::Shipped, &[], &[As, Note], "It shipped; nothing more to say."),
            Reason::AsPlanned => (Outcome::Shipped, &[As], &[Note], "It shipped as the item described it."),
            Reason::Changed => (
                Outcome::Shipped,
                &[As, Note],
                &[],
                "It shipped, but the work changed the plan.",
            ),
            Reason::Rejected => (Outcome::Declined, &[], &[As, Note], "Declined."),
            Reason::NotWorthIt => (
                Outcome::Declined,
                &[Note],
                &[As],
                "Declined: it would cost more than it gives.",
            ),
            Reason::Superseded => (
                Outcome::Declined,
                &[By],
                &[As, Note],
                "Declined: another item does it instead.",
            ),
            Reason::Obsolete => (Outcome::Declined, &[Note], &[As], "Declined: it is no longer needed."),
            Reason::Unknown => (Outcome::Unknown, &[], &[], ""),
        };
        ReasonSpec {
            outcome,
            needs,
            takes,
            meaning,
        }
    }

    pub fn needs(self, field: Field) -> bool {
        self.spec().needs.contains(&field)
    }

    pub fn takes(self, field: Field) -> bool {
        let spec = self.spec();
        spec.needs.contains(&field) || spec.takes.contains(&field)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Move,
    Split,
    Close,
}

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Move => "Move",
            Kind::Split => "Split",
            Kind::Close => "Close",
        }
    }

    pub fn running(self) -> &'static str {
        match self {
            Kind::Move => "Moving…",
            Kind::Split => "Splitting…",
            Kind::Close => "Closing…",
        }
    }
}

/// One CLI command that edits the roadmap. `args` leave out `--dir` and
/// `--json`, which the runner adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Write {
    pub kind: Kind,
    /// The item it edits.
    pub id: String,
    pub args: Vec<String>,
    /// What goes in on stdin: the close note, for `--note -`.
    pub stdin: Option<String>,
}

impl Write {
    /// The command as a person would type it from the repo root.
    pub fn command(&self) -> String {
        let words = self.args.iter().map(|a| shell_words::quote(a).into_owned());
        std::iter::once("roadmap".to_string())
            .chain(words)
            .chain(std::iter::once("--json".to_string()))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The same command, with `--dry-run`.
    pub fn dry_run(&self) -> Write {
        let mut probe = self.clone();
        probe.args.push("--dry-run".into());
        probe
    }

    /// What tells two commands apart, stdin included.
    pub fn key(&self) -> String {
        format!("{}\n{}", self.args.join("\u{1f}"), self.stdin.as_deref().unwrap_or(""))
    }
}

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// `move <id> --bucket <bucket>`, with `--blocked-on` for Later.
pub fn move_to(id: &str, bucket: Bucket, blocked_on: Option<&str>) -> Write {
    let mut a = args(&["move", id, "--bucket", bucket.as_str()]);
    if let Some(question) = blocked_on {
        a.extend(args(&["--blocked-on", question.trim()]));
    }
    Write {
        kind: Kind::Move,
        id: id.into(),
        args: a,
        stdin: None,
    }
}

/// `move <id> --above <other>`, which also takes the other's bucket.
pub fn rank_above(id: &str, other: &str) -> Write {
    Write {
        kind: Kind::Move,
        id: id.into(),
        args: args(&["move", id, "--above", other]),
        stdin: None,
    }
}

/// `split <id> <new-id> --title <title>`.
pub fn split(id: &str, new_id: &str, title: &str) -> Write {
    Write {
        kind: Kind::Split,
        id: id.into(),
        args: args(&["split", id, new_id.trim(), "--title", title.trim()]),
        stdin: None,
    }
}

/// What the close dialog collects. Values for fields the reason doesn't take
/// are kept, so switching back restores them, but never passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseForm {
    pub reason: Reason,
    pub shipped_as: String,
    pub by: String,
    pub note: String,
    pub rest: String,
}

impl Default for CloseForm {
    fn default() -> Self {
        CloseForm {
            reason: Reason::Completed,
            shipped_as: String::new(),
            by: String::new(),
            note: String::new(),
            rest: String::new(),
        }
    }
}

impl CloseForm {
    fn value(&self, field: Field) -> &str {
        match field {
            Field::As => self.shipped_as.trim(),
            Field::By => self.by.trim(),
            Field::Note => self.note.trim(),
        }
    }

    /// The first field the reason needs that is still empty.
    pub fn missing(&self) -> Option<Field> {
        self.reason
            .spec()
            .needs
            .iter()
            .copied()
            .find(|f| self.value(*f).is_empty())
    }

    /// `close <id> --reason <r>` with the fields the reason takes; the note
    /// goes in on stdin.
    pub fn write(&self, id: &str) -> Write {
        let mut a = args(&["close", id, "--reason", self.reason.as_str()]);
        let mut stdin = None;
        for field in [Field::As, Field::By] {
            let value = self.value(field);
            if self.reason.takes(field) && !value.is_empty() {
                let flag = if field == Field::As { "--as" } else { "--by" };
                a.extend(args(&[flag, value]));
            }
        }
        if self.reason.takes(Field::Note) && !self.value(Field::Note).is_empty() {
            a.extend(args(&["--note", "-"]));
            stdin = Some(self.value(Field::Note).to_string());
        }
        if !self.rest.trim().is_empty() {
            a.extend(args(&["--rest", self.rest.trim()]));
        }
        Write {
            kind: Kind::Close,
            id: id.into(),
            args: a,
            stdin,
        }
    }
}

/// A place in the queue, as a write result gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Place {
    pub bucket: String,
    pub rank: i64,
}

impl Place {
    pub fn text(&self) -> String {
        let mut b = self.bucket.chars();
        let bucket: String = b
            .next()
            .map(|c| c.to_uppercase().chain(b).collect())
            .unwrap_or_default();
        format!("{bucket}·{}", self.rank)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Change {
    pub id: Option<String>,
    pub change: String,
    pub path: Option<String>,
    pub before: Option<Place>,
    pub after: Option<Place>,
    pub paragraph: Option<String>,
}

/// What a write (or a dry run) did, or would do.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Done {
    pub command: String,
    pub dry_run: bool,
    pub lines: Vec<String>,
    pub changes: Vec<Change>,
    pub written: Vec<String>,
    pub removed: Vec<String>,
    pub warnings: Vec<String>,
}

impl Done {
    pub fn parse(doc: Value) -> Result<Done, String> {
        serde_json::from_value(doc).map_err(|e| e.to_string())
    }

    /// The change to `id` of the given kind.
    pub fn change(&self, kind: &str) -> Option<&Change> {
        self.changes.iter().find(|c| c.change == kind)
    }

    /// The status bar's line once it has run: the CLI's own words, plus, for
    /// a move, where the item came from, so it can be put back by hand.
    pub fn summary(&self) -> String {
        if let Some(moved) = self.change("moved")
            && let (Some(id), Some(before), Some(after)) = (&moved.id, &moved.before, &moved.after)
        {
            return format!("Moved {id} to {} (was {})", after.text(), before.text());
        }
        if let Some(created) = self.change("created")
            && let (Some(id), Some(after)) = (&created.id, &created.after)
        {
            return format!("Split {id} off at {}: write its prose in an editor", after.text());
        }
        // "Closed x as declined (superseded): <path>." without the path.
        let line = self.lines.last().cloned().unwrap_or_default();
        match (self.change("closed"), line.split_once(": ")) {
            (Some(_), Some((what, _))) => what.to_string(),
            _ => line,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_gate_opens_at_3_1_0() {
        assert!(version_gate("3.1.0").is_none());
        assert!(version_gate("3.10.2").is_none());
        assert!(version_gate("4.0.0-rc.1").is_none());
        assert_eq!(
            version_gate("3.0.0").as_deref(),
            Some("Editing needs roadmap 3.1.0 or later; this roadmap runs 3.0.0")
        );
        assert!(version_gate("").is_some());
    }

    #[test]
    fn each_builder_pins_its_arguments() {
        assert_eq!(
            move_to("a", Bucket::Next, None).command(),
            "roadmap move a --bucket next --json"
        );
        assert_eq!(
            move_to("a", Bucket::Later, Some(" which way? ")).args,
            ["move", "a", "--bucket", "later", "--blocked-on", "which way?"]
        );
        assert_eq!(rank_above("a", "b").args, ["move", "a", "--above", "b"]);
        assert_eq!(
            split("a", "a-two", "The second part").command(),
            "roadmap split a a-two --title 'The second part' --json"
        );
        assert_eq!(rank_above("a", "b").dry_run().args.last().unwrap(), "--dry-run");
    }

    #[test]
    fn a_close_passes_only_what_its_reason_takes_and_the_note_on_stdin() {
        let mut form = CloseForm {
            shipped_as: "#52".into(),
            by: "b".into(),
            note: "  Smaller than planned.\n\nSecond.  ".into(),
            rest: String::new(),
            reason: Reason::Changed,
        };
        let w = form.write("a");
        assert_eq!(
            w.args,
            ["close", "a", "--reason", "changed", "--as", "#52", "--note", "-"]
        );
        assert_eq!(w.stdin.as_deref(), Some("Smaller than planned.\n\nSecond."));

        form.reason = Reason::Superseded;
        form.rest = "c".into();
        let w = form.write("a");
        assert_eq!(
            w.args,
            [
                "close",
                "a",
                "--reason",
                "superseded",
                "--as",
                "#52",
                "--by",
                "b",
                "--note",
                "-",
                "--rest",
                "c"
            ]
        );

        form.reason = Reason::NotWorthIt;
        form.note.clear();
        assert_eq!(form.missing(), Some(Field::Note));
        assert_eq!(CloseForm::default().missing(), None);
        assert_eq!(
            CloseForm::default().write("a").args,
            ["close", "a", "--reason", "completed"]
        );
    }

    #[test]
    fn every_reason_is_offered_and_none_needs_and_takes_a_field() {
        for r in Reason::ALL {
            let spec = r.spec();
            assert_ne!(spec.outcome, Outcome::Unknown, "{r:?}");
            assert!(spec.needs.iter().all(|f| !spec.takes.contains(f)), "{r:?}");
        }
    }

    #[test]
    fn an_unknown_reason_or_outcome_falls_back() {
        let r: Reason = serde_json::from_value(json!("handed-over")).unwrap();
        assert_eq!(r, Reason::Unknown);
        let r: Reason = serde_json::from_value(json!("not-worth-it")).unwrap();
        assert_eq!(r, Reason::NotWorthIt);
        let o: Outcome = serde_json::from_value(json!("lost")).unwrap();
        assert_eq!(o, Outcome::Unknown);
    }

    #[test]
    fn a_move_summary_says_where_it_came_from() {
        let done = Done::parse(json!({
            "schema": 1, "ok": true, "warnings": [], "command": "move", "id": "a", "dry_run": false,
            "lines": ["Moved a to next."],
            "changes": [{"id": "a", "change": "moved", "path": "items/a.md",
                         "before": {"bucket": "now", "rank": 3}, "after": {"bucket": "next", "rank": 1}, "unblocked": false}],
            "written": ["items/a.md", "README.md"], "removed": []
        }))
        .unwrap();
        assert_eq!(done.summary(), "Moved a to Next·1 (was Now·3)");
    }

    #[test]
    fn split_and_close_summaries_leave_out_paths() {
        let closed = Done::parse(json!({
            "lines": ["Closed a as shipped (changed): /r/roadmap/archive/a.md."],
            "changes": [{"id": "a", "change": "closed", "before": {"bucket": "now", "rank": 1}, "after": null}]
        }))
        .unwrap();
        assert_eq!(closed.summary(), "Closed a as shipped (changed)");
        let split = Done::parse(json!({
            "lines": ["/r/roadmap/items/b.md's body is a placeholder"],
            "changes": [{"id": "b", "change": "created", "before": null, "after": {"bucket": "next", "rank": 7}}]
        }))
        .unwrap();
        assert_eq!(split.summary(), "Split b off at Next·7: write its prose in an editor");
    }
}
