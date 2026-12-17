//! `oops mv`: move files like `mv`, but remember how to move them back.
//! A file that would be overwritten is stashed in the trash first.

use crate::log::{self, Entry};
use crate::store::{self, invalid};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub fn run(args: &[String]) -> io::Result<i32> {
    let mut verbose = false;
    let mut paths: Vec<&str> = Vec::new();
    let mut opts_done = false;

    for a in args {
        if opts_done || a == "-" || !a.starts_with('-') {
            paths.push(a);
            continue;
        }
        match a.as_str() {
            "--" => opts_done = true,
            "--force" => {}
            "--verbose" => verbose = true,
            s if s.starts_with("--") => return Err(invalid(format!("unsupported option '{s}'"))),
            s => {
                for c in s[1..].chars() {
                    match c {
                        'f' => {}
                        'v' => verbose = true,
                        _ => return Err(invalid(format!("unsupported option '-{c}'"))),
                    }
                }
            }
        }
    }

    match paths.len() {
        0 => return Err(invalid("missing file operand")),
        1 => return Err(invalid(format!("missing destination file operand after '{}'", paths[0]))),
        _ => {}
    }
    let (dest_arg, srcs) = paths.split_last().expect("len >= 2");
    let expanded = store::expand_globs(srcs);
    let srcs: Vec<&str> = expanded.iter().map(String::as_str).collect();
    let dest_abs = store::absolute(dest_arg)?;
    let dest_is_dir = fs::metadata(&dest_abs).map(|m| m.is_dir()).unwrap_or(false);
    if srcs.len() > 1 && !dest_is_dir {
        return Err(invalid(format!("target '{dest_arg}' is not a directory")));
    }

    let data = store::data_dir()?;
    let batch = store::new_batch_id();
    let batch_dir = store::trash_dir()?.join(&batch);
    let mut code = 0;

    for (i, arg) in srcs.iter().enumerate() {
        if let Err(e) = move_one(arg, i, &batch, &batch_dir, &data, &dest_abs, dest_is_dir, verbose) {
            eprintln!("oops: cannot move '{arg}': {}", store::describe(&e));
            code = 1;
        }
    }
    store::prune_if_empty(Some(&batch_dir));
    crate::commands::clean::auto();
    Ok(code)
}

#[allow(clippy::too_many_arguments)]
fn move_one(
    arg: &str,
    i: usize,
    batch: &str,
    batch_dir: &Path,
    data: &Path,
    dest_abs: &Path,
    dest_is_dir: bool,
    verbose: bool,
) -> io::Result<()> {
    let src = store::absolute(arg)?;
    let smeta = fs::symlink_metadata(&src)?;
    let target: PathBuf = if dest_is_dir {
        dest_abs.join(src.file_name().expect("absolute() always yields a file name"))
    } else {
        dest_abs.to_path_buf()
    };

    if data.starts_with(&src) || src.starts_with(data) || target.starts_with(data) {
        return Err(invalid("refusing to touch oops's own storage"));
    }
    if target == src {
        return Err(invalid(format!("'{}' and '{}' are the same file", src.display(), target.display())));
    }
    if smeta.is_dir() && target.starts_with(&src) {
        return Err(invalid("cannot move a directory into itself"));
    }

    // If something is already at the target, stash it so undo can bring it back.
    let mut stash: Option<PathBuf> = None;
    match fs::symlink_metadata(&target) {
        Ok(tm) => {
            if tm.is_dir() || smeta.is_dir() {
                return Err(invalid(format!(
                    "cannot overwrite '{}': a directory is involved",
                    target.display()
                )));
            }
            fs::create_dir_all(batch_dir)?;
            let mut n = OsString::from(format!("{i}_over_"));
            n.push(target.file_name().expect("target has a file name"));
            let over = batch_dir.join(n);
            store::move_path(&target, &over)?;
            stash = Some(over);
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    let restore_stash = |stash: &Option<PathBuf>| {
        if let Some(o) = stash {
            let _ = store::move_path(o, &target);
        }
    };

    let orig = store::path_str(&src)?;
    let dest = store::path_str(&target)?;
    let over = match &stash {
        Some(p) => store::path_str(p)?,
        None => String::new(),
    };

    if let Err(e) = store::move_path(&src, &target) {
        restore_stash(&stash);
        return Err(e);
    }
    let entry = Entry {
        batch: batch.to_string(),
        time: store::now_secs(),
        op: "mv".into(),
        orig,
        stored: String::new(),
        dest,
        over,
    };
    if let Err(e) = log::append(&entry) {
        let _ = store::move_path(&target, &src);
        restore_stash(&stash);
        return Err(e);
    }
    if verbose {
        println!("'{arg}' -> '{}'", target.display());
    }
    Ok(())
}
