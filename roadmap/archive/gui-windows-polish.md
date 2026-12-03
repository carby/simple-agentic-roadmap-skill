+++
id = "gui-windows-polish"
title = "Windows polish for the GUI: no console window, no leftover processes"
filed = 2026-12-01
updated = 2026-12-02
milestone = ["gui-polish"]
closed = 2026-12-03
outcome = "shipped"
shipped_as = "#55"
reason = "as-planned"
+++

The first GUI release ships on Windows with two known issues that [gui-ci-builds](../archive/gui-ci-builds.md) found and [gui-release](../archive/gui-release.md) left documented rather than fixed:

- **A console window opens beside the GUI.** The binary is a console program, since nothing sets `windows_subsystem = "windows"`. Setting it hides the console, but then `--help` and `--version` print nowhere when run from a terminal, so the fix has to attach to the parent's console when there is one.
- **A timed-out CLI can leave a process behind.** `kill_group` kills the process group on Unix; on Windows it kills only the direct child, so a `node` started through `npx` (or `roadmap.cmd`) outlives a timeout. A job object, or `taskkill /T`, ends the whole tree.

Also whatever the hand test of the first release turns up for finding and running `roadmap.cmd` from PATH, which no test covers yet.

Done when the GUI opens on Windows without a console window, `--help` still prints in a terminal, a timed-out CLI leaves no process behind, and the README's Windows known issues are gone.

**2026-12-03: shipped in #55, as planned.** Shipped as a GUI-subsystem binary that attaches to the parent's console for --help, --version and usage errors; the CLI starts with CREATE_NO_WINDOW inside a job object that a timeout terminates, so a node behind roadmap.cmd goes too. --cli takes Windows paths, and .cmd fakes in CI test arguments, stdin and the timeout on windows-latest. Hand-tested on Windows from the CI artifact.
