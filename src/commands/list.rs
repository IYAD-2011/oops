//! `oops list`: show what can be undone, newest first.

use crate::log::{self, Entry};
use crate::store::{self, invalid};
use std::io;

pub fn run(args: &[String]) -> io::Result<i32> {
    if !args.is_empty() {
        return Err(invalid("usage: oops list"));
    }
    let all = log::read_all()?;
    let batches = log::batches(&all);
    if batches.is_empty() {
        println!("oops: history is empty");
        return Ok(0);
    }
    let now = store::now_secs();
    println!("{:>3}  {:<8} {:<3} WHAT", "#", "WHEN", "OP");
    for (rank, b) in batches.iter().rev().enumerate() {
        let first = &all[b.idxs[0]];
        let what = if b.idxs.len() == 1 {
            describe(first)
        } else {
            format!("{} (+{} more)", describe(first), b.idxs.len() - 1)
        };
        println!("{:>3}  {:<8} {:<3} {}", rank + 1, ago(now.saturating_sub(first.time)), first.op, what);
    }
    Ok(0)
}

fn describe(e: &Entry) -> String {
    match e.op.as_str() {
        "mv" => format!("{} -> {}", e.orig, e.dest),
        "git-reset" => format!("git reset --hard in {}", e.orig),
        _ => e.orig.clone(),
    }
}

fn ago(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s}s ago"),
        s if s < 3600 => format!("{}m ago", s / 60),
        s if s < 86_400 => format!("{}h ago", s / 3600),
        s => format!("{}d ago", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::ago;

    #[test]
    fn ago_formats() {
        assert_eq!(ago(5), "5s ago");
        assert_eq!(ago(120), "2m ago");
        assert_eq!(ago(7200), "2h ago");
        assert_eq!(ago(172_800), "2d ago");
    }
}
