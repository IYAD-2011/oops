//! Append-only history of operations, stored as JSON Lines.

use crate::json::{self, quote, Val};
use crate::store;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};

/// One recorded file operation.
///
/// * `rm`: `orig` was moved to `stored` inside the trash.
/// * `mv`: `orig` was moved to `dest`; if `dest` already existed it was
///   moved to `over` in the trash first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub batch: String,
    pub time: u64,
    pub op: String,
    pub orig: String,
    pub stored: String,
    pub dest: String,
    pub over: String,
}

impl Entry {
    pub fn to_line(&self) -> String {
        format!(
            "{{\"batch\":{},\"time\":{},\"op\":{},\"orig\":{},\"stored\":{},\"dest\":{},\"over\":{}}}",
            quote(&self.batch),
            self.time,
            quote(&self.op),
            quote(&self.orig),
            quote(&self.stored),
            quote(&self.dest),
            quote(&self.over),
        )
    }

    pub fn from_line(line: &str) -> Option<Entry> {
        let m = json::parse_flat(line)?;
        let get = |k: &str| match m.get(k) {
            Some(Val::Str(v)) => Some(v.clone()),
            _ => None,
        };
        Some(Entry {
            batch: get("batch")?,
            time: match m.get("time") {
                Some(Val::Num(n)) => *n,
                _ => return None,
            },
            op: get("op")?,
            orig: get("orig")?,
            stored: get("stored").unwrap_or_default(),
            dest: get("dest").unwrap_or_default(),
            over: get("over").unwrap_or_default(),
        })
    }
}

/// Consecutive entries sharing a batch id: what one command invocation did.
#[derive(Debug)]
pub struct Batch {
    pub id: String,
    pub idxs: Vec<usize>,
}

pub fn batches(all: &[Entry]) -> Vec<Batch> {
    let mut out: Vec<Batch> = Vec::new();
    for (i, e) in all.iter().enumerate() {
        if let Some(b) = out.last_mut() {
            if b.id == e.batch {
                b.idxs.push(i);
                continue;
            }
        }
        out.push(Batch { id: e.batch.clone(), idxs: vec![i] });
    }
    out
}

pub fn read_all() -> io::Result<Vec<Entry>> {
    let path = store::log_path()?;
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        match Entry::from_line(line) {
            Some(e) => out.push(e),
            None => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("history log is corrupted at line {} ({})", n + 1, path.display()),
                ))
            }
        }
    }
    Ok(out)
}

pub fn append(entry: &Entry) -> io::Result<()> {
    let path = store::log_path()?;
    let mut f = OpenOptions::new().create(true).append(true).open(path)?;
    let mut line = entry.to_line();
    line.push('\n');
    f.write_all(line.as_bytes())?;
    f.sync_all()
}

/// Replace the whole log atomically (write temp file, then rename).
pub fn rewrite(entries: &[Entry]) -> io::Result<()> {
    let path = store::log_path()?;
    let tmp = path.with_extension("jsonl.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        for e in entries {
            f.write_all(e.to_line().as_bytes())?;
            f.write_all(b"\n")?;
        }
        f.sync_all()?;
    }
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_roundtrip() {
        let e = Entry {
            batch: "0001-1".into(),
            time: 1_700_000_000,
            op: "mv".into(),
            orig: "/tmp/we ird\"name\\.txt".into(),
            stored: String::new(),
            dest: "/tmp/ملف.txt".into(),
            over: "/x/y".into(),
        };
        assert_eq!(Entry::from_line(&e.to_line()), Some(e));
    }

    #[test]
    fn batches_group_consecutive_ids() {
        let mk = |b: &str| Entry {
            batch: b.into(),
            time: 0,
            op: "rm".into(),
            orig: "/a".into(),
            stored: "/s".into(),
            dest: String::new(),
            over: String::new(),
        };
        let all = vec![mk("1"), mk("1"), mk("2"), mk("3"), mk("3")];
        let b = batches(&all);
        assert_eq!(b.len(), 3);
        assert_eq!(b[0].idxs, vec![0, 1]);
        assert_eq!(b[2].idxs, vec![3, 4]);
    }
}
