//! Where oops keeps things, and how it moves files around safely.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn invalid(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, msg.into())
}

/// Error text without the noisy " (os error N)" suffix.
pub fn describe(e: &io::Error) -> String {
    let s = e.to_string();
    match s.find(" (os error") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

/// Root directory for oops data. Created (private) on first use.
/// Resolution order: `$OOPS_HOME`, `$XDG_DATA_HOME/oops`, `~/.local/share/oops`.
pub fn data_dir() -> io::Result<PathBuf> {
    let base = if let Some(p) = env_path("OOPS_HOME") {
        PathBuf::from(p)
    } else if let Some(p) = env_path("XDG_DATA_HOME") {
        PathBuf::from(p).join("oops")
    } else if let Some(p) = default_base() {
        p
    } else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "cannot locate data directory: set OOPS_HOME (or HOME, LOCALAPPDATA on Windows)",
        ));
    };
    let base = if base.is_absolute() { base } else { std::env::current_dir()?.join(base) };
    create_private_dir(&base.join("trash"))?;
    canon(&base)
}

fn env_path(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

#[cfg(windows)]
fn default_base() -> Option<PathBuf> {
    env_path("LOCALAPPDATA")
        .map(|p| PathBuf::from(p).join("oops"))
        .or_else(|| env_path("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Local").join("oops")))
}

#[cfg(not(windows))]
fn default_base() -> Option<PathBuf> {
    env_path("HOME").map(|h| PathBuf::from(h).join(".local/share/oops"))
}

/// `fs::canonicalize`, minus the `\\?\` prefix Windows adds (when it is safe to drop).
pub fn canon(p: &Path) -> io::Result<PathBuf> {
    fs::canonicalize(p).map(simplify)
}

#[cfg(windows)]
fn simplify(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(strip_verbatim) {
        Some(s) => PathBuf::from(s),
        None => p,
    }
}

#[cfg(not(windows))]
fn simplify(p: PathBuf) -> PathBuf {
    p
}

#[cfg_attr(not(windows), allow(dead_code))]
fn strip_verbatim(s: &str) -> Option<String> {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return Some(format!(r"\\{rest}"));
    }
    let rest = s.strip_prefix(r"\\?\")?;
    let b = rest.as_bytes();
    // Keep the prefix for very long paths: only it lifts the 260 character limit.
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' && rest.len() < 240 {
        Some(rest.to_string())
    } else {
        None
    }
}

/// True only if `path` lives strictly inside `trash` after every `..` and every
/// symlink in its parent directories is resolved. A lexical `starts_with` is not
/// enough: `trash/../../x` and `trash/link-to-elsewhere/x` both pass it.
/// The final component is never followed, so a symlink in the trash is judged
/// by where it sits, not by where it points. `trash` must already be canonical.
/// A parent directory that no longer exists is reported as `NotFound`.
pub fn inside_trash(path: &Path, trash: &Path) -> io::Result<bool> {
    use std::path::Component;
    if path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Ok(false);
    }
    let (Some(parent), Some(_name)) = (path.parent(), path.file_name()) else {
        return Ok(false);
    };
    Ok(canon(parent)?.starts_with(trash))
}

/// `*` matches any run of characters and `?` exactly one.
pub fn glob_match(pat: &str, name: &str, case_insensitive: bool) -> bool {
    let norm = |c: char| if case_insensitive { c.to_ascii_lowercase() } else { c };
    let p: Vec<char> = pat.chars().map(norm).collect();
    let n: Vec<char> = name.chars().map(norm).collect();
    let (mut pi, mut ni) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ni < n.len() {
        if pi < p.len() && p[pi] != '*' && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ni;
            pi += 1;
        } else if let Some(sp) = star {
            pi = sp + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Expand a wildcard in the last path component. Anything else, or a pattern
/// that matches nothing, passes through unchanged.
pub fn expand_one(arg: &str, case_insensitive: bool) -> Vec<String> {
    if !arg.contains(['*', '?']) || fs::symlink_metadata(arg).is_ok() {
        return vec![arg.to_string()];
    }
    let (dir, pat) = match arg.rfind(['/', '\\']) {
        Some(i) => (&arg[..=i], &arg[i + 1..]),
        None => ("", arg),
    };
    if dir.contains(['*', '?']) {
        return vec![arg.to_string()];
    }
    let read = fs::read_dir(if dir.is_empty() { "." } else { dir });
    let mut hits: Vec<String> = match read {
        Ok(rd) => rd
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| glob_match(pat, n, case_insensitive))
            .collect(),
        Err(_) => Vec::new(),
    };
    hits.sort();
    if hits.is_empty() {
        vec![arg.to_string()]
    } else {
        hits.into_iter().map(|n| format!("{dir}{n}")).collect()
    }
}

/// cmd.exe and PowerShell do not expand `*.txt` for programs, so oops does it
/// itself on Windows. On Unix the shell already did, and this is a no-op.
pub fn expand_globs(args: &[&str]) -> Vec<String> {
    if !cfg!(windows) {
        return args.iter().map(|s| s.to_string()).collect();
    }
    args.iter().flat_map(|a| expand_one(a, true)).collect()
}

pub fn trash_dir() -> io::Result<PathBuf> {
    Ok(data_dir()?.join("trash"))
}

pub fn log_path() -> io::Result<PathBuf> {
    Ok(data_dir()?.join("log.jsonl"))
}

#[cfg(unix)]
fn create_private_dir(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(path)
}

#[cfg(not(unix))]
fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)
}

pub fn path_str(p: &Path) -> io::Result<String> {
    p.to_str()
        .map(str::to_owned)
        .ok_or_else(|| invalid(format!("path is not valid UTF-8 (not supported yet): {}", p.display())))
}

/// Absolute form of a user-supplied path: the parent directory is fully
/// resolved, the final component is kept as-is (so symlinks are never
/// followed). Refuses `/`, `.`, `..` and anything without a file name.
pub fn absolute(arg: &str) -> io::Result<PathBuf> {
    let p = Path::new(arg);
    let name = p
        .file_name()
        .ok_or_else(|| invalid(format!("refusing to operate on '{arg}'")))?;
    let parent = match p.parent() {
        Some(x) if !x.as_os_str().is_empty() => x.to_path_buf(),
        _ => PathBuf::from("."),
    };
    Ok(canon(&parent)?.join(name))
}

pub fn new_batch_id() -> String {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("{:013}-{}", ms, std::process::id())
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn is_cross_device(e: &io::Error) -> bool {
    match e.raw_os_error() {
        Some(18) if cfg!(unix) => true,
        Some(17) if cfg!(windows) => true,
        _ => false,
    }
}

/// Move `src` to `dst` (which must not exist). Uses an atomic rename and
/// falls back to copy + delete across filesystems. On failure `src` is left
/// untouched.
pub fn move_path(src: &Path, dst: &Path) -> io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if is_cross_device(&e) => {
            if let Err(copy_err) = copy_recursive(src, dst) {
                let _ = remove_recursive(dst);
                return Err(copy_err);
            }
            remove_recursive(src)
        }
        Err(e) => Err(e),
    }
}

pub fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        copy_symlink(src, dst)
    } else if ft.is_dir() {
        fs::create_dir(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
        fs::set_permissions(dst, meta.permissions())
    } else if ft.is_file() {
        fs::copy(src, dst).map(|_| ())
    } else {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            format!("special file not supported: {}", src.display()),
        ))
    }
}

#[cfg(unix)]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(src)?, dst)
}

#[cfg(windows)]
fn copy_symlink(src: &Path, dst: &Path) -> io::Result<()> {
    let target = fs::read_link(src)?;
    if fs::metadata(src).map(|m| m.is_dir()).unwrap_or(false) {
        std::os::windows::fs::symlink_dir(target, dst)
    } else {
        std::os::windows::fs::symlink_file(target, dst)
    }
}

#[cfg(not(any(unix, windows)))]
fn copy_symlink(_src: &Path, _dst: &Path) -> io::Result<()> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "symlinks are not supported on this platform"))
}

pub fn remove_recursive(path: &Path) -> io::Result<()> {
    let ft = fs::symlink_metadata(path)?.file_type();
    if ft.is_symlink() {
        // Windows directory symlinks need remove_dir; harmless elsewhere.
        fs::remove_file(path).or_else(|_| fs::remove_dir(path))
    } else if ft.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Remove a directory only if it is empty; ignore every failure.
pub fn prune_if_empty(dir: Option<&Path>) {
    if let Some(d) = dir {
        let _ = fs::remove_dir(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("oops-unit-{}-{}-{}", tag, std::process::id(), now_secs()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn copy_recursive_handles_files_dirs_and_symlinks() {
        let root = tmp("copy");
        let src = root.join("src");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.txt"), "hello").unwrap();
        fs::write(src.join("sub/b.txt"), "world").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("a.txt", src.join("link")).unwrap();

        let dst = root.join("dst");
        copy_recursive(&src, &dst).unwrap();
        assert_eq!(fs::read_to_string(dst.join("a.txt")).unwrap(), "hello");
        assert_eq!(fs::read_to_string(dst.join("sub/b.txt")).unwrap(), "world");
        #[cfg(unix)]
        assert_eq!(fs::read_link(dst.join("link")).unwrap(), PathBuf::from("a.txt"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn absolute_refuses_special_names() {
        for bad in ["/", ".", "..", "a/.."] {
            assert!(absolute(bad).is_err(), "{bad} should be refused");
        }
    }

    #[test]
    fn describe_strips_os_error_suffix() {
        let e = io::Error::from_raw_os_error(2);
        assert!(!describe(&e).contains("os error"));
    }

    #[test]
    fn glob_matching() {
        assert!(glob_match("*.txt", "a.txt", false));
        assert!(glob_match("*.txt", ".txt", false));
        assert!(!glob_match("*.txt", "a.txt.bak", false));
        assert!(glob_match("a?c", "abc", false));
        assert!(!glob_match("a?c", "ac", false));
        assert!(glob_match("*", "", false));
        assert!(glob_match("a*b*c", "aXXbYYc", false));
        assert!(!glob_match("a*b*c", "aXXbYY", false));
        assert!(glob_match("*.TXT", "a.txt", true));
        assert!(!glob_match("*.TXT", "a.txt", false));
        assert!(glob_match("ملف*", "ملف عربي.txt", false));
    }

    #[test]
    fn expand_one_expands_only_real_wildcards() {
        let root = tmp("glob");
        let mut files = vec!["b.txt", "a.txt", "c.log"];
        if !cfg!(windows) {
            files.push("*.weird"); // '*' is not a legal file name character on Windows
        }
        for f in files {
            fs::write(root.join(f), "").unwrap();
        }
        let r = root.to_str().unwrap();
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            expand_one(&format!("{r}{sep}*.txt"), false),
            vec![format!("{r}{sep}a.txt"), format!("{r}{sep}b.txt")]
        );
        // No match: unchanged, so the caller reports a normal "no such file".
        assert_eq!(expand_one(&format!("{r}{sep}*.zip"), false), vec![format!("{r}{sep}*.zip")]);
        // A file literally named like a pattern wins over expansion (on Windows no such
        // file can exist, and the pattern simply matches nothing: same result).
        assert_eq!(expand_one(&format!("{r}{sep}*.weird"), false), vec![format!("{r}{sep}*.weird")]);
        assert_eq!(expand_one("plain.txt", false), vec!["plain.txt".to_string()]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn strips_windows_verbatim_prefix() {
        assert_eq!(strip_verbatim(r"\\?\C:\Users\me"), Some(r"C:\Users\me".to_string()));
        assert_eq!(strip_verbatim(r"\\?\UNC\srv\share\x"), Some(r"\\srv\share\x".to_string()));
        assert_eq!(strip_verbatim(r"C:\Users\me"), None);
        assert_eq!(strip_verbatim(r"\\?\Volume{1234}\x"), None);
        let long = format!(r"\\?\C:\{}", "a".repeat(300));
        assert_eq!(strip_verbatim(&long), None);
    }
}
