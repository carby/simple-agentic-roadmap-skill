+++
id = "gui-test-fixture"
title = "The GUI's tests use their own fixture, not this repo's roadmap"
filed = 2026-12-29
milestone = ["shared-ci"]
closed = 2026-12-29
outcome = "shipped"
shipped_as = "#71"
reason = "as-planned"

[refs]
files = ["gui/src/snapshot.rs", "gui/tests/fixtures/queue-states/roadmap/roadmap.toml", "gui/README.md", ".github/workflows/ci.yml"]
+++

Six of the GUI's tests run the real CLI and read this repo's own `roadmap/`. That has two costs:
- **Any change to the roadmap can affect the GUI's tests**, so CI builds and tests the GUI, about 55 s, for a change that only files an item. [ci-test-areas](../items/ci-test-areas.md) can't skip that until the tests read something of their own.
- **They pass without testing anything when `ROADMAP_CLI` is missing.** Each prints "skipped" and returns, so if CI's workflow lost that line, nothing would check that the GUI can read what the CLI writes, and CI would stay green.

`gui/tests/fixtures/queue-states` can't simply take over, because it is thinner than the real roadmap: its open items hold no links, so the test that follows a page's links would check nothing. It also lacks refs and close reasons, and has only three closed items. The queue test and the hand checks in gui/README.md depend on exactly which rows it has, so it stays as it is, and a second fixture, `linked`, takes the real roadmap's place.

The tests are `the_real_cli_exports_parse` (snapshot.rs), `the_real_cli_exports_build_every_state` (queue.rs), `the_real_cli_exports_draw_every_node` (graph.rs), `the_real_cli_exports_build_every_page` (page.rs), `the_real_cli_exports_build_every_milestone` (milestones.rs) and `the_real_cli_checks_the_fixture` (check.rs).

Done when:
- no GUI test reads `roadmap/`.
- a new fixture, `gui/tests/fixtures/linked`, has what the tests got from the real roadmap: links to open and archived items, to decisions.md and to the web, refs, close reasons, and dated notes, and a deeper chain of dependencies.
- the assertions in graph.rs that name this repo's items name the new fixture's instead.
- the six tests fail in CI's Linux job when `ROADMAP_CLI` is missing. A local `cargo test` still skips them and says so, as gui/README.md describes, and so do the macOS and Windows jobs.
- CI's Linux GUI job checks out the repo without `roadmap/`, so a test that starts reading it fails in its own pull request. A pull request that only touches `roadmap/` no longer runs that job.
- gui/README.md's section on tests says what they read now.

## Test plan

- [x] In a copy without `roadmap/`, and with `ROADMAP_CLI` set, `cargo test -- --include-ignored` passes with none ignored (by hand)
- [x] With `ROADMAP_CLI` unset, the way CI's Linux job runs the tests fails, and a plain `cargo test` passes and reports the six as ignored (by hand)
- [x] Breaking a link in the fixture fails the page test, which shows that it follows them (by hand)

**2026-12-29: shipped in #71, as planned.** The six tests read the new linked fixture through one shared helper, which fails without ROADMAP_CLI, and assertions on the fixture's links, refs, close reason, dated notes and dependency chain keep it from being thinned out unseen. CI's Linux GUI job leaves roadmap/ out with a sparse checkout, and ci-areas.sh no longer runs that job for roadmap/. One gap is left: without --include-ignored in ci.yml the six tests are skipped and CI stays green, and only a comment there says so.
