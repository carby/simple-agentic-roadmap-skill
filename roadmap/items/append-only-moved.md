+++
id = "append-only-moved"
title = "check --base follows a roadmap that was moved or symlinked"
bucket = "now"
rank = 8
filed = 2026-12-29

[refs]
files = ["cli/src/git.ts", "cli/src/pathlib.ts", "cli/docs/rule-tags.md", "cli/docs/checking.md"]
+++

`check --base` can pass a pull request that rewrites or deletes archived entries. CI relies on it to keep the archive and decisions.md append-only. Found on 2026-12-29 in the review of the 3.1.1 security fix; it runs no code.

It works out where the archive is now, with symlinks followed, and looks up that place in the base commit. If the files were moved in the same change, the base has nothing there, so there is nothing to compare, and the check passes without saying so. Tried on 3.1.1, each with an old entry rewritten:

| The change | Reported |
|---|---|
| edits the entry in place | yes |
| moves `roadmap/` and leaves a symlink to it | no, nor when the entry is deleted |
| moves `archive/` and leaves a symlink | no |
| moves `decisions.md` and leaves a symlink | no |
| points a `roadmap/` that was already a symlink at a rewritten copy | no |
| replaces a `roadmap/` that was a symlink with a real folder | no |
| moves one entry and leaves a symlink | yes |
| moves `roadmap/`, and `--dir` names the new place | no |

A deleted entry gets through the same way, once `index` has been run.

All but the last of these gaps need nothing but the pull request. That one needs a change to the CI file too, but it is also what an honest move of the roadmap looks like, and that loses the check for the pull request where it is most useful.

Suggested: look up the path as it is written, not where a symlink leads today. Symlinks inside the repo are followed separately on each side: in the base as the base had them, in the working copy as they are now. The way to the repo's own root can go through a symlink too, as `/tmp` does on macOS, and is followed as today.

To settle in the design:
- **A roadmap that isn't in the base.** It is new, or it was moved together with `--dir`. Suggested: look for an archive elsewhere in the base with the same entries, and if there is none, say that nothing was compared. A first pull request that adds a roadmap must still pass.
- **A repo where `roadmap/`, `archive/` or `decisions.md` has always been a symlink**, to a docs folder for example. It works today and has to go on working, with its real files compared.

[check-missing-dir](check-missing-dir.md) is about another check that passes without looking.

Done when:
- each change in the table is reported, for a rewritten entry and for a deleted one.
- a roadmap moved with its content untouched passes.
- a check that compared nothing still passes, but says so, instead of only "Roadmap OK".
- a roadmap that has always been behind a symlink, or in a repo reached through one, is still checked.
- docs/checking.md and docs/rule-tags.md say what happens when a roadmap moves.

## Test plan

- [ ] the table above, rewritten and deleted, each failing before the fix (automated)
- [ ] a move with nothing changed passes (automated)
- [ ] a new roadmap that the base doesn't have passes, and the output says that nothing was compared (automated)
- [ ] `roadmap/`, `archive/` and `decisions.md` as symlinks in the base too, with an entry changed and unchanged (automated)
- [ ] a symlink to a folder outside the repo fails with a clear message (automated)
- [ ] a repo opened through a symlinked path, a worktree and a subfolder (automated)
