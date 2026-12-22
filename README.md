# oops

An undo button for dangerous shell commands.

`oops rm` and `oops mv` work like `rm` and `mv`, but every operation is recorded, so one word takes it back:

```console
$ oops rm -rf build/ notes.txt
$ oops
restored '/home/me/proj/notes.txt'
restored '/home/me/proj/build'
```

## Install

| Method | Command |
|---|---|
| npm (Windows, Linux, macOS) | `npm install -g oops-undo` |
| Shell script (Linux, macOS) | `curl -fsSL https://raw.githubusercontent.com/IYAD-2011/oops/main/install.sh \| sh` |
| Cargo | `cargo install oops-cli` |
| Manual | download `oops-<os>-<arch>.tar.gz` (`oops-win32-x64.zip` on Windows) from the Releases page and put `oops` on your PATH |

All of them install one command: `oops`. The npm package ships prebuilt binaries (no Rust, no install scripts); the shell script verifies a SHA-256 checksum before installing.

> **npm version note:** the `oops-undo` launcher package first appeared on npm in **0.1.1** — earlier releases only ever shipped the Linux/macOS platform packages, so `npm install -g oops-undo` **cannot install 0.1.0**. If you need exactly 0.1.0, download the archives from the [v0.1.0 release](https://github.com/IYAD-2011/oops/releases/tag/v0.1.0).

## Commands

| Command | What it does |
|---|---|
| `oops rm [-rfv] PATH...` | Moves files and directories to the oops trash instead of deleting them |
| `oops mv [-fv] SRC... DEST` | Moves files like `mv`; a file that would be overwritten is kept so it can come back |
| `oops` | Undoes the most recent operation |
| `oops list` | Shows what can be undone, newest first |
| `oops undo N` | Undoes entry N from `oops list` (1 = newest) |
| `oops git reset --hard [COMMIT]` | Runs the reset, but first snapshots your uncommitted changes; undo restores them |
| `oops git clean -f[dx] [PATH...]` | Like `git clean`, but files go to the oops trash instead of being deleted |
| `oops clean [--days N \| --all] [-n]` | Permanently deletes trash older than N days (default 30); `-n` previews |
| `oops shell-init SHELL [--key CHORD] [--list-key CHORD]` | Prints a snippet that binds a key to `oops` (default Alt+z; Ctrl+Shift+z in PowerShell); see [Keyboard shortcut](#keyboard-shortcut-optional) |

One invocation is one undo step: `oops rm a b c` is restored together.

### Windows notes

- `cmd.exe` and PowerShell do not expand wildcards for programs, so oops expands `*` and `?` in file names itself: `oops rm *.log` works as expected.
- Data lives in `%LOCALAPPDATA%\oops`.
- Moving a symlink between drives needs permission to create symlinks (Developer Mode or an elevated shell); everything else works as usual.
- Windows on ARM runs the x64 build through `cargo install oops-cli` only; there is no prebuilt arm64 package yet.

## Keyboard shortcut (optional)

Bind a key so you can undo without typing `oops`. oops never edits your shell profile on its own: `oops shell-init` only prints a snippet, and you decide where it goes.

**bash / zsh (Linux, macOS)**

```sh
oops shell-init bash >> ~/.bashrc      # zsh: oops shell-init zsh >> ~/.zshrc
```

Open a new terminal, then press **Alt+z**. What you were typing is kept: bash puts it in the kill ring (Ctrl+Y pastes it back), zsh brings it back at the next prompt. On macOS Terminal enable *Settings > Profiles > Keyboard > Use Option as Meta key* (iTerm2: *Left Option key = Esc+*), otherwise Option+z types a special character instead.

**PowerShell (Windows, PowerShell 7)**

```powershell
if (!(Test-Path $PROFILE)) { New-Item -ItemType File -Force $PROFILE | Out-Null }
oops shell-init powershell | Add-Content $PROFILE
```

Open a new PowerShell window, then press **Ctrl+Shift+z**. The line you were typing is discarded. If PowerShell reports that running scripts is disabled, run `Set-ExecutionPolicy -Scope CurrentUser RemoteSigned` once. To check that the binding is active: `Get-PSReadLineKeyHandler -Bound | Where-Object Description -like 'Run: oops*'`.

**Choose your own keys**

```sh
oops shell-init bash --key ctrl+x,ctrl+l --list-key alt+l
```

`--key` is the undo key, `--list-key` adds a second key that runs `oops list`. Write a chord as `ctrl+x`, `alt+z`, `ctrl+alt+x`; separate the keys of a sequence with a comma (`ctrl+x,ctrl+o`). Limits: a terminal cannot tell Shift+key from the plain key, so Shift chords (and the default Ctrl+Shift+z) work in PowerShell only; keys the terminal driver may take for itself (Ctrl+C, Ctrl+Z, Ctrl+S, Ctrl+Q, and on macOS also Ctrl+O, Ctrl+Y, Ctrl+V, Ctrl+T, plus the Enter/Tab/Backspace aliases) are refused with an explanation, with or without Alt. `cmd.exe` has no key binding support, so it is not supported.

To remove the shortcut, delete the block between `# >>> oops shell integration` and `# <<< oops shell integration <<<` in your profile. To change it, delete the block and run `oops shell-init` again.

## Safety rules

- Undo never overwrites anything: if something now exists at the original path, oops refuses and keeps the entry so you can retry.
- `oops rm` refuses `/`, `.`, `..` and its own storage.
- A corrupted history log is reported, never silently rewritten.
- Missing parent directories are recreated on restore.
- `oops git reset --hard` is undone only if your working tree is clean at that moment, so undo can never throw away newer work. Snapshots are pinned under `refs/oops/` so `git gc` cannot drop them. Untracked files are not touched by `reset --hard`, so they are not snapshotted.
- `oops clean` only ever deletes inside the oops trash, even if the history file is edited by hand. Cleaning is never automatic unless you set `OOPS_RETENTION_DAYS=30` (>= 1) in your environment.
- Moves across filesystems fall back to copy + delete; the source is only removed after the copy succeeds.

## Where data lives

`$OOPS_HOME`, otherwise `$XDG_DATA_HOME/oops`, otherwise `~/.local/share/oops` (created with mode 0700). History is a JSON Lines file (`log.jsonl`); trashed files are under `trash/`.

## Build

```console
cargo build --release   # ~400 KB binary, no dependencies
cargo test
```

## Status

v0.2: Windows (x64), Linux and macOS; `rm`, `mv`, `git reset --hard`, `git clean`, `clean`, `shell-init`. Planned: shell completions, locking between concurrent runs, Windows arm64.

The Windows build is new: it is exercised by the CI test matrix (`windows-latest`) on every push.

Known limits: paths must be valid UTF-8; concurrent oops processes are not locked against each other.

## License

MIT

## Releasing (maintainers)

1. Bump the version in `Cargo.toml` and `Cargo.lock` together (CI builds with `--locked`, which fails if they disagree), then commit and push:
   ```sh
   node scripts/bump-version.js X.Y.Z
   ```
2. Check the **Actions** tab: the `ci` workflow must be green on Linux, macOS and Windows.
3. Tag the release; the tag must equal `vX.Y.Z` with the version in `Cargo.toml`:
   ```sh
   git tag vX.Y.Z
   git push origin vX.Y.Z
   ```
4. The `release` workflow tests, builds static binaries for Windows, Linux and macOS, creates the GitHub release with SHA-256 checksums, and publishes the npm packages: `oops-undo` plus one scoped `@iyad_2011/oops-undo-<platform>` package per binary (npm's spam detection rejects the unscoped platform names). If a single platform package is rejected, the launcher is still published and the step logs a warning.
5. Verify: `npm install -g oops-undo && oops --version`.

Required repository secret: `NPM_TOKEN`, an npm access token that can publish new packages (a granular token needs read and write on **all** packages, because new package names cannot be selected in advance). Optional: `CARGO_REGISTRY_TOKEN` to also publish to crates.io.

Never move or re-push a tag that has already been published: npm refuses to overwrite a published version. Fix the problem and release the next version instead.

Suggested GitHub "About" text: *An undo button for dangerous shell commands: safe rm, mv, git reset --hard and git clean that you can take back.* Topics: `cli`, `rust`, `undo`, `trash`, `rm`, `git`, `safety`, `npm`.
