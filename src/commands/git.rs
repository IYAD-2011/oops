//! `oops git reset --hard` and `oops git clean`: the two git commands that
//! destroy uncommitted work, made undoable.
//!
//! * reset --hard: before running it, snapshot tracked changes with
//!   `git stash create` (pinned under refs/oops/ so gc cannot drop it) and
//!   remember the old HEAD. Undo resets back and re-applies the snapshot.
//! * clean: the files git would delete are moved to the oops trash instead,
//!   exactly like `oops rm`, so undo is a normal restore.

use crate::commands::rm;
use crate::log::{self, Entry};
use crate::store::{self, invalid};
use std::io;
use std::path::Path;
use std::process::Command;

const USAGE: &str = "usage: oops git reset --hard [COMMIT]  |  oops git clean -f[dx] [PATH...]";

pub fn run(args: &[String]) -> io::Result<i32> {
    match args.first().map(String::as_str) {
        Some("reset") => reset(&args[1..]),
        Some("clean") => clean(&args[1..]),
        _ => Err(invalid(USAGE)),
    }
}

fn git(dir: Option<&Path>, args: &[&str]) -> io::Result<String> {
    let mut c = Command::new("git");
    if let Some(d) = dir {
        c.current_dir(d);
    }
    let out = c.args(args).output().map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            io::Error::new(io::ErrorKind::NotFound, "git was not found in PATH")
        } else {
            e
        }
    })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    } else {
        Err(io::Error::new(
            io::ErrorKind::Other,
            format!("git {} failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim()),
        ))
    }
}

fn reset(rest: &[String]) -> io::Result<i32> {
    if !rest.iter().any(|a| a == "--hard") {
        return Err(invalid("only 'oops git reset --hard' is needed: other reset modes keep your changes, use plain git"));
    }
    let root = git(None, &["rev-parse", "--show-toplevel"])?;
    let root_path = Path::new(&root);
    let head = git(Some(root_path), &["rev-parse", "--verify", "HEAD"])?;
    // Fallback identity so this works even where git has no user.name/email set;
    // it only labels oops's internal snapshot commit. Empty output = nothing modified.
    let snap = git(
        Some(root_path),
        &["-c", "user.name=oops", "-c", "user.email=oops@localhost", "stash", "create"],
    )?;
    let batch = store::new_batch_id();
    let refname = if snap.is_empty() {
        String::new()
    } else {
        let r = format!("refs/oops/{batch}");
        git(Some(root_path), &["update-ref", &r, &snap])?;
        r
    };

    let status = Command::new("git").arg("reset").args(rest).status()?;
    if !status.success() {
        if !refname.is_empty() {
            let _ = git(Some(root_path), &["update-ref", "-d", &refname]);
        }
        return Ok(status.code().unwrap_or(1));
    }

    let entry = Entry {
        batch,
        time: store::now_secs(),
        op: "git-reset".into(),
        orig: root.clone(),
        stored: head.clone(),
        dest: snap.clone(),
        over: refname,
    };
    if let Err(e) = log::append(&entry) {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            format!(
                "reset done, but recording it failed ({}). Previous HEAD: {head}{}",
                store::describe(&e),
                if snap.is_empty() { String::new() } else { format!(", snapshot of changes: {snap}") }
            ),
        ));
    }
    Ok(0)
}

pub fn undo_reset(e: &Entry) -> io::Result<String> {
    let root = Path::new(&e.orig);
    if !root.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("repository '{}' no longer exists", e.orig)));
    }
    let short = &e.stored[..e.stored.len().min(8)];
    git(Some(root), &["cat-file", "-e", &format!("{}^{{commit}}", e.stored)]).map_err(|_| {
        io::Error::new(io::ErrorKind::NotFound, format!("commit {short} is no longer in '{}'", e.orig))
    })?;
    // `reset --hard` would throw away whatever is there now; never do that silently.
    if !git(Some(root), &["status", "--porcelain", "--untracked-files=no"])?.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("refusing to undo: '{}' has uncommitted changes; commit or stash them first", e.orig),
        ));
    }
    git(Some(root), &["reset", "--hard", &e.stored])?;
    if !e.dest.is_empty() {
        git(Some(root), &["stash", "apply", "--index", &e.dest])?;
    }
    if !e.over.is_empty() {
        let _ = git(Some(root), &["update-ref", "-d", &e.over]);
    }
    Ok(format!(
        "reset '{}' back to {short}{}",
        e.orig,
        if e.dest.is_empty() { "" } else { " and restored your uncommitted changes" }
    ))
}

fn clean(args: &[String]) -> io::Result<i32> {
    let (mut force, mut dry, mut interactive) = (false, false, false);
    for a in args {
        match a.as_str() {
            "--" => break,
            "--force" => force = true,
            "--dry-run" => dry = true,
            "--interactive" => interactive = true,
            s if s.starts_with("--") => {}
            s if s.starts_with('-') => {
                force |= s.contains('f');
                dry |= s.contains('n');
                interactive |= s.contains('i');
            }
            _ => {}
        }
    }
    if interactive {
        return Err(invalid("interactive mode (-i) is not supported; use plain git clean -i"));
    }
    if dry {
        // Nothing is deleted, so there is nothing to protect: just run git.
        let status = Command::new("git").arg("clean").args(args).status()?;
        return Ok(status.code().unwrap_or(1));
    }
    if !force {
        return Err(invalid("refusing to clean: -f is required, same as git"));
    }

    let mut listing_args: Vec<&str> = vec!["-c", "core.quotepath=off", "clean", "-n"];
    listing_args.extend(args.iter().map(String::as_str));
    let listing = git(None, &listing_args)?;

    let mut paths: Vec<String> = Vec::new();
    for line in listing.lines() {
        if let Some(p) = line.strip_prefix("Would remove ") {
            if p.starts_with('"') {
                eprintln!("oops: skipping {p}: names with special characters are not supported here");
            } else {
                paths.push(p.to_string());
            }
        }
    }
    if paths.is_empty() {
        return Ok(0);
    }
    let mut rm_args = vec!["-v".to_string(), "--".to_string()];
    rm_args.extend(paths);
    rm::run(&rm_args)
}
