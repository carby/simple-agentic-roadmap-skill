+++
id = "gui-release"
title = "Release the GUI as prebuilt binaries per platform"
bucket = "now"
rank = 19
filed = 2026-11-25
milestone = ["gui-preview"]
depends_on = ["gui-scaffold", "gui-ci-builds"]
updated = 2026-11-30
+++

The GUI ships as prebuilt binaries per platform, as [gui-breakdown](../archive/gui-breakdown.md) leans, from its own release pipeline in this repo (see [decisions.md](../decisions.md), 2026-11-23).

- A release on the GUI's tag prefix, set up by [monorepo-move](../archive/monorepo-move.md), attaches binaries for macOS, Linux and Windows, never moving the CLI's `v` tags. The builds themselves come from [gui-ci-builds](../archive/gui-ci-builds.md): this item adds the tag trigger and the release, not the cross-platform build.
- Install docs say how to get the binary, and that it needs the CLI installed, since it drives the CLI as a subprocess.

Done when a tagged GUI release attaches the binaries and the docs are published. This release is what reaches the gui-preview milestone.

**2026-12-01:** the pipeline, built on a branch after #49 merged. What it settled:
- **A pushed tag is the whole release.** `.github/workflows/gui-release.yml` runs on `gui-v*` tags: it checks that the tag names `gui/Cargo.toml`'s version (or that version with `-rc.N`, released as a prerelease for a trial), builds all three platforms, and only then creates the release with the archives and `SHA256SUMS`, as a draft, and publishes it with `--latest=false`. No release is ever public without its binaries, and `releases/latest` stays the CLI's. release.yml, tied to npm, is untouched.
- **The archives:** one folder each, with the binary, LICENSE and a README.txt; `.tar.gz` for Linux and macOS, so the execute bit survives, and `.zip` for Windows.
- **Platforms:** Linux x86_64 built on Ubuntu 22.04, so it needs glibc 2.35 (Ubuntu 22.04, Debian 12; not RHEL 9). GitHub may retire that runner in 2027; cargo-zigbuild or a container is the way out. macOS is Apple Silicon only: no Intel build, no universal binary. Windows links the C runtime statically (`gui/.cargo/config.toml`), so it starts without the Visual C++ runtime.
- **Left for [gui-windows-polish](gui-windows-polish.md):** the console window, the process tree on a timeout, and anything the hand test of `roadmap.cmd` turns up. The README lists them as known issues.
- **The CLI comes first:** the GUI needs `export`, so the CLI's next release, 3.0.0 (a major: `check` got stricter and `list --json` changed shape, with a new `v3` tag), ships before the first GUI release. The item closes when `gui-v0.1.0` is out, and that reaches gui-preview.
