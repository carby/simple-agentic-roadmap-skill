+++
id = "browse-closes-dialog"
title = "Close the Open folder dialog once Browse… has picked a folder"
filed = 2026-12-29
milestone = ["gui-polish"]
closed = 2026-12-30
outcome = "shipped"
shipped_as = "#82"
reason = "changed"

[refs]
files = ["gui/src/app.rs", "gui/src/ui/mod.rs", "gui/README.md"]
+++

Picking a folder through Browse… in the GUI opens it, but leaves the Open folder dialog on top of the roadmap that just opened. It has to be closed by hand, and until then it blocks the keyboard shortcuts. Reported on 2026-12-29 against GUI 0.3.0.

Open and Cancel close the dialog in gui/src/app.rs. Browse… runs the system picker on its own thread and sends the folder back as a message, and nothing closes the dialog when that arrives. Keeping the dialog up while the picker runs is on purpose: a picker that never answers, as can happen under WSLg, must not take the path field away.

The same gap lets a picker the user has moved on from switch the roadmap: after Cancel, or after opening another path, its late answer still opens a folder. Each click on Browse… also starts another picker.

It can also send an edit to the wrong repo. An edit dialog can be opened while the picker is up, and a folder picked then switches the roadmap under it. Confirming the edit runs it in the repo that was just opened, where an item with the same id would be changed.

Done when:
- picking a folder closes the dialog and opens the folder, the same as typing a path and pressing Open.
- cancelling the system picker, or one that fails to open, leaves the dialog up with the typed path intact, and Browse… can be used again.
- picking a folder without a roadmap closes the dialog too, and the banner says so, as it does for a typed path.
- once the dialog has been cancelled or another path opened, a late answer from its picker is ignored, even if the dialog has been opened again.
- opening an edit dialog closes the Open folder dialog, so a late pick can't switch the roadmap under an edit.
- Browse… doesn't start a second picker while one is open for this dialog. If a picker never answers, closing and reopening the dialog makes Browse… available again.
- tests cover these cases without a real system picker, and the Open folder… hand check in gui/README.md says that the dialog closes.

**2026-12-30: shipped in #82, changed from the plan.** Open folder now blocks the window behind it, as the edit dialogs do, instead of closing when an edit dialog opens. The review found more ways to an edit in the wrong repo than this item lists: the Item menu, and one Enter that both opened a repo and ran an edit. Blocking the window closes them together. Opening it also closes any menu or edit dialog, since the File menu and the context menu can be up at once. Edits are off until a roadmap has loaded.
