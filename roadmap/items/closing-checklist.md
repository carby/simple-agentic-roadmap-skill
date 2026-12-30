+++
id = "closing-checklist"
title = "Show what is left before an item can close"
bucket = "now"
rank = 13
filed = 2026-12-29

[refs]
files = ["cli/src/commands.ts", "cli/src/json.ts", "cli/src/rules.ts", "cli/docs/json.md", "cli/SKILL.md", "cli/references/conventions.md", "gui/src/snapshot.rs", "gui/src/page.rs", "gui/src/ui/item.rs"]
+++

An item that has been worked on doesn't show what is left before it can close. Things are discovered along the way, and some checks can only be made after the work has shipped. Today they end up as ad hoc text, often far down in a dated note, where they are easy to miss: the item looks finished when it isn't, or stays open and nobody remembers why.

The item page in the GUI should have a pane that says it plainly. The hard part is where its points come from. "Done when" is a list in some items and a sentence in others, and nothing says which points are met. So the points become a Markdown checklist in the item's text, which the CLI reads and the GUI shows:

```markdown
Done when:
- [x] picking a folder closes the dialog
- [ ] the hand check in the README says so
- [ ] from 2027-01-15: no crash reports since the release
```

Agreed on 2026-12-29:
- **The list holds what must be true before the item can close,** not the steps to get there. The 2026-10-23 decision in [decisions.md](../decisions.md) rules out task lists in items, and that stands: an implementation plan is too fine a detail for a roadmap item, and belongs in an OpenSpec change or a plan.
- **It is no substitute for the blocker system.** Something that blocks the item, such as another item, a milestone or an open question, goes in `depends_on` or `blocked_on`, where `check` keeps the order and the GUI draws it. An open question that turns up during the work moves the item to Later, as today, since only a Later item can have a `blocked_on`. A point is something that has to be true of this item's own work.
- **`gate` stays the one-line condition that the index shows,** and the checklist is the full list. Neither repeats the other.
- **Every checkbox in the item's text is a point,** also in a dated note or nested in another list. Leftovers buried in notes are what the pane is for, so counting only the "Done when" list would miss them.
- **What is discovered later is a new unticked point in the same list,** not only a note further down.
- **A point can have a date,** `from <date>:`, for a check that can't be made before then.
- **`close` holds the list to its word.** It refuses `completed` and `as-planned` while a point is unticked. The way on is to tick it, to hand the rest to another item with `--rest`, or to close as `changed` with a note. With `--rest`, `close` names the unticked points, so that they can be copied to the other item, and they stay unticked in the archive. Declined work isn't affected, and neither is an item without a checklist.
- **An item with a point that can only be met after the work has shipped stays open when its code merges,** and closes once the last point is ticked. Every other item still closes in the same branch as its code.
- **It ships in 4.0.0.** Roadmaps out there already have checkboxes, and `close` will refuse items that it closes today.
- **The CLI reads the list, not the GUI,** since the CLI owns the rules.
- **The queue doesn't show it** for now.

[ci-breakdown](ci-breakdown.md) is an example of where it helps, though it doesn't wait for this: much of what it files can only be confirmed by a real release.

Done when:
- `export` gives an item's points in order, each with its text, whether it is ticked and its date if it has one, documented in docs/json.md. An item without points gives an empty list, so that the GUI can tell it from a CLI too old to give them.
- points are read with any list marker, `[x]` or `[X]`, and with lines that wrap. Checkboxes in code and in HTML comments aren't points.
- `close` refuses as above, also for `--outcome shipped`, with a message of its own that names the points that are left and says the ways on, not that closing would break the roadmap. `--dry-run` and `--json` do the same.
- `check` reports a point that starts with `from YYYY-MM-DD:` where the date doesn't exist. Other text after "from" is just text. It never compares a date with today's.
- `review` lists the unticked points of open items whose date has come.
- the item page has a "Left before closing" pane at the top of the right-hand column, above "Still to land", or above the text in a narrow window. Long points wrap. It shows the unticked points first, those with a date still ahead as waiting until then, and folds the ticked ones into one line, such as "√ 4 done". It says so when everything is done, and when the item has no checklist. A closed item shows the pane only if points were left, as "Left open at close".
- the pane works by keyboard and with a screen reader like the rest of the page, and with a CLI too old to give the points the GUI leaves it out. The checkboxes in the item's text don't look clickable and aren't tab stops.
- SKILL.md, references/conventions.md and the placeholder that `new` writes tell agents to write "Done when" as a checklist, to tick a point once it is met, and to add there what they discover. They say what belongs in `depends_on`, `blocked_on` or `gate` instead, and when an item stays open after its code merges.
- the CHANGELOG's upgrade notes say that `close` refuses an item with unticked checkboxes.
- the open items in Now in this roadmap use it.
