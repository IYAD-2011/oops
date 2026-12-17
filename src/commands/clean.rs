//! `oops clean`: permanently delete old trash to reclaim disk space.
//! This is the only place oops ever deletes your data for real.

use crate::log;
use crate::store::{self, invalid};
use std::fs;
use std::io;
use std::path::Path;

const DAY: u64 = 86_400;

pub fn run(args: &[String]) -> io::Result<i32> {
    let mut days: u64 = 30;
    let mut dry = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--all" => days = 0,
            "-n" | "--dry-run" => dry = true,
            "--days" => {
                let v = it.next().ok_or_else(|| invalid("--days needs a number"))?;
                days = v.parse().map_err(|_| invalid(format!("invalid number of days '{v}'")))?;
            }
            other => return Err(invalid(format!("unsupported option '{other}'"))),
        }
    }
    let (count, bytes) = sweep(days, dry)?;
    let verb = if dry { "would remove" } else { "removed" };
    if count == 0 {
        println!("oops: nothing to clean");
    } else {
        println!("oops: {verb} {count} entr{} older than {days} day(s), freeing {}", if count == 1 { "y" } else { "ies" }, human(bytes));
    }
    Ok(0)
}

/// Opt-in automatic cleanup: set OOPS_RETENTION_DAYS=30 (>= 1) to enable.
/// Best effort; never fails the command that called it.
pub fn auto() {
    let days = std::env::var("OOPS_RETENTION_DAYS").ok().and_then(|v| v.trim().parse::<u64>().ok());
    if let Some(d) = days.filter(|&d| d >= 1) {
        let _ = sweep(d, false);
    }
}

/// Delete entries older than `days`. Returns (entries, bytes freed).
pub fn sweep(days: u64, dry: bool) -> io::Result<(usize, u64)> {
    let trash = store::trash_dir()?;
    let cutoff = store::now_secs().saturating_sub(days.saturating_mul(DAY));
    let all = log::read_all()?;
    let mut keep = Vec::with_capacity(all.len());
    let (mut count, mut bytes) = (0usize, 0u64);

    for e in all {
        if e.time > cutoff || !matches!(e.op.as_str(), "rm" | "mv") {
            keep.push(e);
            continue;
        }
        for p in [&e.stored, &e.over] {
            if p.is_empty() {
                continue;
            }
            let path = Path::new(p);
            // Only ever delete inside the trash, even if the log was edited by hand.
            // The check resolves `..` and symlinks; a plain prefix test would not.
            match store::inside_trash(path, &trash) {
                Ok(true) => {}
                Err(err) if err.kind() == io::ErrorKind::NotFound => continue, // already gone
                _ => {
                    eprintln!("oops: skipping '{p}': outside the trash directory");
                    continue;
                }
            }
            bytes += size_of(path);
            if !dry {
                match store::remove_recursive(path) {
                    Ok(()) => store::prune_if_empty(path.parent()),
                    Err(err) if err.kind() == io::ErrorKind::NotFound => {}
                    Err(err) => eprintln!("oops: cannot delete '{p}': {}", store::describe(&err)),
                }
            }
        }
        count += 1;
        if dry {
            keep.push(e);
        }
    }
    if !dry && count > 0 {
        log::rewrite(&keep)?;
    }
    Ok((count, bytes))
}

fn size_of(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::read_dir(p)
            .map(|rd| rd.flatten().map(|e| size_of(&e.path())).sum())
            .unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

fn human(b: u64) -> String {
    const U: [&str; 4] = ["B", "KB", "MB", "GB"];
    let (mut v, mut i) = (b as f64, 0);
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{b} B") } else { format!("{v:.1} {}", U[i]) }
}

#[cfg(test)]
mod tests {
    use super::human;

    #[test]
    fn human_sizes() {
        assert_eq!(human(0), "0 B");
        assert_eq!(human(1023), "1023 B");
        assert_eq!(human(1536), "1.5 KB");
        assert_eq!(human(5 * 1024 * 1024), "5.0 MB");
    }
}
