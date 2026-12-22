use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

/// An isolated working directory plus a private OOPS_HOME.
struct Sandbox {
    root: PathBuf,
    work: PathBuf,
    home: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("oops-it-{}-{}-{}", std::process::id(), id, nanos));
        let work = root.join("work");
        let home = root.join("home");
        fs::create_dir_all(&work).unwrap();
        Sandbox { root, work, home }
    }
    fn oops(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_oops"))
            .args(args)
            .current_dir(&self.work)
            .env("OOPS_HOME", &self.home)
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    }
    fn oops_env(&self, args: &[&str], key: &str, val: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_oops"))
            .args(args)
            .current_dir(&self.work)
            .env("OOPS_HOME", &self.home)
            .env("HOME", &self.root)
            .env(key, val)
            .output()
            .unwrap()
    }
    /// Plain git in the work dir, with a fixed identity and no global config.
    fn git(&self, args: &[&str]) -> Output {
        let o = Command::new("git")
            .args(args)
            .current_dir(&self.work)
            .env("HOME", &self.root)
            .env("USERPROFILE", &self.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(o.status.success(), "git {:?} failed: {}", args, String::from_utf8_lossy(&o.stderr));
        o
    }
    fn head(&self) -> String {
        String::from_utf8_lossy(&self.git(&["rev-parse", "HEAD"]).stdout).trim().to_string()
    }
    /// Make every history entry (or only line `only`) look `secs` seconds old.
    fn age_log(&self, only: Option<usize>) {
        let log = self.home.join("log.jsonl");
        let text = fs::read_to_string(&log).unwrap();
        let aged: Vec<String> = text
            .lines()
            .enumerate()
            .map(|(i, l)| {
                if only.map_or(true, |o| o == i) {
                    let a = l.find("\"time\":").unwrap() + 7;
                    let b = a + l[a..].find(',').unwrap();
                    format!("{}1{}", &l[..a], &l[b..])
                } else {
                    l.to_string()
                }
            })
            .collect();
        fs::write(log, aged.join("\n") + "\n").unwrap();
    }
    /// Hand-edit the history: point the first entry's "stored" path at `path`.
    fn set_stored(&self, path: &str) {
        let log = self.home.join("log.jsonl");
        let text = fs::read_to_string(&log).unwrap();
        let start = text.find("\"stored\":\"").unwrap() + 10;
        let end = start + text[start..].find('"').unwrap();
        let escaped = path.replace('\\', "\\\\");
        fs::write(&log, format!("{}{}{}", &text[..start], escaped, &text[end..])).unwrap();
    }
    fn oops_has_no_history(&self) -> bool {
        self.log_lines() == 0
    }
    fn log_lines(&self) -> usize {
        fs::read_to_string(self.home.join("log.jsonl")).map(|t| t.lines().count()).unwrap_or(0)
    }
    fn write(&self, rel: &str, content: &str) {
        let p = self.work.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, content).unwrap();
    }
    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.work.join(rel)).unwrap()
    }
    fn exists(&self, rel: &str) -> bool {
        fs::symlink_metadata(self.work.join(rel)).is_ok()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}
fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn rm_then_undo_restores_file() {
    let s = Sandbox::new();
    s.write("a.txt", "precious");
    assert!(s.oops(&["rm", "a.txt"]).status.success());
    assert!(!s.exists("a.txt"));
    let o = s.oops(&[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("restored"));
    assert_eq!(s.read("a.txt"), "precious");
}

#[test]
fn rm_directory_recursively_and_undo() {
    let s = Sandbox::new();
    s.write("proj/src/main.rs", "fn main() {}");
    s.write("proj/README", "hi");
    #[cfg(unix)]
    std::os::unix::fs::symlink("README", s.work.join("proj/link")).unwrap();
    assert!(s.oops(&["rm", "-rf", "proj"]).status.success());
    assert!(!s.exists("proj"));
    assert!(s.oops(&["undo"]).status.success());
    assert_eq!(s.read("proj/src/main.rs"), "fn main() {}");
    assert_eq!(s.read("proj/README"), "hi");
    #[cfg(unix)]
    assert_eq!(fs::read_link(s.work.join("proj/link")).unwrap(), PathBuf::from("README"));
}

#[test]
fn rm_many_files_is_one_undo() {
    let s = Sandbox::new();
    for f in ["a", "b", "c"] {
        s.write(f, f);
    }
    assert!(s.oops(&["rm", "a", "b", "c"]).status.success());
    assert!(!s.exists("a") && !s.exists("b") && !s.exists("c"));
    assert!(s.oops(&[]).status.success());
    assert!(s.exists("a") && s.exists("b") && s.exists("c"));
    let o = s.oops(&[]);
    assert!(!o.status.success());
    assert!(err(&o).contains("nothing to undo"));
}

#[test]
fn rm_missing_fails_but_force_is_quiet() {
    let s = Sandbox::new();
    let o = s.oops(&["rm", "ghost"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("cannot remove 'ghost'"), "{}", err(&o));
    let o = s.oops(&["rm", "-f", "ghost"]);
    assert!(o.status.success(), "{}", err(&o));
    let o = s.oops(&["rm", "-f", "no_such_dir/ghost"]);
    assert!(o.status.success(), "{}", err(&o));
}

#[test]
fn rm_refuses_dangerous_targets() {
    let s = Sandbox::new();
    for bad in ["/", ".", "..", "./"] {
        let o = s.oops(&["rm", "-rf", bad]);
        assert!(!o.status.success(), "{bad} must be refused");
        assert!(err(&o).contains("refusing"), "{bad}: {}", err(&o));
    }
    // Its own storage is off limits too.
    s.oops(&["list"]);
    let home = s.home.to_str().unwrap().to_string();
    let o = s.oops(&["rm", "-rf", &home]);
    assert!(!o.status.success());
    assert!(err(&o).contains("refusing"));
    assert!(s.home.exists());
}

#[test]
fn undo_never_clobbers_existing_file() {
    let s = Sandbox::new();
    s.write("a.txt", "old");
    s.oops(&["rm", "a.txt"]);
    s.write("a.txt", "new");
    let o = s.oops(&[]);
    assert!(!o.status.success());
    assert!(err(&o).contains("already exists"));
    assert_eq!(s.read("a.txt"), "new");
    // The entry is kept, so it can still be undone after the conflict is cleared.
    fs::remove_file(s.work.join("a.txt")).unwrap();
    assert!(s.oops(&[]).status.success());
    assert_eq!(s.read("a.txt"), "old");
}

#[test]
fn mv_then_undo() {
    let s = Sandbox::new();
    s.write("a.txt", "data");
    assert!(s.oops(&["mv", "a.txt", "b.txt"]).status.success());
    assert!(!s.exists("a.txt"));
    assert_eq!(s.read("b.txt"), "data");
    assert!(s.oops(&[]).status.success());
    assert_eq!(s.read("a.txt"), "data");
    assert!(!s.exists("b.txt"));
}

#[test]
fn mv_overwrite_is_fully_undoable() {
    let s = Sandbox::new();
    s.write("a.txt", "A");
    s.write("b.txt", "B");
    assert!(s.oops(&["mv", "a.txt", "b.txt"]).status.success());
    assert_eq!(s.read("b.txt"), "A");
    let o = s.oops(&[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("overwritten"));
    assert_eq!(s.read("a.txt"), "A");
    assert_eq!(s.read("b.txt"), "B");
}

#[test]
fn mv_into_directory_and_multiple_sources() {
    let s = Sandbox::new();
    s.write("x", "1");
    s.write("y", "2");
    fs::create_dir(s.work.join("dir")).unwrap();
    assert!(s.oops(&["mv", "x", "y", "dir"]).status.success());
    assert_eq!(s.read("dir/x"), "1");
    assert_eq!(s.read("dir/y"), "2");
    assert!(s.oops(&[]).status.success());
    assert!(s.exists("x") && s.exists("y"));
    assert!(!s.exists("dir/x") && !s.exists("dir/y"));
}

#[test]
fn mv_errors_match_mv() {
    let s = Sandbox::new();
    s.write("x", "1");
    s.write("y", "2");
    s.write("z", "3");
    let o = s.oops(&["mv", "x", "y", "z"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("not a directory"));
    assert!(!s.oops(&["mv", "x"]).status.success());
    fs::create_dir_all(s.work.join("d/inner")).unwrap();
    let o = s.oops(&["mv", "d", "d/inner/d2"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("into itself"));
    let o = s.oops(&["mv", "x", "x"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("same file"));
}

#[test]
fn undo_specific_entry_and_list() {
    let s = Sandbox::new();
    for f in ["one", "two", "three"] {
        s.write(f, f);
        s.oops(&["rm", f]);
    }
    let list = out(&s.oops(&["list"]));
    let pos = |name: &str| list.find(name).unwrap_or_else(|| panic!("{name} missing in:\n{list}"));
    assert!(pos("three") < pos("two") && pos("two") < pos("one"), "newest first:\n{list}");

    // Entry 2 is "two".
    assert!(s.oops(&["undo", "2"]).status.success());
    assert!(s.exists("two") && !s.exists("one") && !s.exists("three"));
    let o = s.oops(&["undo", "9"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("no entry 9"));
    assert!(!s.oops(&["undo", "0"]).status.success());
    assert!(!s.oops(&["undo", "abc"]).status.success());
}

#[test]
fn list_on_empty_history() {
    let s = Sandbox::new();
    let o = s.oops(&["list"]);
    assert!(o.status.success());
    assert!(out(&o).contains("empty"));
}

#[test]
fn awkward_file_names_roundtrip() {
    let s = Sandbox::new();
    let names = ["with space.txt", "quo\"te.txt", "back\\slash.txt", "ملف عربي.txt", "emoji 🙂.txt", "-dash.txt"];
    // Windows forbids quotes and backslashes in file names.
    for n in names.into_iter().filter(|n| !(cfg!(windows) && (n.contains('"') || n.contains('\\')))) {
        s.write(n, n);
        assert!(s.oops(&["rm", "--", n]).status.success(), "rm {n}");
        assert!(!s.exists(n));
        let o = s.oops(&[]);
        assert!(o.status.success(), "undo {n}: {}", err(&o));
        assert_eq!(s.read(n), n);
    }
}

#[test]
fn restore_recreates_deleted_parent() {
    let s = Sandbox::new();
    s.write("deep/er/file.txt", "x");
    s.oops(&["rm", "deep/er/file.txt"]);
    fs::remove_dir_all(s.work.join("deep")).unwrap();
    assert!(s.oops(&[]).status.success());
    assert_eq!(s.read("deep/er/file.txt"), "x");
}

#[test]
fn usage_errors_exit_2() {
    let s = Sandbox::new();
    assert_eq!(s.oops(&["frobnicate"]).status.code(), Some(2));
    assert_eq!(s.oops(&["rm"]).status.code(), Some(2));
    assert_eq!(s.oops(&["rm", "-z", "x"]).status.code(), Some(2));
    assert!(s.oops(&["--help"]).status.success());
    assert!(out(&s.oops(&["--version"])).starts_with("oops "));
}

#[test]
fn corrupted_log_is_reported_not_overwritten() {
    let s = Sandbox::new();
    s.write("a", "a");
    s.oops(&["rm", "a"]);
    let log = s.home.join("log.jsonl");
    let mut text = fs::read_to_string(&log).unwrap();
    text.push_str("this is not json\n");
    fs::write(&log, &text).unwrap();
    let o = s.oops(&[]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("corrupted"));
    assert_eq!(fs::read_to_string(&log).unwrap(), text);
}

// ---------- clean ----------

#[test]
fn clean_removes_only_old_entries() {
    let s = Sandbox::new();
    s.write("old", "o");
    s.write("new", "n");
    s.oops(&["rm", "old"]);
    s.oops(&["rm", "new"]);
    s.age_log(Some(0));
    let o = s.oops(&["clean"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("removed 1 entry"), "{}", out(&o));
    assert_eq!(s.log_lines(), 1);
    assert!(s.oops(&[]).status.success());
    assert!(s.exists("new") && !s.exists("old"));
    assert!(!s.oops(&[]).status.success(), "the cleaned entry is gone for good");
}

#[test]
fn clean_dry_run_and_all() {
    let s = Sandbox::new();
    s.write("a", "aaaa");
    s.oops(&["rm", "a"]);
    let o = s.oops(&["clean", "--dry-run", "--all"]);
    assert!(out(&o).contains("would remove 1 entry"), "{}", out(&o));
    assert_eq!(s.log_lines(), 1);
    assert!(s.oops(&["clean"]).status.success()); // too young for the 30 day default
    assert_eq!(s.log_lines(), 1);
    assert!(out(&s.oops(&["clean", "--all"])).contains("removed 1 entry"));
    assert_eq!(s.log_lines(), 0);
    assert!(out(&s.oops(&["clean"])).contains("nothing to clean"));
    assert!(!s.oops(&["clean", "--days", "x"]).status.success());
}

#[test]
fn clean_never_deletes_outside_the_trash() {
    let s = Sandbox::new();
    s.write("victim.txt", "keep me");
    s.write("a", "a");
    s.oops(&["rm", "a"]);
    s.set_stored(s.work.join("victim.txt").to_str().unwrap());
    s.age_log(None);
    let o = s.oops(&["clean"]);
    assert!(err(&o).contains("outside the trash"), "{}", err(&o));
    assert_eq!(s.read("victim.txt"), "keep me");
}

#[test]
fn clean_rejects_dotdot_traversal() {
    // A path that starts with the trash directory but climbs out of it with `..`.
    let s = Sandbox::new();
    s.write("victim.txt", "keep me");
    s.write("a", "a");
    s.oops(&["rm", "a"]);
    let sneaky = format!("{}/trash/../../work/victim.txt", s.home.display());
    s.set_stored(&sneaky);
    s.age_log(None);
    let o = s.oops(&["clean", "--all"]);
    assert!(err(&o).contains("outside the trash"), "{}", err(&o));
    assert_eq!(s.read("victim.txt"), "keep me");
}

#[cfg(unix)]
#[test]
fn clean_rejects_symlink_escape() {
    // trash/evil -> somewhere else; trash/evil/victim.txt looks like it is inside.
    let s = Sandbox::new();
    s.write("victim.txt", "keep me");
    s.write("a", "a");
    s.oops(&["rm", "a"]);
    std::os::unix::fs::symlink(&s.work, s.home.join("trash/evil")).unwrap();
    s.set_stored(&format!("{}/trash/evil/victim.txt", s.home.display()));
    s.age_log(None);
    let o = s.oops(&["clean", "--all"]);
    assert!(err(&o).contains("outside the trash"), "{}", err(&o));
    assert_eq!(s.read("victim.txt"), "keep me");
}

#[test]
fn undo_refuses_history_entries_outside_the_trash() {
    let s = Sandbox::new();
    s.write("victim.txt", "mine");
    s.write("a", "a");
    s.oops(&["rm", "a"]);
    s.set_stored(s.work.join("victim.txt").to_str().unwrap());
    let o = s.oops(&[]);
    assert!(!o.status.success());
    assert!(err(&o).contains("outside the oops trash"), "{}", err(&o));
    assert_eq!(s.read("victim.txt"), "mine", "the file must not be moved");
    assert!(!s.exists("a"), "nothing was restored from the bogus entry");
}

#[test]
fn auto_retention_sweeps_after_rm() {
    let s = Sandbox::new();
    s.write("a", "a");
    s.write("b", "b");
    s.oops(&["rm", "a"]);
    s.age_log(None);
    assert_eq!(s.log_lines(), 1);
    assert!(s.oops_env(&["rm", "b"], "OOPS_RETENTION_DAYS", "30").status.success());
    assert_eq!(s.log_lines(), 1, "old entry swept, new one kept");
    assert!(s.oops(&[]).status.success());
    assert!(s.exists("b") && !s.exists("a"));
}

// ---------- git ----------

fn have_git() -> bool {
    Command::new("git").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

fn repo() -> Option<Sandbox> {
    if !have_git() {
        eprintln!("git not installed, skipping");
        return None;
    }
    let s = Sandbox::new();
    s.git(&["init", "-q"]);
    s.write("f.txt", "1");
    s.git(&["add", "."]);
    s.git(&["commit", "-qm", "c1"]);
    Some(s)
}

#[test]
fn git_reset_hard_roundtrip_restores_changes() {
    let Some(s) = repo() else { return };
    let head = s.head();
    s.write("f.txt", "2-modified");
    s.write("new.txt", "staged new");
    s.git(&["add", "new.txt"]);

    let o = s.oops(&["git", "reset", "--hard"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(s.read("f.txt"), "1");
    assert!(!s.exists("new.txt"));

    let o = s.oops(&[]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("restored your uncommitted changes"));
    assert_eq!(s.read("f.txt"), "2-modified");
    assert_eq!(s.read("new.txt"), "staged new");
    assert_eq!(s.head(), head);
    // The staged file is staged again (--index).
    let status = String::from_utf8_lossy(&s.git(&["status", "--porcelain"]).stdout).into_owned();
    assert!(status.contains("A  new.txt"), "{status}");
    // The protective ref is gone after undo.
    assert!(String::from_utf8_lossy(&s.git(&["for-each-ref", "refs/oops"]).stdout).trim().is_empty());
}

#[test]
fn git_reset_hard_to_older_commit_and_back() {
    let Some(s) = repo() else { return };
    s.write("f.txt", "2");
    s.git(&["commit", "-qam", "c2"]);
    let c2 = s.head();
    assert!(s.oops(&["git", "reset", "--hard", "HEAD~1"]).status.success());
    assert_eq!(s.read("f.txt"), "1");
    assert_ne!(s.head(), c2);
    assert!(s.oops(&[]).status.success());
    assert_eq!(s.head(), c2);
    assert_eq!(s.read("f.txt"), "2");
}

#[test]
fn git_undo_refuses_to_discard_newer_work() {
    let Some(s) = repo() else { return };
    s.write("f.txt", "lost?");
    s.oops(&["git", "reset", "--hard"]);
    s.write("f.txt", "new work");
    let o = s.oops(&[]);
    assert!(!o.status.success());
    assert!(err(&o).contains("uncommitted changes"), "{}", err(&o));
    assert_eq!(s.read("f.txt"), "new work");
    s.git(&["checkout", "--", "f.txt"]);
    assert!(s.oops(&[]).status.success());
    assert_eq!(s.read("f.txt"), "lost?");
}

#[test]
fn git_reset_validates_input() {
    let Some(s) = repo() else { return };
    let o = s.oops(&["git", "reset", "HEAD"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("--hard"));
    assert_eq!(s.oops(&["git", "frobnicate"]).status.code(), Some(2));
    // A reset that git itself rejects leaves no history and no stray refs.
    s.write("f.txt", "dirty");
    assert!(!s.oops(&["git", "reset", "--hard", "no-such-rev"]).status.success());
    assert!(s.oops_has_no_history());
    assert!(String::from_utf8_lossy(&s.git(&["for-each-ref", "refs/oops"]).stdout).trim().is_empty());
    assert_eq!(s.read("f.txt"), "dirty");
}

#[test]
fn git_clean_moves_untracked_files_to_trash() {
    let Some(s) = repo() else { return };
    s.write(".gitignore", "ignored.log\n");
    s.git(&["add", ".gitignore"]);
    s.git(&["commit", "-qm", "ignore"]);
    s.write("junk.txt", "j");
    s.write("build/out/x.o", "obj");
    s.write("ignored.log", "log");

    let o = s.oops(&["git", "clean", "-fd"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(!s.exists("junk.txt") && !s.exists("build"));
    assert!(s.exists("ignored.log"), "ignored files need -x");
    assert!(s.exists("f.txt"));

    let o = s.oops(&[]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(s.read("junk.txt"), "j");
    assert_eq!(s.read("build/out/x.o"), "obj");
}

#[test]
fn git_clean_safety_rules() {
    let Some(s) = repo() else { return };
    s.write("junk.txt", "j");
    let o = s.oops(&["git", "clean", "-d"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(err(&o).contains("-f is required"));
    assert!(s.exists("junk.txt"));
    let o = s.oops(&["git", "clean", "-n"]);
    assert!(o.status.success());
    assert!(out(&o).contains("junk.txt") && s.exists("junk.txt"));
    assert_eq!(s.oops(&["git", "clean", "-fi"]).status.code(), Some(2));
    // Nothing to clean is fine, and leaves no history.
    fs::remove_file(s.work.join("junk.txt")).unwrap();
    assert!(s.oops(&["git", "clean", "-fd"]).status.success());
    assert!(s.oops_has_no_history());
}

#[test]
fn git_commands_outside_a_repo_fail_cleanly() {
    if !have_git() {
        return;
    }
    let s = Sandbox::new();
    let o = s.oops(&["git", "reset", "--hard"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(err(&o).contains("not a git repository"), "{}", err(&o));
}

#[test]
fn glob_patterns_are_left_to_the_shell_on_unix() {
    // On Windows oops expands wildcards itself; on Unix the shell does, so a
    // literal '*' argument must be treated as a plain (missing) file name.
    if cfg!(windows) {
        return;
    }
    let s = Sandbox::new();
    s.write("a.txt", "a");
    let o = s.oops(&["rm", "*.txt"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(s.exists("a.txt"));
}

// ---------- shell-init ----------

#[test]
fn shell_init_prints_a_snippet_for_each_shell() {
    let s = Sandbox::new();
    for (shell, needle) in [("bash", "bind -m emacs"), ("zsh", "bindkey -M emacs"), ("powershell", "Set-PSReadLineKeyHandler"), ("pwsh", "Set-PSReadLineKeyHandler")] {
        let o = s.oops(&["shell-init", shell]);
        assert!(o.status.success(), "{shell}: {}", err(&o));
        assert!(out(&o).contains(needle), "{shell}: {}", out(&o));
    }
    let o = s.oops(&["shell-init", "bash", "--key=ctrl+x,ctrl+l", "--list-key", "alt+l"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("\\C-x\\C-l") && out(&o).contains("oops list"));
    // The command only prints: it never creates the oops data directory.
    assert!(!s.home.exists());
}

#[test]
fn shell_init_rejects_bad_input_with_exit_2() {
    let s = Sandbox::new();
    for args in [
        vec!["shell-init"],
        vec!["shell-init", "fish"],
        vec!["shell-init", "bash", "zsh"],
        vec!["shell-init", "bash", "--key", "ctrl+shift+z"],
        vec!["shell-init", "bash", "--key", "ctrl+z"],
        vec!["shell-init", "bash", "--key", "ctrl+x,ctrl+o"],
        vec!["shell-init", "zsh", "--key", "ctrl+alt+z"],
        vec!["shell-init", "bash", "--key"],
        vec!["shell-init", "bash", "--bogus"],
        vec!["shell-init", "bash", "--key", "alt+z", "--list-key", "alt+z"],
    ] {
        let o = s.oops(&args);
        assert_eq!(o.status.code(), Some(2), "{args:?}: {}", err(&o));
        assert!(out(&o).is_empty(), "nothing must be printed on error: {args:?}");
    }
    let o = s.oops(&["shell-init", "bash", "--key", "ctrl+shift+z"]);
    assert!(err(&o).contains("--key") && err(&o).contains("Shift"), "{}", err(&o));
}
