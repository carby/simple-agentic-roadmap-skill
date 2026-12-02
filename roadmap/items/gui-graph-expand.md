+++
id = "gui-graph-expand"
title = "Rethink how the item page's graph expands and reaches further levels"
bucket = "now"
rank = 9
filed = 2026-12-02
milestone = ["gui-polish"]
+++

Expanding the item page's graph doesn't work well, as the product owner found by hand on 2026-12-02. Enter on "← +3 further up" adds a level in place, as the [gui-breakdown](../archive/gui-breakdown.md) notes settled. But the end column then keeps a "− fewer" card, the old summary box left in the graph, and that card is how you collapse it again. Reaching levels past the pane's left and right edges is also unclear.

A UX review the same day traced it to one cause: the view's depth is drawn as if it were part of the graph. The end column holds controls, not nodes, so it outlives what it summarised. Its recommendation, as a starting point:

- **The first depth change on a page is one history step,** and later ones change that step in place. So Back returns to one level each way, and the next Back leaves the page. This is the owner's idea of relying on Back, bounded so that it can't trap Back or Esc, or fill the breadcrumb with copies of one page.
- **The end card shows every remaining level on its side,** e.g. "← 3 more levels up · 7 items (5 open, 2 ◇)". `[` and `]` still add one level at a time. Focus moves to the nearest new card, and the scroll follows it.
- **The "− fewer" card goes.** Back, or `{` and `}`, take levels away.
- **"+n more in this level" toggles in place,** like the "√ n done" fold, and never touches history.
- **Mouse-only gradient bands on the pane's edges** say how many levels are scrolled out of view ("‹ 2 levels"). The arrows only ever move focus; they never load levels.
- **The first card of each column names its level** for a screen reader ("level 2 up, …").

The alternative it named: no history at all, with fixed steppers on the pane's borders ("‹ level 2 of 5 ›").

Done when the owner has chosen a design and it ships: expanding and collapsing leave no control card in the graph, Back undoes an expansion without taking more than one extra press to leave the page, and the levels beyond the pane's edges can be reached by keyboard and by mouse.
