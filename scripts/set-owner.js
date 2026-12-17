#!/usr/bin/env node
"use strict";
// Usage: node scripts/set-owner.js <github-user-or-org>
// Replaces the OWNER placeholder in the repository's files.
const fs = require("node:fs");
const path = require("node:path");

const owner = process.argv[2];
if (!owner || !/^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$/.test(owner)) {
  console.error("usage: node scripts/set-owner.js <github-user-or-org>");
  process.exit(2);
}
const ROOT = path.resolve(__dirname, "..");
const SKIP = new Set([".git", "target", "node_modules"]);
let files = 0;
(function walk(dir) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (SKIP.has(e.name)) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) walk(p);
    else if (/\.(md|json|sh|toml|ya?ml)$/.test(e.name) && p !== __filename) {
      const t = fs.readFileSync(p, "utf8");
      const n = t.replace(/\bOWNER\b/g, owner);
      if (n !== t) {
        fs.writeFileSync(p, n);
        files++;
      }
    }
  }
})(ROOT);
console.log(`replaced OWNER with ${owner} in ${files} file(s)`);
