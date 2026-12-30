#!/usr/bin/env bash
# Adds the macOS archive, and SHA256SUMS-macos for it, to the published
# release $TAG: `gui-attach.sh <archive>`. macOS is built alongside the
# release and can arrive late, or be run again, so:
# - an archive that is up is never replaced: someone may have downloaded it,
#   and another build of the same source has another digest.
# - the checksum goes up before the archive, so there is no moment when the
#   archive is up without one.
# - no other asset is touched, and neither is the release itself.
set -euo pipefail

: "${TAG:?}" "${GITHUB_REPOSITORY:?}" "${GH_TOKEN:?}"

sums=SHA256SUMS-macos

fail() {
  echo "::error::$*"
  exit 1
}

[ $# = 1 ] || fail "usage: gui-attach.sh <archive>"
archive=$1
[ -f "$archive" ] || fail "No archive at $archive"
name=$(basename "$archive")
# The upload can replace an asset of the same name, so only macOS's.
case $name in
  roadmap-gui-*-macos-*.tar.gz) ;;
  *) fail "$name is not a macOS archive of the GUI" ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/local" "$tmp/published"
cp "$archive" "$tmp/local/$name"

# Sets `id`, or `draft`. The list of releases, not releases/tags/$TAG: that
# one can't tell a draft from no release. gh only prints rows; what they mean
# is decided here.
find_release() {
  local releases row_id row_draft row_tag
  releases=$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=100" --paginate \
    --jq '.[] | "\(.id) \(.draft) \(.tag_name)"') ||
    fail "gh couldn't list the releases, so nothing was changed"
  id=
  draft=
  while read -r row_id row_draft row_tag; do
    [ "$row_tag" = "$TAG" ] || continue
    if [ "$row_draft" = false ]; then
      id=$row_id
    else
      draft=yes
    fi
  done <<<"$releases"
}

# This can run seconds after publishing, before GitHub's list shows it.
for wait in 5 10 20 0; do
  find_release
  [ -z "$id" ] || break
  [ "$wait" = 0 ] || sleep "$wait"
done
if [ -z "$id" ]; then
  [ -z "$draft" ] || fail "The release $TAG is only a draft: publish it, then run this again"
  fail "There is no release $TAG to add $name to"
fi

assets=$(gh api "repos/$GITHUB_REPOSITORY/releases/$id/assets?per_page=100" --paginate \
  --jq '.[] | "\(.state) \(.name)"') ||
  fail "gh couldn't list the assets of $TAG, so nothing was changed"
# An asset whose upload broke off is listed too, in another state: it counts
# as missing.
has_archive=
has_sums=
while read -r state asset; do
  case $asset in
    "$name" | "$sums") ;;
    *) continue ;;
  esac
  if [ "$state" != uploaded ]; then
    echo "$asset is on the release half-uploaded (state $state): it counts as missing"
    [ "$asset" != "$name" ] || has_archive=half
  elif [ "$asset" = "$name" ]; then
    has_archive=yes
  else
    has_sums=yes
  fi
done <<<"$assets"

# Fetches one published asset into $tmp/published.
download() {
  gh release download "$TAG" --repo "$GITHUB_REPOSITORY" --pattern "$1" --dir "$tmp/published" ||
    fail "gh couldn't download $1 from $TAG"
}

# `upload <file> [--clobber]`
upload() {
  local file=$1
  shift
  echo "Uploading $(basename "$file")"
  gh release upload "$TAG" "$file" --repo "$GITHUB_REPOSITORY" "$@" ||
    fail "gh couldn't upload $(basename "$file") to $TAG; run this again"
}

# The line that sha256sum -c reads, with the bare file name.
checksum() {
  (cd "$1" && sha256sum "$name")
}

if [ "$has_archive" = yes ]; then
  echo "$name is already on $TAG: it stays as it is"
  download "$name"
  published=$(checksum "$tmp/published")
  if [ -z "$has_sums" ]; then
    echo "$sums is missing: making it from the published archive"
    echo "$published" > "$tmp/$sums"
    # --clobber only ever replaces a half-uploaded one here.
    upload "$tmp/$sums" --clobber
  else
    download "$sums"
    [ "$(cat "$tmp/published/$sums")" = "$published" ] ||
      fail "The published $name doesn't match the published $sums; neither was changed"
    echo "The published $name matches $sums: nothing to do"
  fi
  exit 0
fi

local_sum=$(checksum "$tmp/local")
echo "$local_sum" > "$tmp/$sums"
# A checksum left by an earlier run may be of another build.
upload "$tmp/$sums" --clobber
if [ "$has_archive" = half ]; then
  upload "$tmp/local/$name" --clobber
else
  upload "$tmp/local/$name"
fi

download "$name"
[ "$(checksum "$tmp/published")" = "$local_sum" ] ||
  fail "The published $name is not the one that was uploaded; delete it from $TAG and run this again"
echo "Added $name and $sums to $TAG"
