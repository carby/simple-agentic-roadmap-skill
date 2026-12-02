# roadmap-skill

A simple roadmap for your repo, kept by your agent. It is built **KISS style**:
Markdown files sorted into three buckets, **Now**, **Next** and **Later**, and
nothing more. You stay the product owner: the agent suggests, you decide.

The full documentation is in [`docs/`](docs/index.md), which you can also open
as an Obsidian vault.

## Quick start

Install the CLI once per machine (Node 22 or later), then set up each repo
from its root. `init` sets up `roadmap/`, pins the version the repo runs in
`roadmap/roadmap.toml`, and installs the skill for Claude Code and the tools
that read `.agents/skills/`:

```bash
npm install -g simple-agentic-roadmap-skill
roadmap init --tools claude,agents
printf '.claude/skills/\n.agents/skills/\n' >> .gitignore
git add .gitignore roadmap
```

In a Node repo you can pin it as a dev dependency instead
(`npm install -D simple-agentic-roadmap-skill`, then `npx --no -- roadmap init`);
see [Install](docs/install.md).

Then put this in your repo's `CLAUDE.md` (or `AGENTS.md`), so a missing skill
is a visible failure instead of an agent quietly improvising:

```markdown
### Roadmap

The roadmap lives in `roadmap/` and is managed with the `roadmap` skill from
the `simple-agentic-roadmap-skill` package. Use `/roadmap` for any change to
it. If the skill isn't available, run `roadmap update` (installing the CLI
with `npm install -g simple-agentic-roadmap-skill` first if needed), or stop
and tell the user. Don't edit `roadmap/items/` or `roadmap/archive/` by hand
without it. Verify with `roadmap check`.
```

Why each step matters, and other ways to install, are in
[Install](docs/install.md) and [Install alternatives](docs/install-alternatives.md).

## Slash commands

| Command | What it does |
|---|---|
| `/roadmap` | Shows what's in Now, Next and Later, and suggests what to pick up. |
| `/roadmap init` | Sets up `roadmap/` in this repo. |
| `/roadmap new <what>` | Files a new item, in a bucket you confirm. |
| `/roadmap move <id> <bucket>` | Reprioritises an item. `move <id> <rank>` re-ranks it within its bucket. |
| `/roadmap close <id>` | Archives finished or declined work, with the reason. |
| `/roadmap check` | Validates the roadmap and fixes what it can. |
| `/roadmap <question>` | Answers from the roadmap and `done.md`. |

More in [Slash commands](docs/slash-commands.md).

## Documentation

| Note | What's in it |
|---|---|
| [Concepts](docs/concepts.md) | items, buckets, closing, and what the roadmap deliberately leaves out |
| [Slash commands](docs/slash-commands.md) | every `/roadmap` action, in detail |
| [Install](docs/install.md) | the npm dev dependency, `init`, and the `CLAUDE.md` note |
| [Install alternatives](docs/install-alternatives.md) | global install, 1.x submodules, the Claude app zip, and why a plain clone isn't an install |
| [Upgrading](docs/upgrading.md) | bumping the package and running `update`; spotting drift; migrating from 1.x |
| [Checking your roadmap](docs/checking.md) | `check`, `index`, the `[generated]` failure, append-only archives |
| [CI](docs/ci.md) | GitHub Actions, GitLab CI, pre-commit |
| [Rule tags](docs/rule-tags.md) | reading a `check` failure |
| [Configuration](docs/configuration.md) | `roadmap.toml`: refs and milestones |
| [JSON output](docs/json.md) | `export`, `list --json`, `check --json` and the write commands' `--json` for a GUI or a script |

## What's in here

| Path | For |
|---|---|
| `SKILL.md`, `references/conventions.md` | the agent: when to use the roadmap, the workflows, the rules |
| `src/`, `bin/roadmap.js` | the `roadmap` CLI: `init`, `update`, `new`, `move`, `close`, `index`, `check` (Node 22+) |
| `assets/template/` | what `init` writes into your repo |
| `action.yml`, at the repo root | a GitHub Action that runs `check` |
| `docs/` | the documentation, as an Obsidian vault |
| `test/`, `CONTRIBUTING.md`, and `roadmap/` at the repo root | for working on the skill: its test suite, its own roadmap, and how to develop and release |

Originally extracted from the roadmap of the snakestream project.

## Contributing

Working on the skill itself? [CONTRIBUTING.md](CONTRIBUTING.md) covers running
this repo's tests, adding a rule, CI and releasing.

## License

[MIT](LICENSE) © 2026 Tommy Derngren
