#!/usr/bin/env bash
# Which of CI's jobs a pull request needs, from the paths it changes, one per
# line on stdin. Prints `cli=`, `gui=`, `platforms=` and `action=`, each
# `true` or `false`, for $GITHUB_OUTPUT, and logs each path's areas on
# stderr. A path not listed runs everything, so a new folder is never
# skipped by mistake.
#
# The map follows what each job reads (cli/CONTRIBUTING.md, "CI", keeps the
# same list):
# - cli: cli/, plus the root's biome.json, action.yml, LICENSE and CLAUDE.md,
#   which its tests read.
# - gui (Linux): gui/, plus cli/, whose build its tests run and whose
#   fixtures they read. It checks out without roadmap/.
# - platforms (gui on macOS and Windows): gui/ alone. Its tests also read
#   cli/test/fixtures/json-schema-1.json, which the Linux job covers, and
#   without ROADMAP_CLI they run no CLI.
# - action: cli/, which it packs, action.yml and roadmap/, which it checks.
set -euo pipefail

cli=false gui=false platforms=false action=false
while IFS= read -r path; do
  [ -n "$path" ] || continue
  case $path in
    cli/* | biome.json) cli=true gui=true action=true areas="cli gui action" ;;
    action.yml) cli=true action=true areas="cli action" ;;
    LICENSE | CLAUDE.md) cli=true areas="cli" ;;
    gui/*) gui=true platforms=true areas="gui platforms" ;;
    roadmap/*) action=true areas="action" ;;
    README.md | .gitignore | .gitattributes | .claude/*) areas="none" ;;
    *) cli=true gui=true platforms=true action=true areas="everything" ;;
  esac
  printf '%s: %s\n' "$path" "$areas" >&2
done
printf 'cli=%s\ngui=%s\nplatforms=%s\naction=%s\n' "$cli" "$gui" "$platforms" "$action"
