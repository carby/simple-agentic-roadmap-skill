+++
id = "gui-milestones"
title = "The GUI's Milestones tab and milestone page"
filed = 2026-11-25
milestone = ["gui-preview"]
depends_on = ["gui-dependency-graph"]
updated = 2026-11-30
closed = 2026-11-30
outcome = "shipped"
shipped_as = "#49"
+++

The Milestones tab (Ctrl+2) and the milestone page, as the notes in [gui-breakdown](../archive/gui-breakdown.md) settle them.

- The tab shows every declared milestone in date order, as cards that become a list past a few, with a ✓ for a reached one and "late N d" for a passed one.
- Enter on a card, or a milestone chip in the queue or a graph, opens the milestone's page.
- The page uses the header, breadcrumb and graph of the item page ([gui-dependency-graph](../archive/gui-dependency-graph.md)): a graph that runs into the milestone with every item due for it, plus every open item those wait on that isn't due for it, marked as needed first. Items that wait on the milestone show on its right.
- Closed items due for it fold into one "✓ n closed" card: shipped ones count as done, declined ones are greyed out and don't count.
- A progress bar, and the one counting phrase used everywhere: "N due open, N needed first · N closed".
- "Still to land: n", in the order things can land, and the closed ones with their outcome and `shipped_as`.

It reads only what the snapshot from [gui-read-interface](../archive/gui-read-interface.md) carries.

Done when the tab and the page draw this roadmap's milestones, including gui-preview, with every case above.

**2026-11-30:** built, then brought in line with the design canvas after a look at the running app. What it settled:
- Progress counts closed of every item due for the milestone: shipped in green, declined in grey ("2 of 4 due items closed: 1 shipped, 1 declined"). A declined item counts as closed, never as shipped. This replaces "declined ones … don't count" above.
- All the closed items due for a milestone fold into one card in the graph's leftmost column, so their edges still run left to right; the canvas draws it beside the due items.
- The Milestones tab has the canvas's timeline, and its cards list their due items; past six milestones they become a list, which, like the queue, doesn't announce a moved selection to a screen reader.
- The queue's ↑ now flags a dependency on an archived item too, when Show archived or the fold hides it, as the canvas has it. This reverses what [gui-queue](../archive/gui-queue.md) settled.

**2026-11-30:** shipped in #49, with the notes above.
