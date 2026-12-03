//! `check`'s problems, as the Check panel, the queue's rows and the item
//! page show them. They are matched to items by path, as docs/json.md says
//! to: an `id` is a convenience, and a broken file may have none.

use std::collections::BTreeMap;

use crate::cli::RefusalProblem;
use crate::snapshot::Snapshot;

/// One problem `check --json` reported.
pub type CheckProblem = RefusalProblem;

/// A problem's identity across reloads, so the panel keeps its place.
pub fn key(p: &CheckProblem) -> String {
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}",
        p.path.as_deref().unwrap_or(""),
        p.rule,
        p.line.map(|l| l.to_string()).unwrap_or_default(),
        p.message
    )
}

/// "1 problem", "3 problems".
pub fn count(n: usize) -> String {
    if n == 1 {
        "1 problem".into()
    } else {
        format!("{n} problems")
    }
}

/// "[links] L9 links to 'nope.md', which does not exist": the CLI's words,
/// with the rule as its literal tag.
pub fn line(p: &CheckProblem) -> String {
    match p.line {
        Some(l) => format!("[{}] L{l} {}", p.rule, p.message),
        None => format!("[{}] {}", p.rule, p.message),
    }
}

/// What a rule tag checks, from cli/docs/rule-tags.md. It explains the
/// rule; it never suggests a fix.
pub fn meaning(rule: &str) -> &'static str {
    match rule {
        "frontmatter" | "schema" => "the item's +++ header is missing or broken, or has missing or unknown fields",
        "bucket" => "the item's fields don't fit its bucket",
        "depends" => "a dependency or milestone doesn't exist, was declined, or doesn't come first",
        "supersedes" => "supersedes names something other than a declined archived item",
        "reason" => "an archived item's reason doesn't fit its outcome",
        "rank" => "a duplicate rank",
        "dates" => "a quoted date",
        "ids" => "an id used twice",
        "body" => "the item has no prose",
        "refs" | "links" => "a ref or a relative link points at a file that doesn't exist",
        "generated" => "the lists in README.md or done.md are out of date",
        "append-only" => "an archived entry or a logged decision was changed or deleted",
        "config" => "roadmap.toml is invalid",
        _ => "a rule this GUI doesn't know",
    }
}

/// The problems on one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub path: String,
    /// The item it holds, when the snapshot has one: it has a page to open.
    pub id: Option<String>,
    /// "id: title", or the path for a file with no item.
    pub heading: String,
    /// By line, the ones with no line first.
    pub problems: Vec<CheckProblem>,
}

/// Every problem, grouped by file: the roadmap's own files first (README.md,
/// roadmap.toml), then item files with no item in the snapshot (unreadable
/// ones), then open items in queue order, then archived ones.
pub fn groups(problems: &[CheckProblem], snapshot: &Snapshot) -> Vec<Group> {
    let mut by_path: BTreeMap<String, Vec<CheckProblem>> = BTreeMap::new();
    for p in problems {
        by_path
            .entry(p.path.clone().unwrap_or_default())
            .or_default()
            .push(p.clone());
    }
    let open = snapshot.items.iter().enumerate().map(|(i, item)| (item, 2, i));
    let archived = snapshot.archived.iter().enumerate().map(|(i, item)| (item, 3, i));
    let known: BTreeMap<&str, (&crate::snapshot::Item, usize, usize)> = open
        .chain(archived)
        .map(|(item, tier, i)| (item.path.as_str(), (item, tier, i)))
        .collect();
    let mut groups: Vec<((usize, usize), Group)> = by_path
        .into_iter()
        .map(|(path, mut problems)| {
            problems.sort_by_key(|p| p.line);
            let (order, id, heading) = match known.get(path.as_str()) {
                Some((item, tier, i)) => (
                    (*tier, *i),
                    Some(item.id.clone()),
                    format!("{}: {}", item.id, item.title()),
                ),
                None if path.starts_with("items/") || path.starts_with("archive/") => ((1, 0), None, path.clone()),
                None => ((0, 0), None, path.clone()),
            };
            (
                order,
                Group {
                    path,
                    id,
                    heading,
                    problems,
                },
            )
        })
        .collect();
    groups.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.path.cmp(&b.1.path)));
    groups.into_iter().map(|(_, g)| g).collect()
}

/// Each file's problems as lines, for the queue's tags and the strip.
pub fn by_path(problems: &[CheckProblem]) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in problems {
        if let Some(path) = &p.path {
            out.entry(path.clone()).or_default().push(line(p));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::Item;

    fn problem(path: Option<&str>, rule: &str, line: Option<u32>) -> CheckProblem {
        CheckProblem {
            rule: rule.into(),
            message: format!("{rule} broke"),
            path: path.map(String::from),
            id: None,
            ids: vec![],
            line,
        }
    }

    fn item(id: &str, archived: bool) -> Item {
        let dir = if archived { "archive" } else { "items" };
        Item {
            id: id.into(),
            path: format!("{dir}/{id}.md"),
            archived,
            frontmatter: serde_json::json!({"title": format!("Title {id}")}),
            ..Item::default()
        }
    }

    #[test]
    fn groups_put_the_roadmap_first_then_unreadable_then_the_queue_then_the_archive() {
        let snapshot = Snapshot {
            items: vec![item("b", false), item("a", false)],
            archived: vec![item("z", true)],
            ..Snapshot::default()
        };
        let problems = [
            problem(Some("archive/z.md"), "reason", None),
            problem(Some("items/a.md"), "links", Some(9)),
            problem(Some("items/a.md"), "body", None),
            problem(Some("items/b.md"), "bucket", None),
            problem(Some("items/broken.md"), "frontmatter", Some(1)),
            problem(Some("README.md"), "generated", None),
        ];
        let groups = groups(&problems, &snapshot);
        let order: Vec<&str> = groups.iter().map(|g| g.heading.as_str()).collect();
        assert_eq!(
            order,
            ["README.md", "items/broken.md", "b: Title b", "a: Title a", "z: Title z"]
        );
        assert_eq!(groups[1].id, None);
        assert_eq!(groups[3].id.as_deref(), Some("a"));
        let lines: Vec<Option<u32>> = groups[3].problems.iter().map(|p| p.line).collect();
        assert_eq!(lines, [None, Some(9)]);
    }

    #[test]
    fn a_line_keeps_the_rule_tag_and_the_words() {
        assert_eq!(
            line(&problem(Some("items/a.md"), "links", Some(9))),
            "[links] L9 links broke"
        );
        assert_eq!(line(&problem(None, "config", None)), "[config] config broke");
        assert_eq!(count(1), "1 problem");
        assert_eq!(count(2), "2 problems");
    }

    #[test]
    fn a_key_tells_problems_apart_by_path_rule_line_and_message() {
        let a = problem(Some("items/a.md"), "links", Some(9));
        let mut b = a.clone();
        assert_eq!(key(&a), key(&b));
        b.line = Some(10);
        assert_ne!(key(&a), key(&b));
    }

    /// The real CLI, when ROADMAP_CLI names it: the check-problems fixture
    /// has a problem of each kind, one group per file, and this repo's
    /// roadmap has none.
    #[test]
    fn the_real_cli_checks_the_fixture() {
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
        let dir = gui.join("tests/fixtures/check-problems/roadmap");
        let snapshot = crate::cli::export(&cli, &dir, crate::cli::TIMEOUT).unwrap();
        let problems = crate::cli::check(&cli, &dir, crate::cli::TIMEOUT).unwrap();
        let shown: Vec<(String, Option<String>, Vec<String>)> = groups(&problems, &snapshot)
            .into_iter()
            .map(|g| (g.path, g.id, g.problems.iter().map(|p| p.rule.clone()).collect()))
            .collect();
        let group =
            |path: &str, id: Option<&str>, rule: &str| (path.to_string(), id.map(String::from), vec![rule.to_string()]);
        assert_eq!(
            shown,
            [
                group("README.md", None, "generated"),
                group("items/unreadable.md", None, "frontmatter"),
                group("items/broken-link.md", Some("broken-link"), "links"),
                group("items/bad-bucket.md", Some("bad-bucket"), "bucket"),
            ]
        );
        let clean = crate::cli::check(&cli, &gui.join("../roadmap"), crate::cli::TIMEOUT).unwrap();
        assert_eq!(clean, vec![]);
    }
}
