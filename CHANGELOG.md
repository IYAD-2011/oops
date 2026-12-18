# Changelog

All notable changes to oops are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-18

### Added

- npm installation: oops is now on npm as [`oops-undo`](https://www.npmjs.com/package/oops-undo) — `npm install -g oops-undo` installs prebuilt binaries for Windows (x64), Linux (x64, arm64) and macOS (x64, arm64). No Rust toolchain and no install scripts required; the publish is npm-provenance attested.
- This changelog.

### Fixed

- npm distribution: v0.1.0 was never published to the npm registry (the v0.1.0 release only produced GitHub archives), so `npm install -g oops-undo` cannot download 0.1.0. npm always installs 0.1.1 or later. If you need exactly 0.1.0, download the archives from the [v0.1.0 release](https://github.com/IYAD-2011/oops/releases/tag/v0.1.0).

## [0.1.0] - 2026-12-17

### Added

- `oops rm` and `oops mv`: drop-in replacements for the shell commands that record every operation, so one word takes it back.
- Undo interface: `oops` (undo the latest step), `oops list`, `oops undo N`.
- Git integration: `oops git reset --hard` and `oops git clean -f[dx]` snapshot your work first, so the operation can be undone.
- `oops clean [--days N | --all]` to permanently delete trash older than N days (default 30), with `-n` for a dry-run preview.
- Prebuilt binaries for Windows (x64), Linux (x64, arm64) and macOS (x64, arm64), plus a SHA-256-verified shell installer for Linux and macOS.
