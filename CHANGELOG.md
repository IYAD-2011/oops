# Changelog

All notable changes to oops are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- Bumped the version to `0.1.1` so the interrupted npm publication can complete: npm permanently forbids re-publishing `0.1.0`, and the missing pieces (`oops-undo-win32-x64` and the `oops-undo` launcher) must ship under a version number the registry has never seen. The release check also requires the git tag to equal the `Cargo.toml` version exactly, so the tag must be `v0.1.1`.

## [0.1.0] - 2026-12-17

### Added

- `oops rm [-rfv] PATH...`: safe delete — files and directories (symlinks included) are moved to a private trash (`~/.local/share/oops/trash`, `%LOCALAPPDATA%\oops` on Windows) instead of being destroyed. `*` and `?` are expanded by oops itself on Windows, where the shell does not do it.
- `oops mv [-fv] SRC... DEST`: move and rename like `mv`; anything that would be overwritten is kept first, so even an overwrite is fully undoable.
- Undo: `oops` takes the latest operation back, `oops undo N` undoes a specific one from `oops list`. One invocation is one undo step (`oops rm a b c` is restored together). Undo never overwrites: if something already exists at the target path, it refuses and keeps the entry.
- `oops git reset --hard [COMMIT]`: snapshots uncommitted changes under `refs/oops/` (pinned so `git gc` cannot drop them) before resetting; undo restores them — staged files included — and only when the working tree is clean at that moment.
- `oops git clean -f[dx] [PATH...]`: files git would delete go to the oops trash instead.
- `oops clean [--days N | --all] [-n]`: permanent deletion of old trash to reclaim space (default 30 days). Automatic cleanup is opt-in only, via `OOPS_RETENTION_DAYS`.
- Safety hardening: history-supplied paths are verified against the trash after resolving `..` and parent symlinks, so a hand-edited `log.jsonl` can never make oops delete, move, or restore anything outside its own trash.
- Distribution: prebuilt binaries for Windows x64, Linux x64/arm64 and macOS x64/arm64 via `npm install -g oops-undo`, `cargo install oops-cli`, an `install.sh` with SHA-256 verification, or manual download from GitHub Releases.
- CI on Linux, macOS and Windows with `fail-fast` disabled, and a release workflow that builds static binaries (musl/MSVC), attaches SHA-256 checksums to the GitHub release, publishes npm packages with provenance, and publishes to crates.io.

### Notes

- The `v0.1.0` npm publication was interrupted by registry and infrastructure errors: the four `oops-undo-<platform>` packages for macOS and Linux were published, but `oops-undo-win32-x64` and the `oops-undo` launcher were not. npm never allows re-publishing the same version number, so the completed distribution ships as `v0.1.1`.

[0.1.0]: https://github.com/IYAD-2011/oops/releases/tag/v0.1.0
[Unreleased]: https://github.com/IYAD-2011/oops/compare/v0.1.0...HEAD
