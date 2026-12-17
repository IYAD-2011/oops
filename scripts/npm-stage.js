#!/usr/bin/env node
"use strict";
// Usage: node scripts/npm-stage.js <artifactsDir> <outDir> [version]
//
// <artifactsDir> contains one directory per platform, `bin-<key>/oops` (`oops.exe` on Windows),
// e.g. bin-linux-x64/oops (this is what the release workflow downloads).
// Produces <outDir>/oops-undo (main package) and <outDir>/oops-undo-<key>
// for every platform found. The version defaults to Cargo.toml's.

const fs = require("node:fs");
const path = require("node:path");

const ROOT = path.resolve(__dirname, "..");
const PLATFORMS = {
  "linux-x64": { os: "linux", cpu: "x64", exe: "oops" },
  "linux-arm64": { os: "linux", cpu: "arm64", exe: "oops" },
  "darwin-x64": { os: "darwin", cpu: "x64", exe: "oops" },
  "darwin-arm64": { os: "darwin", cpu: "arm64", exe: "oops" },
  "win32-x64": { os: "win32", cpu: "x64", exe: "oops.exe" },
};

function cargoVersion() {
  const m = fs.readFileSync(path.join(ROOT, "Cargo.toml"), "utf8").match(/^version\s*=\s*"([^"]+)"/m);
  if (!m) throw new Error("cannot read version from Cargo.toml");
  return m[1];
}

function main() {
  const [artifacts, out, versionArg] = process.argv.slice(2);
  if (!artifacts || !out) {
    console.error("usage: npm-stage.js <artifactsDir> <outDir> [version]");
    process.exit(2);
  }
  const version = versionArg || cargoVersion();
  if (versionArg && versionArg !== cargoVersion()) {
    throw new Error(`version ${versionArg} does not match Cargo.toml (${cargoVersion()})`);
  }
  const main = JSON.parse(fs.readFileSync(path.join(ROOT, "npm/oops-undo/package.json"), "utf8"));
  const license = path.join(ROOT, "LICENSE");

  fs.rmSync(out, { recursive: true, force: true });
  const staged = [];

  for (const [key, meta] of Object.entries(PLATFORMS)) {
    const bin = path.join(artifacts, `bin-${key}`, meta.exe);
    if (!fs.existsSync(bin)) continue;
    const name = `oops-undo-${key}`;
    const dir = path.join(out, name);
    fs.mkdirSync(path.join(dir, "bin"), { recursive: true });
    fs.copyFileSync(bin, path.join(dir, "bin", meta.exe));
    fs.chmodSync(path.join(dir, "bin", meta.exe), 0o755);
    fs.copyFileSync(license, path.join(dir, "LICENSE"));
    fs.writeFileSync(path.join(dir, "README.md"), `# ${name}\n\nPrebuilt \`oops\` binary for ${key}. Install \`oops-undo\` instead.\n`);
    fs.writeFileSync(
      path.join(dir, "package.json"),
      JSON.stringify(
        {
          name,
          version,
          description: `The oops binary for ${key}`,
          os: [meta.os],
          cpu: [meta.cpu],
          files: ["bin", "README.md", "LICENSE"],
          license: main.license,
          repository: main.repository,
          homepage: main.homepage,
        },
        null,
        2
      ) + "\n"
    );
    staged.push(key);
  }
  if (staged.length === 0) throw new Error(`no binaries found under ${artifacts} (expected bin-<platform>/oops)`);

  const dir = path.join(out, "oops-undo");
  fs.cpSync(path.join(ROOT, "npm/oops-undo"), dir, { recursive: true });
  fs.copyFileSync(license, path.join(dir, "LICENSE"));
  main.version = version;
  main.optionalDependencies = Object.fromEntries(staged.map((k) => [`oops-undo-${k}`, version]));
  fs.writeFileSync(path.join(dir, "package.json"), JSON.stringify(main, null, 2) + "\n");

  console.log(`staged oops-undo@${version} with platforms: ${staged.join(", ")}`);
}

main();
