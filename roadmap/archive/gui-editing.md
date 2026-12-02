+++
id = "gui-editing"
title = "Edit from the GUI: context menu, dialogs and refusals"
filed = 2026-11-25
milestone = ["gui-edit"]
depends_on = ["json-write-results", "close-body", "gui-item-page"]
updated = 2026-12-02
closed = 2026-12-02
outcome = "shipped"
shipped_as = "#52"
reason = "as-planned"
+++

Editing from the GUI, after the read-only view, as the notes in [gui-breakdown](../archive/gui-breakdown.md) settle it. Every edit runs a CLI command and then reloads; the GUI never writes a file itself.

- **The context menu** (right-click, Shift+F10 or the Menu key) on a queue row or an item page shows every entry's command: move, rank above, split, close, "Open item page" (Enter), and on an item page "Show in queue" (L) and "Open milestone". Copy id is Ctrl+Shift+C, so Ctrl+C copies selected text.
- **Dialogs** show the command they will run. Later asks for its `blocked_on` question. Rank above picks from a list that greys out the items it can't go above. Split asks for the new id and title.
- **The close dialog** lists the reasons [close-body](../archive/close-body.md) defines, grouped by outcome with `completed` and `rejected` preselected, and shows only the fields the chosen one needs: `shipped_as`, the item that supersedes it, the note. It offers "the rest continues in" (`--rest`) for any reason, previews the paragraph the CLI will append, and keeps Close disabled until what the reason needs is filled in. It passes the note on stdin (`--note -`). The reasons and outcomes are Rust enums, with a fallback for a value a newer CLI adds.
- While a command runs, edits are disabled and the status bar says so after 300 ms.
- **A refused edit** shows the CLI's refusal word for word with its rule tag, plus a link to the item that blocks it, from [json-write-results](../archive/json-write-results.md). The GUI never suggests a fix.

Done when every edit above works against this roadmap, and a refused move shows its refusal as described.

**2026-12-02:** [json-write-results](../archive/json-write-results.md) gives every write command `--dry-run`, so "Rank above" greys out an item when `move <id> --above <other> --dry-run --json` is refused, rather than the GUI working the rules out itself. A refusal's `problems` name the blocking item in `id` or `ids`.

**2026-12-02: shipped in #52, as planned.** Move, rank above, split and close from a context menu and an Item menu, run through the CLI's --json and --dry-run results, with refusals shown word for word. Mac shortcuts are spelled Cmd+..., since the bundled fonts can't draw the symbols. Checked by hand against a 3.1.0 CLI on 2026-12-02.
