#!/usr/bin/env node
"use strict";
// Thin launcher: finds the prebuilt binary shipped in the platform package
// that npm installed next to this one, and runs it. No postinstall scripts,
// no network access at run time.

const { spawnSync } = require("node:child_process");
const fs = require("node:fs");

const PLATFORMS = {
  // Scoped platform packages: npm's spam detection permanently rejects the
  // unscoped oops-undo-win32-x64 name, so every platform binary ships under
  // the maintainer's npm scope. Keep in sync with scripts/npm-stage.js.
  "linux-x64": "@iyad_2011/oops-undo-linux-x64",
  "linux-arm64": "@iyad_2011/oops-undo-linux-arm64",
  "darwin-x64": "@iyad_2011/oops-undo-darwin-x64",
  "darwin-arm64": "@iyad_2011/oops-undo-darwin-arm64",
  "win32-x64": "@iyad_2011/oops-undo-win32-x64",
};

const key = `${process.platform}-${process.arch}`;
const pkg = PLATFORMS[key];
if (!pkg) {
  console.error(
    `oops: no prebuilt binary for ${key}.\n` +
      `Supported: ${Object.keys(PLATFORMS).join(", ")}.\n` +
      `Build from source instead: cargo install oops-cli`
  );
  process.exit(1);
}

const isWin = process.platform === "win32";
let bin;
try {
  bin = require.resolve(`${pkg}/bin/${isWin ? "oops.exe" : "oops"}`);
} catch (_) {
  console.error(
    `oops: the platform package "${pkg}" is not installed.\n` +
      `This usually means npm skipped optional dependencies (--omit=optional).\n` +
      `Reinstall with optional dependencies enabled, or use: cargo install oops-cli`
  );
  process.exit(1);
}

if (!isWin) {
  try {
    fs.accessSync(bin, fs.constants.X_OK);
  } catch (_) {
    try {
      fs.chmodSync(bin, 0o755);
    } catch (e) {
      console.error(`oops: ${bin} is not executable and could not be fixed: ${e.message}`);
      process.exit(1);
    }
  }
}

const r = spawnSync(bin, process.argv.slice(2), { stdio: "inherit" });
if (r.error) {
  console.error(`oops: failed to run ${bin}: ${r.error.message}`);
  process.exit(1);
}
if (r.signal) {
  process.kill(process.pid, r.signal);
} else {
  process.exit(r.status === null ? 1 : r.status);
}
