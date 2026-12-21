#!/usr/bin/env node
"use strict";
// Usage: node scripts/bump-version.js 0.2.0
// Updates the oops-cli version in Cargo.toml AND Cargo.lock together:
// CI builds with --locked, which fails if the two disagree.
const fs = require("node:fs");
const path = require("node:path");

const next = process.argv[2];
if (!/^\d+\.\d+\.\d+$/.test(next || "")) {
  console.error("usage: node scripts/bump-version.js X.Y.Z");
  process.exit(2);
}
const root = path.resolve(__dirname, "..");
const re = /(name = "oops-cli"\r?\nversion = ")(\d+\.\d+\.\d+)(")/;
let old = null;
for (const f of ["Cargo.toml", "Cargo.lock"]) {
  const p = path.join(root, f);
  if (!fs.existsSync(p)) {
    console.warn(`${f} not found, skipped`);
    continue;
  }
  const text = fs.readFileSync(p, "utf8");
  const m = text.match(re);
  if (!m) {
    console.error(`${f}: could not find the oops-cli version`);
    process.exit(1);
  }
  old = old || m[2];
  fs.writeFileSync(p, text.replace(re, (_all, a, _v, c) => a + next + c));
}
console.log(`version ${old} -> ${next} in Cargo.toml and Cargo.lock`);
