//! `oops` / `oops undo [N]`: take an operation back.

use crate::log::{self, Entry};
use crate::store::{self, invalid};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;

pub fn run(args: &[String]) -> io::Result<i32> {
    let n: usize = match args {
        [] => 1,
        [a] => a
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| invalid(format!("invalid entry number '{a}'")))?,
        _ => return Err(invalid("usage: oops undo [N]")),
    };

    let all = log::read_all()?;
    let batches = log::batches(&all);
    if batches.is_empty() {
        eprintln!("oops: nothing to undo");
        return Ok(1);
    }
    if n > batches.len() {
        return Err(invalid(format!("no entry {n} (history has {})", batches.len())));
    }

    let batch = &batches[batches.len() - n];
    let mut done: HashSet<usize> = HashSet::new();
    let mut code = 0;
    for &i in batch.idxs.iter().rev() {
        match undo_entry(&all[i]) {
            Ok(msg) => {
                println!("{msg}");
                done.insert(i);
            }
            Err(e) => {
                eprintln!("oops: {}", store::describe(&e));
                code = 1;
            }
        }
    }

    if !done.is_empty() {
        let remaining: Vec<Entry> = all
            .iter()
            .enumerate()
            .filter(|(i, _)| !done.contains(i))
            .map(|(_, e)| e.clone())
            .collect();
        log::rewrite(&remaining)?;
    }
    Ok(code)
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// History is a plain text file; never trust it to name paths outside the trash.
fn ensure_in_trash(p: &Path) -> io::Result<()> {
    match store::inside_trash(p, &store::trash_dir()?) {
        Ok(true) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()), // nothing there; callers report it
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("history entry points outside the oops trash ('{}'); refusing", p.display()),
        )),
    }
}

fn undo_entry(e: &Entry) -> io::Result<String> {
    let orig = Path::new(&e.orig);
    match e.op.as_str() {
        "rm" => {
            let stored = Path::new(&e.stored);
            if !exists(stored) {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("backup of '{}' is missing, cannot restore", e.orig),
                ));
            }
            ensure_in_trash(stored)?;
            if exists(orig) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("cannot restore '{}': something already exists there", e.orig),
                ));
            }
            if let Some(parent) = orig.parent() {
                fs::create_dir_all(parent)?;
            }
            store::move_path(stored, orig)?;
            store::prune_if_empty(stored.parent());
            Ok(format!("restored '{}'", e.orig))
        }
        "mv" => {
            let dest = Path::new(&e.dest);
            if !e.over.is_empty() {
                ensure_in_trash(Path::new(&e.over))?;
            }
            if !exists(dest) {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("cannot undo move: '{}' no longer exists", e.dest),
                ));
            }
            if exists(orig) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("cannot move back to '{}': something already exists there", e.orig),
                ));
            }
            if let Some(parent) = orig.parent() {
                fs::create_dir_all(parent)?;
            }
            store::move_path(dest, orig)?;
            let mut msg = format!("moved '{}' back to '{}'", e.dest, e.orig);
            if !e.over.is_empty() {
                let over = Path::new(&e.over);
                if exists(over) {
                    store::move_path(over, dest)?;
                    store::prune_if_empty(over.parent());
                    msg.push_str(" (restored the file it had overwritten)");
                } else {
                    msg.push_str(" (warning: the overwritten file's backup is missing)");
                }
            }
            Ok(msg)
        }
        "git-reset" => crate::commands::git::undo_reset(e),
        other => Err(io::Error::new(io::ErrorKind::InvalidData, format!("unknown operation '{other}' in history"))),
    }
}
