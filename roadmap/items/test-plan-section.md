+++
id = "test-plan-section"
title = "A test plan section in every item, to prompt test-first work"
bucket = "now"
rank = 14
filed = 2026-12-29
depends_on = ["closing-checklist"]

[refs]
files = ["cli/src/commands.ts", "cli/src/model.ts", "cli/src/rules.ts", "cli/SKILL.md", "cli/references/conventions.md", "CLAUDE.md"]
+++

An item says what done looks like, but not how anyone will know. `new` leaves a one-line hint, "what is wrong, why it matters, and what done looks like", and nothing mentions tests. Of the first six items in Now on 2026-12-29, three mention tests, each in its own way. So tests are thought of when the code is already written, if at all, and they then tend to confirm what the code does instead of what was wanted.

Every item should have a standard section for its test plan. It prompts people and agents to work test-first (TDD): decide what will prove the item, write those tests, see them fail, and then write the code.

"Done when" says what should be true. The test plan says how we will know:

```markdown
## Test plan
- [ ] picking a folder closes the dialog (UI)
- [ ] cancelling the picker keeps the typed path (UI)
- [ ] opening a typed path still works (UI, guard)
- [ ] the system picker on Windows (by hand)
```

The shape agreed on 2026-12-29:
- **It prompts, and never blocks.** `check` doesn't require the section, or every roadmap out there would fail after an upgrade. `new` writes it, the skill fills it in together with the person, and `review` lists the items in Now that lack it.
- **It is filled in by the time an item is in Now.** An item in Later is often too undecided to say what to test.
- **It lists behaviours to prove, and how each is proven:** the level that the repo's test plan names, such as `(unit)` or `(UI)`, else `(automated)`, or `(by hand)`. Test files, function names and steps are an implementation plan, which is too fine a detail for an item, as the 2026-10-23 decision in [decisions.md](../decisions.md) has it.
- **Each thing is said once.** Behaviour that a test or a check by hand proves goes in the test plan. "Done when" keeps the outcome in a sentence, and the points that no test proves, such as docs. What is discovered later goes in whichever list it belongs to.
- **Its lines are checkboxes,** so [closing-checklist](closing-checklist.md) shows them in its pane, and the item can't close as completed while one is unticked:
  - a test of new behaviour is ticked once it has been seen to fail without the change and to pass with it.
  - a test of behaviour that must stay the same is marked `guard`, and passes before and after.
  - a check by hand is ticked once someone has made it, with the date.
- **For a bug, the first test reproduces it.**
- **The repo's own test plan guides it, if there is one.** Some repos have a test plan for the whole project, such as trlc-gui's [docs/test-plan.md](https://github.com/carby/trlc-gui/blob/master/docs/test-plan.md), which says what is tested at which level, with which tools and techniques. The item's section follows it, and links to it instead of repeating it. Without one, the repo's existing tests are the guide. Nobody is asked to write one.
- **The agent looks for that plan, not the CLI.** An item may get to Now long after `new` ran, and a CLI that looks in fixed places would miss a monorepo such as this one, where cli/CONTRIBUTING.md and gui/README.md describe the tests.
- **An item with nothing to test says so,** as "Nothing to test:" with the reason, such as a breakdown that only files other items.
- **It ships in 4.0.0,** together with closing-checklist.

Done when the test plan below holds, and:
- the section is defined in references/conventions.md: a heading of any level that reads "Test plan", in any letter case, up to the next heading or dated note. It is empty if only comments are left. The page also says what separates it from "Done when", `gate` and an implementation plan, and no longer says that no schema touches the text.
- SKILL.md has a workflow for implementing an item: read its test plan and the repo's, write the automated tests, see them fail, then write the code.
- SKILL.md has the agent agree the test plan with the person when an item is filed in Now or moved there, and move the lines that belong to the new part when an item is split.
- SKILL.md says where to look for the repo's test plan: first a pointer in CLAUDE.md, AGENTS.md, CONTRIBUTING.md or README.md, then a file named like test-plan or test-strategy at the root, in `docs/`, or in the part of a monorepo that the item touches. With several, the agent takes the one for that part, or asks. It reads the parts on levels and techniques, not always the whole file.
- CLAUDE.md's workflow agrees the test plan when an item is filed, and has the implementing agent report the failing run, and the reviewer take the change out to see the tests fail.
- the CHANGELOG, docs/rule-tags.md, docs/slash-commands.md, docs/checking.md and docs/json.md describe it.
- the open items in Now in this roadmap have the section.

## Test plan

- [ ] `new` and `split` write the section, with a hint in a comment that also says to follow the repo's test plan (automated)
- [ ] `check` refuses an open item with no text but comments and the Test plan section (automated)
- [ ] an archived item, an item with other headings only, and a roadmap from before this pass `check` as they did (automated, guard)
- [ ] `new` and `split` with a `--body` without the section still work, and say that it is missing if the item is in Now (automated)
- [ ] `review` lists an item in Now whose section is missing or empty, also when a dated note follows it, and still exits 0 (automated)
- [ ] `review` doesn't list an item with a line in the section, one that says there is nothing to test, or one in Next or Later (automated)
- [ ] an agent that follows the skill on a small item writes a failing test before the code (by hand)
- [ ] an agent that follows the skill in trlc-gui finds its test plan and chooses a level from it (by hand)
