+++
id = "gui-graph-expand"
title = "Rethink how the item page's graph expands and reaches further levels"
filed = 2026-12-02
milestone = ["gui-polish"]
closed = 2026-12-03
outcome = "shipped"
shipped_as = "#54"
reason = "changed"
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

**2026-12-03: shipped in #54, changed from the plan.** The owner chose the history design and refined it by hand over several rounds. Every way of opening the graph is one history step: levels, "+n more" and "√ n done" alike, so one Back returns to the page's default and Forward opens it again. That differs from the recommendation, under which the folds toggled in place: neither fold leaves a card to fold it again, and Back does. An end card opens every level on its side, joined by grey edges to the cards that lead into it. An opened closed fold walks on past its items, so the closed history opens a column at a time. Opening keeps what was already open, the left side opens in place like the right, and the breadcrumb shows the step as one crumb ("x · all up · done shown") that fits beside the queue place. Mouse-only edge bands with a scroll chip mark cut-off columns. Screen-reader level names were left out.
