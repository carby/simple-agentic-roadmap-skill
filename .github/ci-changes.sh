#!/usr/bin/env bash
# What this CI run compares with, and so which jobs it needs. Run from the
# repo root, on a checkout with full history. Appends `cli=`, `gui=`,
# `platforms=`, `action=` (from ci-areas.sh) and `green=` to $GITHUB_OUTPUT.
#
# `green` is the newest commit of master, before this one, that a whole CI run
# passed: a full SHA, `none`, or `error` when GitHub couldn't be asked.
#
# - A pull request changes what its merge commit has over its first parent.
#   It looks up `green` too, only so that a missing token or permission shows
#   before the merge.
# - A push to master is compared with `green`, not with the previous push:
#   otherwise a push that breaks something is hidden by a green one after it
#   that doesn't touch it. Without a `green`, everything runs.
# - Anything else, a run by hand included, runs everything.
#
# A diff that fails ends the script, so that it never reads as "no change".
set -euo pipefail

: "${GITHUB_EVENT_NAME:?}" "${GITHUB_REF:?}" "${GITHUB_REPOSITORY:?}" "${GITHUB_OUTPUT:?}"
areas_sh=$(dirname "$0")/ci-areas.sh

# Sets `green`. Not called in `$(...)`, which would swallow the warning.
find_green() {
  local runs event branch conclusion sha head
  head=$(git rev-parse HEAD)
  # gh only prints the runs: the filtering is here, where the tests reach it.
  if ! runs=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?branch=master&status=success&per_page=100" \
    --jq '.workflow_runs[] | "\(.event) \(.head_branch) \(.conclusion) \(.head_sha)"'); then
    green=error
    echo "::warning::Couldn't list CI's runs, so the last green commit of master is unknown"
    return
  fi
  # Newest first, so the first that passes is the one.
  while read -r event branch conclusion sha; do
    case $event in
      push | workflow_dispatch) ;;
      *) continue ;;
    esac
    if [ "$branch" != master ] || [ "$conclusion" != success ]; then continue; fi
    if ! [[ $sha =~ ^[0-9a-f]{40}$ ]] || [ "$sha" = "$head" ]; then continue; fi
    # A commit that a force push removed is missing, or no longer an ancestor.
    git cat-file -e "$sha^{commit}" 2>/dev/null || continue
    git merge-base --is-ancestor "$sha" HEAD || continue
    green=$sha
    return
  done <<<"$runs"
}

green=none
if [ "$GITHUB_EVENT_NAME" = pull_request ] || [ "$GITHUB_REF" = refs/heads/master ]; then
  find_green
fi
echo "Last green commit of master before this one: $green"

# No base means everything.
base=
case $GITHUB_EVENT_NAME in
  pull_request)
    base=HEAD^1
    echo "Pull request: comparing with the branch it merges into ($base)"
    ;;
  push)
    if [ "$GITHUB_REF" != refs/heads/master ]; then
      echo "Push to $GITHUB_REF: every job runs"
    elif [ "$green" = none ] || [ "$green" = error ]; then
      echo "Push to master with no green commit to compare with: every job runs"
    else
      base=$green
      echo "Push to master: comparing with the last green commit, so that nothing since it goes untested"
    fi
    ;;
  *) echo "$GITHUB_EVENT_NAME: every job runs" ;;
esac

paths=
if [ -n "$base" ]; then
  # On its own line: errexit ends the script here if the diff fails.
  paths=$(git diff --no-renames --name-only "$base" HEAD)
fi
# No path, from no base or an empty diff, is everything to ci-areas.sh.
areas=$("$areas_sh" <<<"$paths")

printf '%s\ngreen=%s\n' "$areas" "$green" | tee -a "$GITHUB_OUTPUT"
