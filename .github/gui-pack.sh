#!/usr/bin/env bash
# Packs the release build of the GUI into dist/: one folder with the binary,
# the licence and a pointer to the install docs, as a .tar.gz, or a .zip on
# Windows. Run from gui/, after `cargo build --release`. gui-release.yml's
# build jobs share it, so it has to run on macOS's bash 3.2 and on Git Bash.
set -euo pipefail

: "${VERSION:?}" "${NAME:?}" "${EXE:?}" "${RUNNER_OS:?}" "${GITHUB_REPOSITORY:?}"

dir="roadmap-gui-$VERSION-$NAME"
# 7z adds to an archive that is already there, so none may be.
rm -rf "dist/$dir" "dist/$dir.zip" "dist/$dir.tar.gz"
mkdir -p "dist/$dir"
cp "target/release/$EXE" ../LICENSE "dist/$dir/"

readme="dist/$dir/README.txt"
printf '%s\n\n' "roadmap-gui $VERSION for $NAME: a gitk-style window onto a repo's roadmap." > "$readme"
case $NAME in
  macos-*)
    printf '%s\n%s\n\n' \
      "The macOS build is a beta, for Apple Silicon only. It is tested and built" \
      "for releases, not for every change." >> "$readme"
    ;;
esac
cat >> "$readme" <<EOF
It needs the roadmap CLI, 3.0.0 or later, and 3.1.0 to edit: npm install -g simple-agentic-roadmap-skill
Run it inside a repo, or give it a folder: roadmap-gui [PATH] [--cli "<command>"]

Installing, and what each platform needs:
https://github.com/${GITHUB_REPOSITORY}/blob/master/gui/README.md#installing
EOF

cd dist
if [ "$RUNNER_OS" = Windows ]; then
  7z a -tzip "$dir.zip" "$dir" >/dev/null
else
  # No ._* AppleDouble files from macOS's tar.
  COPYFILE_DISABLE=1 tar -czf "$dir.tar.gz" "$dir"
fi
rm -r "$dir"
ls -l
