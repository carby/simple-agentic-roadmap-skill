# roadmap GUI

A graphical client for the roadmap, modelled on gitk. Launched from inside a
repo, it shows that repo's `roadmap/`. It reads and writes only through the
`roadmap` CLI in [`../cli/`](../cli/README.md), never writes a file itself,
keeps no state of its own between runs, and never commits.

So far it has the frame (the roadmap's `gui-scaffold` item), the Queue
tab (`gui-queue`), the dependency graph (`gui-dependency-graph`), the item
page (`gui-item-page`), and the Milestones tab with a page per milestone
(`gui-milestones`). It finds the roadmap, reads it through `roadmap export`
(see [JSON output](../cli/docs/json.md)), and shows the queue: items in
queue order, with gitk-style dependency lanes, milestone chips, tags and a
preview strip. Enter on an item opens its page, and a milestone chip opens
the milestone's. It is released as prebuilt binaries (`gui-release`). It
edits too (`gui-editing`): a context menu moves, ranks, splits and closes
items, each through one CLI command (see [Editing](#editing)).

## Installing

Take the archive for your platform from the newest `gui-v` release on the
[GUI's releases](https://github.com/carby/simple-agentic-roadmap-skill/releases?q=gui-v&expanded=true)
(the repo's "latest release" is the CLI's), unpack it, and put
`roadmap-gui` (`roadmap-gui.exe` on Windows) somewhere on your PATH.

macOS is a beta. Its archive is added after the release is published, and
only if its tests and build pass, so a release may come without it or get it
later.

| Platform | Archive |
|---|---|
| Linux x86_64 | `roadmap-gui-<version>-linux-x86_64.tar.gz` |
| macOS, Apple Silicon (beta) | `roadmap-gui-<version>-macos-arm64.tar.gz` |
| Windows x86_64 | `roadmap-gui-<version>-windows-x86_64.zip` |

Check the archive against the release's `SHA256SUMS`, or `SHA256SUMS-macos`
for macOS (releases up to 0.3.0 have macOS in `SHA256SUMS`), in the folder
you downloaded both to:

```bash
sha256sum -c --ignore-missing SHA256SUMS              # Linux
shasum -a 256 -c --ignore-missing SHA256SUMS-macos    # macOS
```

On Windows, compare `(Get-FileHash <archive>).Hash` in PowerShell with the
archive's line in `SHA256SUMS`.

**It needs the roadmap CLI, 3.0.0 or later,** since it reads and writes the
roadmap only through it; editing and the Check panel need 3.1.0 or later. Install it globally, `npm install -g
simple-agentic-roadmap-skill`, or pin it in the repo. An older CLI makes the
GUI show the CLI's own words in a banner, and nothing else.

**Run it** inside a repo, `roadmap-gui`, or point it at one, `roadmap-gui
PATH`. `--cli "<command>"` (or `ROADMAP_CLI`) names the CLI to run when
`roadmap` isn't on PATH. Started from Finder, Explorer or a desktop
launcher, it gets a short PATH that may miss a `roadmap` or `node` installed
through nvm: give it `--cli "/absolute/path/to/roadmap"` there.

What each platform needs:

- **Linux:** x86_64 with glibc 2.35 or newer (Ubuntu 22.04, Debian 12 or
  newer; not RHEL 9). It loads its window libraries at run time:
  libxkbcommon, then Wayland (libwayland-client, libwayland-egl) or X11
  (libX11, libXcursor, libXrandr, libXi, libxkbcommon-x11), and EGL or GL.
  A desktop has them. Under WSL it opens through X11 (see
  [Under WSL](#under-wsl)).
- **macOS (beta):** Apple Silicon only. The binary is unsigned, so macOS blocks it
  at first: run `xattr -d com.apple.quarantine roadmap-gui`, or open it once
  and allow it in System Settings › Privacy & Security › Open Anyway.
- **Windows:** x86_64. The binary is unsigned, so SmartScreen warns: More
  info › Run anyway. It is a GUI program, so no console window opens with
  it. Run from a terminal, `--help` and `--version` print there, but after
  the prompt has come back, since a terminal doesn't wait for a GUI
  program. `--cli` takes Windows paths as they are:
  `--cli "C:\Program Files\nodejs\node.exe" cli\bin\roadmap.js`.

## Building and running

You need Rust. `rust-toolchain.toml` pins the version, and rustup installs it
on the first build. From `gui/`:

```bash
cargo run -- [PATH] [--cli "<command>"]
```

- `PATH` is the folder to start in. It defaults to the current one. The GUI
  walks up from there to the first `roadmap/`, stopping at the repository's
  root. A roadmap folder itself, or a folder inside it, works too.
- `--cli` names the roadmap CLI to run. You can also set `ROADMAP_CLI`.
  Without either, the GUI runs `roadmap` from PATH, which hands off to the
  copy the repo pins, or failing that `npx --no -- roadmap`. The CLI needs
  `export`, from release 3.0.0 on. Working on the GUI, run this repo's own
  build of the CLI, so the two change together:

  ```bash
  (cd ../cli && npm run build) && cargo run -- --cli "node $PWD/../cli/bin/roadmap.js" ..
  ```

| Key | Does |
|---|---|
| ↑ ↓, j k | Select the row above or below |
| PgUp PgDn, Home End | Move a page, or to the top or bottom |
| ← → | Collapse or expand the selection's bucket |
| Enter, Space | On a bucket separator or the archived fold: collapse or expand it |
| `/`, Ctrl+F | Find in ids, titles and text |
| Enter, F3 | Go to the next match, opening a collapsed bucket or the fold if need be |
| F | Filter to the earliest milestone the selection is due for; with none, pick one |
| Esc | Close find, then the picker, then clear the filter. With none of them open, it does nothing |
| Enter, double-click | On an item: open its page |
| Alt+← Alt+→ | Back and forward, through the queue and the pages |
| Ctrl+1, Ctrl+2 | The Queue tab, the Milestones tab |
| A click on a ◆ chip | Open that milestone's page |
| F5 | Reload: run `export` again. During an edit, once the edit returns |
| File › Open folder… | Open another repo or roadmap folder |
| Right-click, Shift+F10, the Menu key | The selection's context menu (see [Editing](#editing)); on a Mac, fn+Shift+F10 |
| Ctrl+Shift+C (Cmd+Shift+C on a Mac) | Copy the selected item's id, here and on its page |
| F8 | Open the [Check panel](#check-problems) and focus it, from anywhere |
| Tab | With the Check panel showing and nothing focused: move into it |

## The Queue tab

Each row is one item, in queue order, under a separator per bucket.

- **The lanes on the left** run from an item down to the items that depend
  on it, the way gitk draws commits.
  - A node is filled when the item is ready, hollow when it's waiting, and
    dashed in Later. It's purple with a stroke (⊘) when the item is blocked
    on a question, and grey when it's archived.
  - The gutter is at most eight lanes wide. Past that, the last lane is drawn
    double and holds the rest.
  - A small ↑ means the item depends on something that isn't drawn here.
- **Tags:**
  - `gate` and `⊘ blocked_on`;
  - `↑id`, for a dependency that isn't drawn: a collapsed bucket or the
    filter hides it, or it is archived and Show archived or the fold hides
    it;
  - `needed first`, in a filtered view;
  - a yellow `changed` when the item's file changed on disk since the last
    load;
  - `shipped #n` or `declined` on archived items.
- **The milestone column:**
  - ◆ for each milestone the item is due for, and ◇ for each one its
    `depends_on` names;
  - √ when that milestone was reached (the default fonts have no ✓), and red with "late N d" when its date
    passed without it being reached.
  - Sorted by date, two at most, then "+n".
- **Show archived** lists the archived items that open items depend on,
  oldest first, and folds the rest into one row. Unfolding it lists them
  all.
- **The strip at the bottom** describes the selected item:
  - the first line has its state, id, title, every milestone with its date,
    its bucket and rank, and how long ago its file last changed;
  - the second line has why it waits, its gate or `blocked_on` text, and the
    first sentence of its text. The sentence is cut short first, so the
    reason always shows.

  Anything a row shows on hover is in the strip too, so nothing needs the
  mouse.

## The Milestones tab

Ctrl+2 shows every milestone roadmap.toml declares, in date order.

- **A timeline** runs across the top: months, the past shaded, a red line
  for today, and a hexagon at each milestone's date (grey once reached, a
  red edge once late, a blue ring on the selected one). Labels that would
  overlap stack.
- **Below it, a card per milestone** while there are six or fewer, and a
  list past that. A card shows its date (√ once reached, "late N days" once
  passed), the open items due for it with their place in the queue and a
  tag for their state or what they wait on, what waits on it, and the one
  counting phrase used everywhere ("2 due open, 1 needed first · 1
  closed"). A reached milestone's card is faded and lists what shipped for
  it. A click on an item opens its page.

| Key | Does |
|---|---|
| ← → ↑ ↓, j k, Home End | Select a milestone |
| Enter, double-click | Open its page |
| F | The queue, filtered to it |
| Esc | Nothing: the tab is an overview |

## The milestone page

A milestone's page has the item page's toolbar and a pinned header: its
date and whether it was reached, the counting phrase, and what waits on it.
Below it:

- **A progress bar** of every item due for it: shipped in green, declined
  in grey, with the count under it ("2 of 4 due items closed: 1 shipped, 1
  declined"). A declined item counts as closed, never as shipped.
- **The graph** runs into the milestone with every level open: each item
  due for it, and every open item those wait on that isn't, tinted as
  needed first, under headings that say which is which. All the closed
  items due for it fold into one "√ n closed" card, in the leftmost column;
  what waits on the milestone is on its right. The milestone itself, in the
  middle, shows its title, date and counts.
- **Three panels:** Still to land (the due open items and what they need
  first, in an order they can land in, each with its state), Closed (how
  and when each closed), and Waits on (the items whose depends_on names the
  milestone, and what else they wait on). A click opens that item's page.

## The item page

Enter or a double-click on a queue row opens the item's page.

- **The toolbar** has Back and Forward, a breadcrumb (its root and the last
  three pages; a click jumps there and drops what was ahead), where the item
  is in the queue ("Queue (6 of 8)"), and Show in queue. The breadcrumb
  takes only the room the rest leaves: short of it, the middle crumbs give
  way to "…", then the current page's id is cut.
- **The header stays put** while the page scrolls: the item's state, id and
  title, its bucket, rank and dates, its milestones, why it waits in full,
  and one line that counts what it waits on ("2 open dependencies, 1 needed
  first").
- **Below it,** one scrolling page: the dependency graph, the frontmatter
  (with a "raw" toggle that shows the TOML as written), and the text.
- **The text** is Markdown, at most about 75 characters a line. Each dated
  note (`**2026-11-27:** …`) gets a rule and its date. A link to another
  item opens its page; a web link opens the browser; a link to anything
  else, such as `../decisions.md`, does nothing. Copy text copies all of it,
  since a selection can't span paragraphs.
- **Still to land** lists everything the item waits on, all the way up, in
  an order it can land in. It sits beside the text in a wide window and
  below it in a narrow one. A click opens that page.
- **One history** covers the queue and every page. Back to a page or the
  queue restores where it was scrolled, and the queue's selection.
- After F5 the page stays on its item, with its archived look if it was
  closed in the meantime.

| Key | Does |
|---|---|
| Alt+← Alt+→ | Back and forward |
| Ctrl+↓ Ctrl+↑ | The next or previous item in the queue, in place of this page |
| L | Show the item in the queue, opening whatever hides it |
| Esc | Close the raw view, then go back. On the queue, Esc never goes back |
| Ctrl+1 | The queue, as a new step in the history |

## The dependency graph

The item page shows the graph around its item:
what it waits on to the left, the item in the middle, and what waits on it
to the right, with the milestones it is due for. A milestone card opens the
graph around that milestone: the items due for it, the open items they need
first, and what waits on it.

- **Cards:** a filled dot is ready, a hollow one waiting, a dashed card is in
  Later, and ⊘ is blocked on a question. A tinted card with a `needed first`
  tag is not due for the centre's milestone, but something due for it waits
  on it. Milestones are amber, with √ once reached and red "late N d" once
  their date has passed.
- **One level each way.** An end card says what is cut off beyond it: how
  many more levels, and what they hold, counting each item once ("← 2 more
  levels", "2 open · 1 ◇"). A grey edge joins it to each card that leads
  on into it. Enter on one opens every level that way, as a
  step in the history: Back (Alt+←) or Esc returns to one level, with the
  focus on the end card, and Forward opens them again. The new levels
  open where the end card was. `[` `]` add a level and `{` `}` take one
  away, in the same one step; back at the default, the step goes. A node
  reached by several paths sits at its longest path, so edges always run
  left to right.
- **The breadcrumb** shows an opened graph as one crumb that says how it
  differs from the page's default: "x · 2 up", "◆ v1 · all up · 2 down",
  "x · done shown", "x · more shown".
- **Milestones are end points:** a milestone never pulls in everything due
  for it.
- **At most three cards a column,** then "+n more in this level"; Enter on
  it shows the whole column in its place, with the focus on the first card
  it hid. Closed upstream items fold into one "√ n done" card per column;
  Enter on it shows them all in its place, since they never count against
  the three, and the next column out with what they waited on: its closed
  items in a fold of their own, which opens in turn, so the closed history
  opens a column at a time.
- **One step in the history** holds every way of opening the graph: levels,
  "+n more" and "√ n done". One Back folds it all to the page's default,
  with the focus on the card that opened it, and Forward opens it again.
  What is open stays open when more levels open. Show archived unfolds the
  closed items by default.
- **The centre stays where it is.** Levels past the window's edge scroll
  sideways. Where a column is cut off, even partly, the edge fades, with a
  ‹ or › chip that scrolls a window's width that way: the mouse's way
  there, since the keyboard has the arrows and Tab.
- **Around a milestone,** headings above the columns say what they hold.

| Key | Does |
|---|---|
| Tab | Move into the graph, and between its cards in reading order |
| ← → ↑ ↓ | Move between cards |
| Enter, a click | Open a card's page; on an end card, every level that way; on "+n more" or "√ n done", what it folds |
| `[` `]` / `{` `}` | Add a level up or down / take one away |
| G | Collapse the graph to one line ("↑ 3 · ↓ 2 · ◆ v3"), or expand it |
| Esc, Alt+← | Back, which returns an opened graph to one level |

The cards are real keyboard focus, so a screen reader reads each one
("waiting, gui-item-page, The GUI's item page, needed first"), column by
column from the left.

### Under WSL

WSLg's Wayland compositor drops a window that is being resized, which
closes the GUI with "Broken pipe". Under WSL the GUI therefore opens
through X11 (WSLg's XWayland) instead. Set `ROADMAP_GUI_WAYLAND=1` to keep
Wayland, for when WSLg fixes it.

### Builds from CI

To try the GUI without Rust, take a binary from CI. After a merge to master
that changes the GUI, once the tests pass, CI builds it in release mode and
keeps it as an artifact on the run's page: `roadmap-gui-linux-x86_64` and
`roadmap-gui-windows-x86_64`. Not every run has them, so take them from the
newest run on master that does (Actions › that run › Artifacts, which needs a
GitHub login). Branches and pull requests get binaries only from a run started
by hand.

For macOS, a beta, start the build by hand: `gh workflow run gui-release.yml
--ref <branch>` tests and builds it, releases nothing, and keeps the archive as
the artifact `macos-beta`.

- The artifact is a zip, which drops the execute bit: on Linux, run
  `chmod +x roadmap-gui` first. The `.tar.gz` inside `macos-beta` keeps it.
- The macOS binary is unsigned. Run
  `xattr -d com.apple.quarantine roadmap-gui`, or allow it in System
  Settings › Privacy & Security › Open Anyway.
- CI checks only that each binary runs `--version`, not that its window
  opens.

These are development builds, for trying master between releases. See
[Installing](#installing) for a release.

## Editing

Every edit is one CLI command with `--json`; the GUI never writes a file
itself. Right-click a row (or the item page's header), press Shift+F10 or
the Menu key, or use the **Item** menu:

- **Move to bucket ›** Now and Next run at once; **Later…** asks what
  decision it is blocked on.
- **Rank above…** lists every other open item. Each is dry-run with `move
  --above --dry-run`, the highlighted one first and three at a time, and
  greyed with the CLI's reason when it can't go above. The run itself has the
  last word.
- **Split…** asks for the new id and title.
- **Close…** offers the seven reasons `close --reason` takes, under Shipped
  and Declined, and asks only for what the chosen one needs. It previews the
  paragraph the CLI will append, from a dry run, and passes the note on
  stdin (`--note -`). Enter makes a new line in the note; Ctrl+Enter (Cmd+Enter on a Mac)
  closes.

Each dialog shows the command it will run. Esc or Cancel closes it without
running anything, and the run button waits until the required fields are
filled. While the command runs the dialog stays open, read-only, every other
edit is off, and after 300 ms the status bar says what is running. When it
returns the GUI reloads; the files it wrote don't raise "Files changed on
disk". The status bar then says what changed: a move keeps where the item
was ("was Now·3"), so it can be put back by hand.

**A refused edit** shows the CLI's refusal word for word, each problem as
`[rule] message`, with the command and its exit status, and a button to open
each item it names. OK or Esc returns to the dialog with everything still
filled in. The GUI never suggests a fix: the rules are the CLI's.

The edit dialogs, the refusal and Open folder… are modal, and while one
shows no key or click reaches the window behind it. Edits are off, with the
reason at the foot of the menu, for an archived item, until the roadmap has
loaded, while another edit runs, and with a CLI older than 3.1.0.

## Check problems

Every load runs `check --json` beside `export`, so the queue shows at once
and the problems follow. Each problem is the CLI's own words, with its rule
as `[rule]`; hovering the rule says what it checks. The GUI never suggests
a fix.

- **The status bar** says `check: 3 problems` in red (a click opens the
  panel), `check: clean` in grey, `check didn't run` in amber with the CLI's
  output on hover, or that check needs roadmap 3.1.0 or later. While a check
  runs, the last answer stays, greyed, with "checking…".
- **The Check panel**, on the right of the Queue tab while there are
  problems, lists them by file: the roadmap's own files first (README.md,
  roadmap.toml), then item files the queue has no row for, then items in
  queue order, then archived ones. Enter on a file or a problem opens the
  item's page; on a file with no item it copies `path:line`. **Hide** folds
  it to a narrow tab that keeps the count. It goes away when check is clean.
- **A row** with problems has a red-outlined "problem" tag, or "2
  problems", and the strip says them.
- **An item's page** has a red band under its header with its own problems,
  three at most until "and n more", with Copy all and a link to its place in
  the panel.

Matching is by path, as check's JSON says to, so an item whose frontmatter
won't parse still shows in the panel. The export's warning about such a
file isn't counted a second time.

| Key, in the Check panel | Does |
|---|---|
| ↑ ↓, j k, Home End | Move between files and problems; the queue's selection stays |
| Enter | Open the item's page, or copy the path of a file with none |
| Esc | Back to the queue |

## What it does, and doesn't

- **It reloads only when you ask.** It watches the roadmap's files, and when
  one changes it shows "Files changed on disk" over the window, but it
  redraws only on F5, as gitk does.
- **It shows the CLI's own words when something goes wrong:**
  - when the CLI can't be found;
  - when the CLI refuses, as `[rule] message`;
  - when the CLI answers without JSON, which an older CLI does: it asks
    the same CLI for `--version`. Below 3.0.0 the banner names the
    version, how the CLI was found (`--cli`, `ROADMAP_CLI`, `roadmap` on
    PATH or `npx --no -- roadmap`) and what to do. Under it you get each
    command, its exit status, and its stdout and stderr as printed;
  - when the CLI answers with a schema this GUI doesn't read;
  - when the CLI hangs: it is killed after 30 s.

  In each case it keeps the last good snapshot on screen, or shows nothing.
  It never guesses.
- **Outside a repo,** it offers Open folder… and never runs `roadmap init`.
- **It edits only through the CLI,** one command at a time, and only the
  four edits above: never `new`, `decide`, milestones or roadmap.toml.
- **The status bar** shows the counts, git's branch and state, any warnings
  (hover over them to list them), when the roadmap was loaded, and which
  CLI ran. The git state comes from the CLI's snapshot, and the GUI never
  runs git itself. A commit doesn't touch `roadmap/`, so the git state goes
  stale until the next F5.

## Tests

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings
cargo test    # ignores the six real-CLI tests
ROADMAP_CLI="node $PWD/../cli/bin/roadmap.js" cargo test -- --include-ignored    # as CI runs it
```

Run these before you push. CI runs all of them on Linux, for a push to master
and for a pull request that changes `gui/` or `cli/`. It also runs the tests on
Windows, with no real CLI, when `gui/` changes. The full map is in
[cli/CONTRIBUTING.md](../cli/CONTRIBUTING.md#ci). macOS is a beta: its tests
run only for a GUI release, or when you start them by hand (see
[Builds from CI](#builds-from-ci)).
Windows has fake CLIs of its own, as `.cmd` shims like the ones npm
installs: one found on PATH and given awkward arguments, one reading
stdin, and one whose `node` a timeout has to end.

The tests need no window. They cover:
- finding the roadmap;
- choosing and running the CLI, against fake CLIs for every answer it can
  give;
- the state machine behind the window: reloads, stale loads, failures,
  selection and moving it, collapsing, find, the filter, Esc, and the
  changed-on-disk flag and paths;
- the queue: lanes, separators, glyphs, tags, chips, the archived fold, the
  filter, find and the strip's text;
- Open folder… and its system dialog's answers, with none shown;
- the file watcher;
- the snapshot structs, checked against the schema the CLI records;
- the real CLI's exports and check, in six tests that need `ROADMAP_CLI`,
  the command that runs it, with an absolute path. Plain `cargo test` reports
  them as ignored.

Those six read fixtures, never this repo's `roadmap/`:
- [`tests/fixtures/linked/`](tests/fixtures/linked/roadmap/), a small clean
  roadmap with links between items and out of them, refs, close reasons and
  a chain of dependencies;
- [`tests/fixtures/queue-states/`](tests/fixtures/queue-states/roadmap/),
  a roadmap with every state the Queue tab draws;
- [`tests/fixtures/check-problems/`](tests/fixtures/check-problems/roadmap/),
  a problem of each kind;
- the CLI's `cli/test/fixtures/valid/roadmap/`.

After a CLI change to the generated index, regenerate the linked fixture's,
from `gui/`:

```bash
node ../cli/bin/roadmap.js index --dir tests/fixtures/linked/roadmap
```

Drawing is checked by hand, before a release and after changing `ui/`:

1. **This repo:** `cargo run -- --cli "node $PWD/../cli/bin/roadmap.js" ..`
   shows the queue, a separator per bucket, lanes, the strip, and a status
   bar with counts, the git branch, the load time and the CLI.
2. **Every state:** `cargo run -- --cli "node $PWD/../cli/bin/roadmap.js"
   tests/fixtures/queue-states` shows:
   - a ready, a waiting, a Later and a blocked node;
   - the fork from `base` and the merge into `merge`;
   - a late chip on `base`, "+1" on `fork-b`, ◇ v3 on `needs-old`, and √ on
     `reached-only`;
   - a `gate` tag on `merge`, and `⊘ blocked_on` on `question`;
   - `↑old-done` on `needs-old`, whose archived dependency isn't shown.

   Show archived lists `old-done`, with `↑old-root`, and folds the other two. Unfolding lists
   `old-root` above `old-done`, with a grey lane between them and into
   `needs-old`.
3. **Keys:**
   - ↑ moves exactly one row, and j and k work the same way;
   - PgDn and End keep the selection in view;
   - ← on an item collapses its bucket and selects the separator, and →
     expands it;
   - `/` then "branch" shows "2 matches", and Enter steps through them;
   - "zzz" shows "No matches";
   - F on `fork-b` filters to "overdue" with its bar, and Esc clears it;
   - F on `merge` opens the picker.
4. **Changed on disk:** edit an item file in another window. The yellow
   banner appears over the queue, the item's row gets a yellow `changed` tag,
   and the queue doesn't change. F5 reloads, and the banner and the tag go.
5. **No roadmap:** `cargo run -- /tmp` says "No roadmap here", with Open
   folder…. Opening a folder without a roadmap says so in a banner and
   keeps what was open.
6. **Open folder…:** typing a path works. Browse… opens a system dialog
   where an xdg portal runs, and is off until that answers. Picking a folder
   closes Open folder… and opens it; cancelling leaves it up with the path as
   typed. Under WSLg there may be no portal, and then the path field still
   works.
7. **An old CLI:**
   - `cargo run -- --cli "npx -y -p simple-agentic-roadmap-skill@2.2.0
     roadmap" ..` shows "--cli runs roadmap 2.2.0; the GUI needs 3.0.0 or
     later", an empty window, and under the banner the CLI's usage error
     and its `--version`, word for word;
   - in a scratch repo whose package.json pins
     `simple-agentic-roadmap-skill@2.0.1`, a global `roadmap` 3.x on PATH
     and no `--cli`, the banner says "This repo runs roadmap 2.0.1" and to
     bump the pin.
8. **No CLI:** `cargo run -- --cli "nope" ..`, or a PATH without `roadmap`
   and `npx`, shows "The roadmap CLI wasn't found", listing what was tried.

9. **Editing,** on a scratch copy of this roadmap with the 3.1.0 build:
   - Shift+F10 on a row opens the menu beside it; ↓ → Enter moves it to
     Next, and the status bar says where it was;
   - Later… waits for its question;
   - Rank above… greys `gui-editing` for an item it depends on, with the
     `[depends]` reason;
   - moving an item ahead of one it depends on shows the refusal, and Open
     goes to the item it names;
   - Split… selects the new item;
   - Close… once per outcome, reading the preview against the archived file;
   - no "Files changed on disk" after any of them;
   - with a 3.0.0 CLI the menu's edits are off and say why.
10. **Check problems,** with the 3.1.0 build: `cargo run -- --cli "node
    <3.1.0 build>/bin/roadmap.js" tests/fixtures/check-problems` shows
    `check: 4 problems`, and a panel with README.md, `items/unreadable.md`
    (no row: Enter copies its path), `broken-link` and `bad-bucket`. Their
    rows are tagged, and their pages show the band. F8 from a page focuses
    its item in the panel, and Alt+← goes back. This repo's roadmap shows
    `check: clean` and no panel; with a 3.0.0 CLI the status bar says check
    needs 3.1.0.
11. **Opening the graph,** on this repo's roadmap: on an item with levels
    beyond the first, click "← n more levels". The new columns open where
    the card was, the breadcrumb reads "id · all up", and a band with a ‹
    chip shows when a column is cut off; the chip scrolls to it. Alt+←
    returns to one level, Alt+→ opens them again. With the keyboard, Enter
    on the end card focuses the first new card, and Esc lands back on the
    end card. "+n more" opens a column, leaving no card to fold it. One
    click on "√ n done" shows every closed item in its place, with what
    they waited on in the next column, arrows drawn (a closed one in a new
    fold, which opens in turn); one Alt+← folds it all again. A milestone
    page opens on every level, with no end card on the left. In a narrow
    window the breadcrumb never runs under "Queue (n of m)".
12. **Windows,** with the Windows build and a repo with the CLI installed
    through npm: a double-click opens the GUI with no console window, and
    no window flashes up on F5. In cmd and in PowerShell, `roadmap-gui
    --help` and `--version` print, and `roadmap-gui --version > v.txt`
    writes the file. With `--cli "cmd /c node -e setTimeout(()=>{},90000)"`
    the load times out after 30 s, and Task Manager shows no `node.exe` the
    GUI started; nor does closing the GUI while it waits.

Under WSL, inotify gets no events for files under `/mnt/c`, so the
changed-on-disk banner works only for repos on the Linux file system.

The window has only been checked by hand on Linux, under WSLg.
