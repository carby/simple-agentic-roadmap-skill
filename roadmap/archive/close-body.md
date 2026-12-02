+++
id = "close-body"
title = "close takes a reason, and writes the closing paragraph itself"
filed = 2026-11-25
milestone = ["gui-edit"]
updated = 2026-12-02
closed = 2026-12-02
outcome = "shipped"
shipped_as = "#52"
reason = "changed"
+++

Decided in [gui-breakdown](../archive/gui-breakdown.md) (2026-11-12): an agent had to edit an item's prose by hand before closing it, because the archive is append-only and the reasoning can't be added afterwards. Nothing made it do so, and the GUI's close dialog would have had to write the prose itself. The answer then was a required `--body` text.

**2026-12-02:** reshaped with the product owner. An item closes in one of a finite set of ways, so `close` names them as a closed, typed set of reasons rather than taking an opaque text. The archive bore it out: its 36 entries ended as shipped as planned, shipped with the work changing things, shipped in part with the rest handed on, declined as not worth it, and declined as ruled out.

What changes:
- `close --reason <reason>`, where each reason implies the outcome. Shipped: `completed` (the default), `as-planned`, `changed`. Declined: `rejected` (the default), `not-worth-it`, `superseded` (`--by <id>`), `obsolete`. The outcomes keep their stored values, `shipped` and `declined`, and no reason shares an outcome's name. `Outcome` and `Reason` are closed types, and each reason's spec sits in a table the compiler holds exhaustive.
- "In part" is not a reason but `--rest <id>`, which goes with any of them: the open item that carries on the rest.
- `close` appends a dated paragraph saying what happened, then `--note`, which the reasons that can't speak for themselves require. `--note -` reads stdin. Items are named by id there, and done.md, which is regenerated, links them.
- The archive records `reason` (only when it isn't the outcome's default), `superseded_by` and `continued_in`, and a `[reason]` rule checks their shape. `export` gives every archived item its `reason`, and done.md says why each one closed.
- `close --outcome shipped|declined` keeps working with its outcome's default reason, and writes what it always wrote. A bare `close <id>` stays an error, so a forgotten flag never declines shipped work. Nothing breaks, so this ships as a minor, with an upgrade note: a non-default reason writes fields an older CLI rejects.
- SKILL.md's close workflow passes `--reason` and `--note` instead of telling agents to edit the prose by hand.

Done when `close` takes the reasons, `--rest` and `--note` as above, writes the paragraph and the fields, the old `--outcome` calls still pass their tests, done.md and `export` give the reason, SKILL.md and conventions.md say so, and tests cover each.

**2026-12-02: shipped in #52, changed from the plan.** Planned as a required --body text; it shipped as a closed, typed set of reasons that imply the outcome, with --rest for work handed on and --note for what a reason can't say itself. Old --outcome calls keep working, so it is a minor release, not 4.0.0.
