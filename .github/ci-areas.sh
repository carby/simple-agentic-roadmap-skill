#!/usr/bin/env bash
# Which of CI's jobs a change needs, from the paths it changes, one per line
# on stdin. Prints `cli=`, `gui=`, `platforms=` and `action=`, each `true` or
# `false`, for $GITHUB_OUTPUT, and logs each path's areas on stderr. A path
# not listed runs everything, so a new folder is never skipped by mistake,
# and so does an empty stdin, so a run that found no change still tests
# something.
#
# The map follows what each job reads (cli/CONTRIBUTING.md, "CI", keeps the
# same list). The quick job runs on every change, so a path that only its
# tests read runs nothing here.
# - none: docs that only quick's tests read, git's and Claude's settings, and
#   the release workflows, which CI can't run.
# - cli only: what `init` installs (SKILL.md, references/, assets/), which
#   only the CLI's tests read, and biome.json, which only it lints with.
# - the rest of cli/: cli, gui, whose tests run its build and read its
#   fixtures, and action, which packs it. Not platforms: its tests run no
#   CLI, and the one fixture they read, cli/test/fixtures/json-schema-1.json,
#   is covered by the gui job on Linux.
# - gui/: gui (Linux) and platforms (macOS and Windows).
# - roadmap/ and action.yml: action, which runs one on the other.
#
# Specific cases come before general ones: the first match wins.
set -euo pipefail

cli=false gui=false platforms=false action=false seen=false
everything() { cli=true gui=true platforms=true action=true; }

while IFS= read -r path; do
  [ -n "$path" ] || continue
  seen=true
  case $path in
    cli/docs/* | cli/README.md | cli/CHANGELOG.md | cli/CONTRIBUTING.md | cli/LICENSE | \
      LICENSE | CLAUDE.md | gui/README.md | README.md | .gitignore | .gitattributes | .claude/* | \
      .github/workflows/release.yml | .github/workflows/gui-release.yml)
      areas="none" ;;
    cli/SKILL.md | cli/references/* | cli/assets/* | biome.json) cli=true areas="cli" ;;
    cli/*) cli=true gui=true action=true areas="cli gui action" ;;
    gui/*) gui=true platforms=true areas="gui platforms" ;;
    roadmap/* | action.yml) action=true areas="action" ;;
    # ci.yml and these scripts too, and a path git quotes, which starts with ".
    *) everything; areas="everything" ;;
  esac
  printf '%s: %s\n' "$path" "$areas" >&2
done

if [ "$seen" = false ]; then
  everything
  echo "no path: everything" >&2
fi
printf 'cli=%s\ngui=%s\nplatforms=%s\naction=%s\n' "$cli" "$gui" "$platforms" "$action"
