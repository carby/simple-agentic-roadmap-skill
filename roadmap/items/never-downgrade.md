+++
id = "never-downgrade"
title = "Never update a repo to an older version"
bucket = "now"
rank = 9
filed = 2026-12-29

[refs]
files = ["cli/src/install.ts", "cli/src/cli.ts", "cli/README.md", "cli/docs/upgrading.md"]
+++

`roadmap update` can move a repo down: with `--force`, an older CLI puts its older skill over a newer one and moves roadmap.toml's pin back. We never update down. A CLI that is behind the repo should stop and say to install the newer one. `--force` has no other use, so it goes.

The pin warning gives the same wrong advice. When roadmap.toml pins a newer release than the CLI, every command suggests `roadmap update` "to move the pin", which here means down, and which `update` then refuses.

Backing out of a broken release should be extremely rare: CI should catch the problem before it ships, and the normal way out is a fix in a new release. It still has to be written down for the one time it is needed, in words that say how unusual it is. It goes through git and the pin, never through `update`.

The section for cli/README.md, near the end, as agreed on 2026-12-29:

> **If a release is broken**
>
> You should never need this. Every release is tested before it ships, and the way out of a problem is forward: [report it](https://github.com/carby/simple-agentic-roadmap-skill/issues), then upgrade to the fix. `update` never moves a repo to an older version.
>
> If a release has truly stopped your work and you can't wait for the fix:
>
> 1. Revert the commit that upgraded the repo. This restores the version pin and the generated lists.
> 2. Install the version you were on: `npm install -g simple-agentic-roadmap-skill@<version>`, or `npm install` if package.json pins it.
> 3. Delete the installed skill, such as `.claude/skills/roadmap`, and run `roadmap update --tools claude`.
> 4. Run `roadmap check`.

Removing a flag can break a script that passes it, so the release that ships this is 4.0.0.

Done when:
- `update` has no `--force`. When the pin or an installed skill is newer than the CLI, it refuses before it writes anything, and says which version to install.
- the pin warning suggests `roadmap update` only when the pin is older than the CLI. When it is newer, it says only to install the pinned version.
- cli/README.md has the section above, and docs/upgrading.md links to it instead of describing `--force`.
- the steps have been followed for real in a test repo, once with a pin in roadmap.toml and once with one in package.json, and the text corrected where they didn't work.
- the CHANGELOG lists the removed flag under its upgrade notes.
