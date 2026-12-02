+++
id = "gui-check-panel"
title = "Show check problems in the GUI"
filed = 2026-11-25
milestone = ["gui-edit"]
depends_on = ["json-write-results", "gui-item-page"]
updated = 2026-12-02
closed = 2026-12-02
outcome = "shipped"
shipped_as = "#53"
reason = "changed"
+++

Showing `check` problems in the GUI, as the notes in [gui-breakdown](../archive/gui-breakdown.md) settle it, from `check --json` ([json-write-results](../archive/json-write-results.md)).

- An item's own problems show as a red band between its header and its graph on the item page, and as a mark on its queue row.
- While check reports problems, the queue gets a Check panel on the right, about 300px, listing all of them, including those that belong to no row. It closes again when they're fixed.
- "check: n problems" in the status bar focuses the panel from anywhere.

Done when a roadmap with problems of each kind (an item's own, and one that belongs to no row) shows them as above, and a clean one shows nothing.

**2026-12-02: shipped in #53, changed from the plan.** Shipped as planned in its notes, with additions from a UX review: the panel groups problems by file, takes its own keys and keeps its place across reloads; F8 opens it; Hide folds it to a tab instead of closing it; the status bar says check is clean, running or didn't run, rather than nothing; the band shows three problems until expanded. Checked by hand against a 3.1.0 CLI on 2026-12-02.
