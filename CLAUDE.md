### Roadmap

The roadmap lives in `roadmap/` and is managed with the `roadmap` skill. This
repo *is* that skill, so `.claude/skills/roadmap` symlinks to the working copy
in `cli/` (`SKILL.md`, `references/`, `assets/`) instead of being installed
from the package: changes are dogfooded as they are made. `.claude/skills/` is
gitignored; run `npm run dogfood` in `cli/` once per clone to create the links. Use
`/roadmap` for any change to it. If the skill isn't available, stop and tell
the user. Don't edit `roadmap/items/` or `roadmap/archive/` by hand without it.
Verify with `node cli/bin/roadmap.js check` from the repo root (after
`npm run build` in `cli/`); the bin is this working copy's, as the skill is.

### Layout

This is a monorepo: the CLI and the skill in `cli/` (run npm there), the GUI
in `gui/`, and `action.yml` and `roadmap/` at the root. The CLI's own
instructions are in `cli/CONTRIBUTING.md`.

### Workflow

Work goes through two phases, usually in different sessions. The user signs
off at three points, marked **Signoff**: stop there and wait for a yes. This
section is the standing request to use subagents for the steps that name one.

**Filing a roadmap item**

1. Explore the idea with the user: what is wrong, why it matters, what done
   looks like. Search `done.md` and `decisions.md` first.
2. Once the user agrees on the item and its bucket, write it with `/roadmap`.
3. Hand it to a fresh agent to review. It reports findings and edits nothing.
4. Bring the findings to the user, with what you suggest changing.
   **Signoff:** the user settles the final item.

**Implementing a roadmap item**

1. Write a plan.
2. Have it reviewed by an expert in what it touches: a devops agent for CI or
   releases, an architect for architecture, an SEO expert for SEO. Use one per
   area if it spans several. If no such agent type exists, give a
   general-purpose agent that role in its prompt.
3. Work the review into the plan and give the user the finished plan, noting
   any finding you didn't follow. **Signoff:** usually a quick OK, but wait
   for it.
4. Hand the implementation to agents on a cheaper model, in parallel where the
   parts don't touch the same files. Give each the plan and the item: they
   start without this conversation.
5. Hand the finished diff to the same kinds of expert as in step 2. Get what
   they find fixed, and run the tests.
6. Bring the user the finished diff, with what the experts found and what was
   fixed. **Signoff.**
7. Hand it to CI: push the branch and open a pull request, with the item
   closed in that same branch.
