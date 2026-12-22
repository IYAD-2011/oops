//! `oops shell-init SHELL [--key CHORD] [--list-key CHORD]`
//!
//! Prints a snippet that binds a key to `oops` (undo) in your shell. oops never
//! edits your shell profile by itself: you append the output where you want it.
//!
//! Chord syntax: `ctrl+x`, `alt+z`, `ctrl+alt+x`, `ctrl+shift+z` (PowerShell
//! only); `,` separates the keys of a sequence: `ctrl+x,ctrl+l`.

use crate::store::invalid;
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Bash,
    Zsh,
    PowerShell,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// One lowercase ASCII letter or digit, or `f1`..`f12`.
    pub key: String,
}

impl Key {
    fn is_fkey(&self) -> bool {
        self.key.len() > 1
    }

    /// Human readable form for comments, e.g. `Ctrl+Shift+z`.
    fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        s.push_str(&self.key);
        s
    }
}

fn label(keys: &[Key]) -> String {
    keys.iter().map(Key::label).collect::<Vec<_>>().join(", ")
}

pub fn parse_chord(input: &str) -> Result<Vec<Key>, String> {
    let mut keys = Vec::new();
    for part in input.split(',') {
        let part = part.trim();
        if part.is_empty() {
            return Err(format!("empty key in '{input}'"));
        }
        let pieces: Vec<&str> = part.split('+').map(str::trim).collect();
        let (key, mods) = pieces.split_last().expect("split yields at least one piece");
        let key = key.to_ascii_lowercase();
        let valid_key = (key.len() == 1 && key.chars().all(|c| c.is_ascii_alphanumeric()))
            || (key.starts_with('f')
                && key[1..].parse::<u8>().map(|n| (1..=12).contains(&n)).unwrap_or(false)
                && !key[1..].starts_with('0'));
        if !valid_key {
            return Err(format!("unsupported key '{key}' in '{part}' (use a letter, a digit or f1-f12)"));
        }
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        for m in mods {
            let flag = match m.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => &mut ctrl,
                "alt" | "meta" | "option" => &mut alt,
                "shift" => &mut shift,
                other => return Err(format!("unknown modifier '{other}' in '{part}' (use ctrl, alt or shift)")),
            };
            if *flag {
                return Err(format!("modifier repeated in '{part}'"));
            }
            *flag = true;
        }
        keys.push(Key { ctrl, alt, shift, key });
    }
    Ok(keys)
}

/// Control keys the terminal driver may handle itself, so the shell never sees them
/// (or sees something else), plus aliases of Enter/Tab/Backspace.
fn reserved_ctrl(k: &str) -> Option<&'static str> {
    match k {
        "c" => Some("Ctrl+C interrupts the running program"),
        "z" => Some("Ctrl+Z suspends the running program (the terminal handles it, not the shell)"),
        "s" | "q" => Some("Ctrl+S / Ctrl+Q pause and resume terminal output"),
        "o" => Some("macOS and BSD terminals take Ctrl+O for \"discard output\" before the shell sees it"),
        "y" => Some("macOS and BSD terminals take Ctrl+Y for \"delayed suspend\""),
        "v" => Some("terminals take Ctrl+V for \"quote next character\""),
        "t" => Some("macOS and BSD terminals take Ctrl+T for a status request (SIGINFO)"),
        "m" => Some("Ctrl+M is the same key as Enter"),
        "i" => Some("Ctrl+I is the same key as Tab"),
        "j" => Some("Ctrl+J is the same key as Enter"),
        "h" => Some("Ctrl+H is the same key as Backspace"),
        _ => None,
    }
}

fn validate(shell: Shell, keys: &[Key]) -> Result<(), String> {
    for k in keys {
        if !(k.ctrl || k.alt || k.shift) && !(shell == Shell::PowerShell && k.is_fkey()) {
            return Err(format!(
                "'{}' needs ctrl or alt, otherwise it would stop you from typing that character",
                k.key
            ));
        }
        if shell == Shell::PowerShell {
            continue;
        }
        if k.shift {
            return Err(format!(
                "'{}': terminals cannot tell Shift+key from the plain key, so Shift chords only work in PowerShell. Use alt+<key> or a sequence such as ctrl+x,ctrl+l",
                k.label()
            ));
        }
        if k.is_fkey() {
            return Err(format!("'{}': function keys send different codes in different terminals; use alt+<key>", k.label()));
        }
        // Alt only adds an ESC byte in front: the control byte behind it is still
        // seen by the terminal driver, so these checks apply to ctrl+alt+<key> too.
        if k.ctrl {
            if !k.key.chars().all(|c| c.is_ascii_lowercase()) {
                return Err(format!("'{}': ctrl+digit is not reliable in terminals; use a letter", k.label()));
            }
            if let Some(why) = reserved_ctrl(&k.key) {
                return Err(format!("'{}' cannot be used: {why}", k.label()));
            }
        }
    }
    if let [only] = keys {
        if only.ctrl && !only.alt && only.key == "x" {
            return Err("'Ctrl+x' alone would break every default Ctrl+X shortcut of the shell; use it as the first key of a sequence, e.g. ctrl+x,ctrl+l".into());
        }
    }
    Ok(())
}

fn render_readline(keys: &[Key]) -> String {
    keys.iter()
        .map(|k| {
            let mut s = String::new();
            if k.alt {
                s.push_str("\\e");
            }
            if k.ctrl {
                s.push_str("\\C-");
            }
            s.push_str(&k.key);
            s
        })
        .collect()
}

fn render_zle(keys: &[Key]) -> String {
    keys.iter()
        .map(|k| {
            let mut s = String::new();
            if k.alt {
                s.push_str("^[");
            }
            if k.ctrl {
                s.push('^');
                s.push_str(&k.key.to_ascii_uppercase());
            } else {
                s.push_str(&k.key);
            }
            s
        })
        .collect()
}

fn render_psrl(keys: &[Key]) -> String {
    keys.iter()
        .map(|k| {
            let mut parts: Vec<String> = Vec::new();
            if k.ctrl {
                parts.push("Ctrl".into());
            }
            if k.alt {
                parts.push("Alt".into());
            }
            if k.shift {
                parts.push("Shift".into());
            }
            let name = if k.is_fkey() {
                k.key.to_ascii_uppercase()
            } else if k.key.chars().all(|c| c.is_ascii_digit()) {
                format!("D{}", k.key) // PSReadLine names the digit row D0..D9
            } else {
                k.key.clone()
            };
            parts.push(name);
            format!("'{}'", parts.join("+"))
        })
        .collect::<Vec<_>>()
        .join(",")
}

struct Binding {
    keys: Vec<Key>,
    command: &'static str,
    what: &'static str,
}

const MARK_END: &str = "# <<< oops shell integration <<<";

fn header(shell_name: &str) -> String {
    format!("# >>> oops shell integration (generated by `oops shell-init {shell_name}`) >>>")
}

fn uses_alt(bindings: &[Binding]) -> bool {
    bindings.iter().any(|b| b.keys.iter().any(|k| k.alt))
}

fn render_bash(bindings: &[Binding]) -> String {
    let mut out = vec![header("bash")];
    for b in bindings {
        out.push(format!("# {}: {}", label(&b.keys), b.what));
    }
    out.push("# What you were typing is not lost: it goes to the kill ring, press Ctrl+Y to paste it back.".into());
    if uses_alt(bindings) {
        out.push("# macOS Terminal: enable Profiles > Keyboard > \"Use Option as Meta key\" (iTerm2: Left Option key = Esc+).".into());
    }
    out.push("if [[ $- == *i* ]]; then".into());
    for b in bindings {
        let seq = render_readline(&b.keys);
        for map in ["emacs", "vi-insert"] {
            out.push(format!("  bind -m {map} '\"{seq}\": \"\\C-e\\C-u{}\\C-m\"'", b.command));
        }
    }
    out.push("fi".into());
    out.push(MARK_END.into());
    out.join("\n") + "\n"
}

fn render_zsh(bindings: &[Binding]) -> String {
    let mut out = vec![header("zsh")];
    for b in bindings {
        out.push(format!("# {}: {}", label(&b.keys), b.what));
    }
    out.push("# What you were typing comes back at the next prompt.".into());
    if uses_alt(bindings) {
        out.push("# macOS Terminal: enable Profiles > Keyboard > \"Use Option as Meta key\" (iTerm2: Left Option key = Esc+).".into());
    }
    out.push("if [[ -o interactive ]]; then".into());
    for (i, b) in bindings.iter().enumerate() {
        let widget = format!("oops-widget-{}", i + 1);
        let seq = render_zle(&b.keys);
        out.push(format!(
            "  {widget}() {{ [[ -n $BUFFER ]] && zle push-line; BUFFER='{}'; zle accept-line }}",
            b.command
        ));
        out.push(format!("  zle -N {widget}"));
        out.push(format!("  bindkey -M emacs '{seq}' {widget}"));
        out.push(format!("  bindkey -M viins '{seq}' {widget}"));
    }
    out.push("fi".into());
    out.push(MARK_END.into());
    out.join("\n") + "\n"
}

fn render_powershell(bindings: &[Binding]) -> String {
    let mut out = vec![header("powershell")];
    for b in bindings {
        out.push(format!("# {}: {}", label(&b.keys), b.what));
    }
    out.push("# The line you were typing is discarded.".into());
    out.push("if (Get-Command Set-PSReadLineKeyHandler -ErrorAction SilentlyContinue) {".into());
    for b in bindings {
        out.push(format!(
            "    Set-PSReadLineKeyHandler -Chord {} -BriefDescription 'oops' -Description 'Run: {}' -ScriptBlock {{",
            render_psrl(&b.keys),
            b.command
        ));
        out.push("        [Microsoft.PowerShell.PSConsoleReadLine]::RevertLine()".into());
        out.push(format!("        [Microsoft.PowerShell.PSConsoleReadLine]::Insert('{}')", b.command));
        out.push("        [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()".into());
        out.push("    }".into());
    }
    out.push("}".into());
    out.push(MARK_END.into());
    out.join("\n") + "\n"
}

/// Build the snippet. `key` / `list_key` are chord strings; `None` = default.
pub fn render(shell: Shell, key: Option<&str>, list_key: Option<&str>) -> Result<String, String> {
    let default = if shell == Shell::PowerShell { "ctrl+shift+z" } else { "alt+z" };
    let undo = parse_chord(key.unwrap_or(default)).map_err(|e| format!("--key: {e}"))?;
    validate(shell, &undo).map_err(|e| format!("--key: {e}"))?;
    let mut bindings = vec![Binding { keys: undo, command: "oops", what: "undo the last oops operation" }];
    if let Some(l) = list_key {
        let keys = parse_chord(l).map_err(|e| format!("--list-key: {e}"))?;
        validate(shell, &keys).map_err(|e| format!("--list-key: {e}"))?;
        if keys == bindings[0].keys {
            return Err("--key and --list-key are the same key".into());
        }
        bindings.push(Binding { keys, command: "oops list", what: "show what can be undone" });
    }
    Ok(match shell {
        Shell::Bash => render_bash(&bindings),
        Shell::Zsh => render_zsh(&bindings),
        Shell::PowerShell => render_powershell(&bindings),
    })
}

const USAGE: &str = "usage: oops shell-init <bash|zsh|powershell> [--key CHORD] [--list-key CHORD]";

pub fn run(args: &[String]) -> io::Result<i32> {
    let mut shell: Option<Shell> = None;
    let mut key: Option<String> = None;
    let mut list_key: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let (name, inline) = match a.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
            _ => (a.as_str(), None),
        };
        match name {
            "--key" | "--list-key" => {
                let v = match inline {
                    Some(v) => v,
                    None => it.next().cloned().ok_or_else(|| invalid(format!("{name} needs a value")))?,
                };
                if name == "--key" { key = Some(v) } else { list_key = Some(v) }
            }
            s if s.starts_with('-') => return Err(invalid(format!("unsupported option '{s}'"))),
            s => {
                if shell.is_some() {
                    return Err(invalid(USAGE));
                }
                shell = Some(match s.to_ascii_lowercase().as_str() {
                    "bash" => Shell::Bash,
                    "zsh" => Shell::Zsh,
                    "powershell" | "pwsh" => Shell::PowerShell,
                    other => return Err(invalid(format!("unsupported shell '{other}' (supported: bash, zsh, powershell)"))),
                });
            }
        }
    }
    let shell = shell.ok_or_else(|| invalid(USAGE))?;
    let text = render(shell, key.as_deref(), list_key.as_deref()).map_err(invalid)?;
    print!("{text}");
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(shell: Shell, key: Option<&str>, list: Option<&str>) -> String {
        render(shell, key, list).expect("renders")
    }
    fn err(shell: Shell, key: &str) -> String {
        render(shell, Some(key), None).expect_err("must be rejected")
    }

    #[test]
    fn parses_modifiers_in_any_order_and_case() {
        let k = parse_chord("Shift+CTRL+Z").unwrap();
        assert_eq!(k, vec![Key { ctrl: true, alt: false, shift: true, key: "z".into() }]);
        assert_eq!(parse_chord("ctrl+x, ctrl+l").unwrap().len(), 2);
        assert_eq!(parse_chord("f5").unwrap()[0].key, "f5");
    }

    #[test]
    fn rejects_malformed_chords() {
        for bad in ["", "ctrl+", "ctrl+zz", "foo+z", "ctrl+ctrl+z", "ctrl+x,,ctrl+l", "alt+f13", "alt+f0", "alt+-"] {
            assert!(parse_chord(bad).is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn defaults_per_shell() {
        let b = ok(Shell::Bash, None, None);
        assert!(b.contains(r#"bind -m emacs '"\ez": "\C-e\C-uoops\C-m"'"#), "{b}");
        assert!(b.contains("vi-insert"));
        let z = ok(Shell::Zsh, None, None);
        assert!(z.contains("bindkey -M emacs '^[z' oops-widget-1"), "{z}");
        let p = ok(Shell::PowerShell, None, None);
        assert!(p.contains("-Chord 'Ctrl+Shift+z'"), "{p}");
        assert!(p.contains("Insert('oops')"));
    }

    #[test]
    fn custom_keys_render_correctly() {
        assert!(ok(Shell::Bash, Some("ctrl+x,ctrl+l"), None).contains(r#""\C-x\C-l""#));
        assert!(ok(Shell::Bash, Some("ctrl+alt+u"), None).contains(r#""\e\C-u""#));
        assert!(ok(Shell::Zsh, Some("ctrl+x,ctrl+l"), None).contains("'^X^L'"));
        assert!(ok(Shell::Zsh, Some("ctrl+alt+u"), None).contains("'^[^U'"));
        assert!(ok(Shell::PowerShell, Some("alt+1"), None).contains("-Chord 'Alt+D1'"));
        assert!(ok(Shell::PowerShell, Some("ctrl+x,ctrl+l"), None).contains("-Chord 'Ctrl+x','Ctrl+l'"));
        assert!(ok(Shell::PowerShell, Some("f9"), None).contains("-Chord 'F9'"));
    }

    #[test]
    fn list_key_adds_a_second_binding() {
        let b = ok(Shell::Bash, None, Some("alt+l"));
        assert!(b.contains(r#""\el": "\C-e\C-uoops list\C-m""#), "{b}");
        let z = ok(Shell::Zsh, None, Some("alt+l"));
        assert!(z.contains("BUFFER='oops list'") && z.contains("oops-widget-2"), "{z}");
        let p = ok(Shell::PowerShell, None, Some("ctrl+shift+l"));
        assert!(p.contains("Insert('oops list')"), "{p}");
        assert!(render(Shell::Bash, Some("alt+z"), Some("alt+z")).unwrap_err().contains("same key"));
    }

    #[test]
    fn terminal_shells_reject_keys_they_cannot_deliver() {
        for shell in [Shell::Bash, Shell::Zsh] {
            assert!(err(shell, "ctrl+shift+z").contains("Shift"));
            assert!(err(shell, "ctrl+z").contains("suspends"));
            assert!(err(shell, "ctrl+c").contains("interrupts"));
            assert!(err(shell, "ctrl+m").contains("Enter"));
            assert!(err(shell, "z").contains("needs ctrl or alt"));
            assert!(err(shell, "f5").contains("needs ctrl or alt") || err(shell, "f5").contains("function keys"));
            assert!(err(shell, "alt+f5").contains("function keys"));
            assert!(err(shell, "ctrl+2").contains("digit"));
            // Found by CI on macOS: its terminal driver swallows Ctrl+O before bash sees it.
            assert!(err(shell, "ctrl+x,ctrl+o").contains("macOS"));
            for k in ["ctrl+y", "ctrl+v", "ctrl+t"] {
                assert!(err(shell, k).contains("terminal"), "{k}");
            }
            // The Alt prefix does not hide the control byte from the terminal driver.
            assert!(err(shell, "ctrl+alt+z").contains("suspends"));
            assert!(err(shell, "ctrl+alt+c").contains("interrupts"));
            assert!(err(shell, "ctrl+x").contains("first key of a sequence"));
            assert!(render(shell, Some("ctrl+x,ctrl+l"), None).is_ok());
            assert!(render(shell, Some("ctrl+alt+u"), None).is_ok());
        }
        // PowerShell can tell all of those apart.
        assert!(render(Shell::PowerShell, Some("ctrl+z"), None).is_ok());
        assert!(render(Shell::PowerShell, Some("ctrl+shift+z"), None).is_ok());
        assert!(render(Shell::PowerShell, Some("z"), None).is_err());
    }

    #[test]
    fn output_is_plain_ascii_with_markers() {
        // PowerShell 5.1 appends with a legacy encoding: stay ASCII so a profile is never corrupted.
        for shell in [Shell::Bash, Shell::Zsh, Shell::PowerShell] {
            let s = ok(shell, None, Some("ctrl+alt+l"));
            assert!(s.is_ascii(), "{s}");
            assert!(s.starts_with("# >>> oops shell integration"));
            assert!(s.trim_end().ends_with("# <<< oops shell integration <<<"));
            assert!(s.ends_with('\n'));
        }
    }
}
