# oops-undo

An undo button for dangerous shell commands. Installs the `oops` command.

```sh
npm install -g oops-undo

oops rm -rf build/ notes.txt   # moves to the oops trash instead of deleting
oops                           # take it back
```

Prebuilt binaries for Windows (x64), Linux and macOS (x64 and arm64); no Rust needed.
Full documentation: https://github.com/IYAD-2011/oops#readme
