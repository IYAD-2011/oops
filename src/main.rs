use oops::commands;
use oops::store::{self, invalid};
use std::io;
use std::process::ExitCode;

const USAGE: &str = "\
oops: an undo button for dangerous shell commands

USAGE:
    oops                  undo the most recent operation
    oops undo [N]         undo entry N from `oops list` (1 = newest)
    oops list             show what can be undone
    oops rm [-rfv] PATH...   move files to the oops trash instead of deleting
    oops mv [-fv] SRC... DEST  move files; an overwritten file can be restored
    oops git reset --hard [COMMIT]   like git, but undoable (restores your changes)
    oops git clean -f[dx] [PATH...]  like git, but files go to the oops trash
    oops shell-init <bash|zsh|powershell> [--key CHORD] [--list-key CHORD]
                          print a snippet that binds a key (default Alt+z; Ctrl+Shift+z in PowerShell) to `oops`
    oops clean [--days N | --all] [-n]  permanently delete trash older than N days (default 30)

Set OOPS_RETENTION_DAYS=30 to clean old trash automatically after rm/mv.
Data lives in $OOPS_HOME, or $XDG_DATA_HOME/oops, or ~/.local/share/oops
(%LOCALAPPDATA%\\oops on Windows).
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result: io::Result<i32> = match args.first().map(String::as_str) {
        None => commands::undo::run(&[]),
        Some("rm") => commands::rm::run(&args[1..]),
        Some("mv") => commands::mv::run(&args[1..]),
        Some("shell-init") => commands::shell_init::run(&args[1..]),
        Some("git") => commands::git::run(&args[1..]),
        Some("clean") => commands::clean::run(&args[1..]),
        Some("undo") => commands::undo::run(&args[1..]),
        Some("list") | Some("--list") | Some("-l") => commands::list::run(&args[1..]),
        Some("-h") | Some("--help") | Some("help") => {
            print!("{USAGE}");
            Ok(0)
        }
        Some("-V") | Some("--version") => {
            println!("oops {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        Some(other) => Err(invalid(format!("unknown command '{other}'"))),
    };

    match result {
        Ok(code) => ExitCode::from(code as u8),
        Err(e) => {
            eprintln!("oops: {}", store::describe(&e));
            if e.kind() == io::ErrorKind::InvalidInput {
                eprintln!("Try 'oops --help' for more information.");
                ExitCode::from(2)
            } else {
                ExitCode::from(1)
            }
        }
    }
}
