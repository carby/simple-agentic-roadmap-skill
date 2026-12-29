+++
id = "plugin-breakdown"
title = "Explore a plugin system, with TRLC requirements as the first plugin"
bucket = "next"
rank = 1
filed = 2026-12-29

[refs]
files = ["cli/src/rules.ts", "cli/src/model.ts", "gui/src/ui/item.rs"]
+++

An item can point at things outside the roadmap through `[refs]`, but only at files: each kind is a path template in roadmap.toml. Things that have a name inside a file, such as a requirement written in [TRLC](https://github.com/bmw-software-engineering/trlc), can't be a ref. And the item page in the GUI shows refs as plain text, so none of them can be opened, not even a file.

[trlc-gui](https://github.com/carby/trlc-gui) shows the need. Its items name the requirement they implement in their text, as "Implement and verify `TRLC_GUI.Read_Only`", and a script of its own looks for that phrase. `check` can't see it when a requirement is renamed or removed, and someone reading the item has to look the requirement up by hand.

The idea is a plugin system, with TRLC requirements as the first plugin, and links to them on the item page. This item explores it and breaks it down before anything is built.

The shape suggested so far:
- **A plugin teaches the roadmap one new kind of ref,** and nothing else. An item says `trlc = ["TRLC_GUI.Read_Only"]` under `[refs]`. Commands, rules or panes from plugins would be a much bigger system, and are left out.
- **A plugin is a separate program** that the CLI runs. It gets the names, and answers for each whether it exists, its title and text, and the file and line it is at. TRLC needs this: a reliable reader uses TRLC's own Python package, and the CLI runs on Node.
- **`check` fails on a requirement that doesn't exist,** as it does for a missing file.
- **The item page shows the requirement's text, with a link that opens its file.** File refs become links too.
- **The GUI talks only to the CLI,** never to a plugin, as the 2026-11-12 decision in [decisions.md](../decisions.md) has it.
- **A plugin adds no new way for a repo to run code.** The repo names it by a plain name, without a path, and may give it data, such as the folders to read, but never a command or its options. The person's own settings say which program the name means. Looking for it on PATH isn't enough, since npx and Windows can find a program in the repo itself. The CLI's hand-off to the copy a repo pins is already such a way, and a question of its own.
- **Links to files stay inside the root,** and open in a text editor or the file manager, never in the file type's default program, which could run them. `check` accepts a ref that points outside the root today. A plugin's text is shown as plain text, and its paths are held to the same rule.
- **The answer for a name is found, missing or couldn't be read,** and the last is never reported as missing. One mistake in a TRLC file makes TRLC reject all of the files.

To decide with the product owner:
- whether TRLC alone is reason enough for a plugin system, or a simpler built-in kind of ref would do, such as a pattern to search for in some files. This comes first, since the roadmap is meant to stay simple. A small search found all 71 of trlc-gui's requirements on 2026-12-29, which is enough for `check` and for a link to the line. Showing the text reliably takes TRLC's own parser, so the question is whether the text is worth a plugin system. It helps to know what else would be a plugin: OpenSpec, GitHub issues, Jira.
- what a click on a requirement does. trlc-gui can only open a folder today, not one requirement.
- what `check` does when the plugin isn't installed, on a person's machine and in CI, and how the GitHub Action gets it. A check that passes without looking must not read as a pass.
- when plugins run, since `new`, `move` and the other writes check refs too, and what happens when one fails or hangs. TRLC itself is fast: it read those 71 in about 0.1 s. Suggested: the GUI asks only for the item it shows.
- how a plugin is found, installed and given a version, and how its answers are versioned, as the CLI's JSON is.
- what an older CLI does with the settings. 3.1.0 stops every command on a table in roadmap.toml that it doesn't know, so this may belong in a major release.
- where the TRLC plugin lives. TRLC is GPL-licensed and this repo is MIT; trlc-gui is GPL and already uses TRLC, so it is a natural home.
- whether a ref replaces the phrase "Implement and verify" in trlc-gui, whose script reads it as "not implemented yet". A bare ref doesn't say that, and `split` copies refs to both items.
- whether a requirement also links back to its items, and whether the GUI notices when a requirement's file has changed.
- what happens to the ref of an archived item once its requirement is gone. Archived items are exempt from the check on refs today.

Done when:
- a throwaway trial has read trlc-gui's real requirements in the suggested way, and what it showed, the time it took included, is written here. It covers a name that is missing, a broken file, a plugin that isn't installed and one that hangs.
- each question above is answered, here or as a decision in decisions.md where it cuts across items. "No plugin system" is a valid answer, with the reason. Windows and a CI without network access are covered.
- the implementation items are filed, each small enough to ship on its own, in buckets agreed with the product owner.
