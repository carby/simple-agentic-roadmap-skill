+++
id = "ci-breakdown"
title = "Break the shared CI into implementation items"
bucket = "now"
rank = 11
filed = 2026-12-29
milestone = ["shared-ci"]
depends_on = ["dev-version"]

[refs]
files = [".github/workflows/ci.yml", ".github/workflows/release.yml", ".github/workflows/gui-release.yml", ".github/ci-areas.sh"]
+++

[trlc-gui](https://github.com/carby/trlc-gui) has a working check-gate-delivery pipeline, but its scripts are tied to that repo. It becomes a project of its own, and this repo is its first user, which is why the work is tracked here. What carries over is the pattern, not the exact jobs. It is too big to build in one go, so this item breaks it down before anything is built.

It matters because backing out of a broken release should be extremely rare here (see [never-downgrade](never-downgrade.md)), so CI has to be strong enough to catch a problem before it ships.

The pattern, as trlc-gui had it on 2026-12-29:
- **Check**: every push to a branch has its newest commit checked by one command, `scripts/check`, which also runs locally. It has a token that can only read, and no secrets.
- **Gate**: the owner starts it for one commit of one pull request. It runs master's `scripts/check` on that commit, decides again, and has GitHub squash and merge it. Only the gate's GitHub App can change master.
- **Delivery**: each merge works out whether users get something new and which version it is, then builds, tags and publishes it. A step that failed can be run again.

Around the workflows are about 2,900 lines of scripts, one of which applies the repo's GitHub settings, and about 6,900 lines of tests.

What doesn't carry over as it is:
- **Names**: the repo, the App and the environments are written into the scripts and the workflows.
- **The version bump** is calculated from TRLC requirements, which this repo doesn't have. A `Release: major`, `minor` or `patch` line in the pull request works without them.
- **One version per repo**: here the CLI (`v` tags) and the GUI (`gui-v` tags) are released apart, and the action has a floating major tag.
- **One check job on Linux**: here the GUI is also tested on Windows (macOS is [a beta](../archive/macos-beta.md), tested only for releases), and [ci-build-avoidance](../archive/ci-build-avoidance.md), which [ci-test-areas](../archive/ci-test-areas.md) refines, skips the jobs that a change can't affect.
- **What gets published**: a Python package there; an npm package, `roadmap.zip` and the GUI's binaries here. npm trusts release.yml by its name, which has to stay the name of the workflow that starts the publishing, and trlc-gui found that PyPI doesn't support publishing from a workflow that others call.
- **How master changes**: here a release is a commit pushed straight to master, and a pull request may land as several commits. The gate forbids that push, so releases need a way through until delivery is ready: the release commit goes through the gate, or the owner's bypass stays until then.
- **CodeQL** is required before a merge here, and trlc-gui doesn't use it. The gate's App bypasses the ruleset, so the gate has to read CodeQL's result for the commit itself.
- **The release settings clash**:
  - trlc-gui's releases can't change once they are published, but release.yml attaches `roadmap.zip` after that. The files have to be on a draft first. The GUI's macOS archive is added even later, after publishing (see [macos-beta](../archive/macos-beta.md)).
  - its `v*` tags can only be made or moved with a deploy key, so the owner couldn't move the floating `v3`.
  - a release that a workflow makes with its own token doesn't start release.yml, so nothing would reach npm.

To decide with the product owner, with the answer suggested so far:
- the project's name, and its license. trlc-gui is GPL-3.0 and this repo is MIT. Suggested: MIT, once it is clear that all of the code can be relicensed.
- how repos use it. Suggested: shared workflows pinned to a version, plus a small config file, so that a fix reaches every repo as a pull request that updates the version. Copied files are simpler, but drift apart.
- which parts are shared, and which each repo provides. Suggested: the gate, the settings and the release decisions are shared; the checks, the builds and the publishing jobs are the repo's own.
- whether every merge that changes a product releases it, or a person starts each release. Suggested: every merge, as in trlc-gui. Then also: who writes the CHANGELOG's dated entry, when the GUI's hand checks happen, and how the CLI goes out before a GUI that needs it.
- how the CLI and the GUI keep versions of their own, and whether versions come from tags alone, as in trlc-gui, or stay in the code. [dev-version](dev-version.md) ships first and puts a `-dev` version there, so the design starts from that and says whether it stays.
- whether trlc-gui moves to the shared project too. Suggested: yes, as an item in its own roadmap, or there are two copies to maintain.
- how the gate is repaired when the gate itself is broken. In trlc-gui the owner turns the ruleset off by hand.
- how a change to the shared project is tested before the repos get it. Suggested: a trial repo.
- who can change the shared project, since its code runs beside each repo's App key. Suggested: each repo pins it to a full commit hash.
- whether the GUI's Windows tests still don't block a merge, and whether skipping unaffected jobs happens inside the one check command or around it.

Done when:
- each question above is answered, here or as a decision in decisions.md where it cuts across items.
- the implementation items are filed, each small enough to ship on its own and due for the shared-ci milestone, in buckets agreed with the product owner. Check and gate come before delivery. They include the changes to CLAUDE.md's workflow and to cli/CONTRIBUTING.md's release steps.
- it is settled which work happens in the new project's repo, and how this roadmap tracks it, since `depends_on` can't name an item in another repo.
