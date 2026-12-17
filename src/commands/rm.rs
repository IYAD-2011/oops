//! `oops rm`: move files to the oops trash instead of deleting them.

use crate::log::{self, Entry};
use crate::store::{self, invalid};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;

pub fn run(args: &[String]) -> io::Result<i32> {
    let mut force = false;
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
            "--recursive" => {}
            "--force" => force = true,
            "--verbose" => verbose = true,
            s if s.starts_with("--") => return Err(invalid(format!("unsupported option '{s}'"))),
            s => {
                for c in s[1..].chars() {
                    match c {
                        'r' | 'R' => {}
                        'f' => force = true,
                        'v' => verbose = true,
                        _ => return Err(invalid(format!("unsupported option '-{c}'"))),
                    }
                }
            }
        }
    }

    let expanded = store::expand_globs(&paths);
    let paths: Vec<&str> = expanded.iter().map(String::as_str).collect();
    if paths.is_empty() {
        return if force { Ok(0) } else { Err(invalid("missing operand")) };
    }

    let data = store::data_dir()?;
    let batch = store::new_batch_id();
    let batch_dir = store::trash_dir()?.join(&batch);
    let mut code = 0;

    for (i, arg) in paths.iter().enumerate() {
        if let Err(e) = remove_one(arg, i, &batch, &batch_dir, &data, force, verbose) {
            eprintln!("oops: cannot remove '{arg}': {}", store::describe(&e));
            code = 1;
        }
    }
    store::prune_if_empty(Some(&batch_dir));
    crate::commands::clean::auto();
    Ok(code)
}

fn remove_one(
    arg: &str,
    i: usize,
    batch: &str,
    batch_dir: &Path,
    data: &Path,
    force: bool,
    verbose: bool,
) -> io::Result<()> {
    let missing_ok = |e: &io::Error| force && e.kind() == io::ErrorKind::NotFound;

    let abs = match store::absolute(arg) {
        Ok(p) => p,
        Err(e) if missing_ok(&e) => return Ok(()),
        Err(e) => return Err(e),
    };
    match fs::symlink_metadata(&abs) {
        Ok(_) => {}
        Err(e) if missing_ok(&e) => return Ok(()),
        Err(e) => return Err(e),
    }
    if data.starts_with(&abs) || abs.starts_with(data) {
        return Err(invalid("refusing to remove oops's own storage"));
    }

    let orig = store::path_str(&abs)?;
    let name = abs.file_name().expect("absolute() always yields a file name");
    fs::create_dir_all(batch_dir)?;
    let mut stored_name = OsString::from(format!("{i}_"));
    stored_name.push(name);
    let stored = batch_dir.join(stored_name);
    let stored_s = store::path_str(&stored)?;

    store::move_path(&abs, &stored)?;
    let entry = Entry {
        batch: batch.to_string(),
        time: store::now_secs(),
        op: "rm".into(),
        orig,
        stored: stored_s,
        dest: String::new(),
        over: String::new(),
    };
    if let Err(e) = log::append(&entry) {
        // Never leave a file in the trash with no record of it.
        let _ = store::move_path(&stored, &abs);
        return Err(e);
    }
    if verbose {
        println!("removed '{arg}'");
    }
    Ok(())
}
