//! Minimal JSON support: just enough to read and write the flat
//! `{"key": "string" | number}` objects used by the history log.

use std::collections::HashMap;
use std::iter::Peekable;
use std::str::Chars;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Val {
    Str(String),
    Num(u64),
}

/// Quote and escape a string as a JSON string literal.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Parse a flat JSON object whose values are strings or unsigned integers.
pub fn parse_flat(input: &str) -> Option<HashMap<String, Val>> {
    let mut it = input.chars().peekable();
    let mut map = HashMap::new();
    skip_ws(&mut it);
    if it.next()? != '{' {
        return None;
    }
    skip_ws(&mut it);
    if it.peek() == Some(&'}') {
        it.next();
    } else {
        loop {
            skip_ws(&mut it);
            let key = parse_string(&mut it)?;
            skip_ws(&mut it);
            if it.next()? != ':' {
                return None;
            }
            skip_ws(&mut it);
            let val = match *it.peek()? {
                '"' => Val::Str(parse_string(&mut it)?),
                c if c.is_ascii_digit() => {
                    let mut n: u64 = 0;
                    while let Some(&d) = it.peek() {
                        match d.to_digit(10) {
                            Some(v) => {
                                n = n.checked_mul(10)?.checked_add(u64::from(v))?;
                                it.next();
                            }
                            None => break,
                        }
                    }
                    Val::Num(n)
                }
                _ => return None,
            };
            map.insert(key, val);
            skip_ws(&mut it);
            match it.next()? {
                ',' => continue,
                '}' => break,
                _ => return None,
            }
        }
    }
    skip_ws(&mut it);
    if it.next().is_none() {
        Some(map)
    } else {
        None
    }
}

fn skip_ws(it: &mut Peekable<Chars<'_>>) {
    while matches!(it.peek(), Some(c) if c.is_whitespace()) {
        it.next();
    }
}

fn parse_string(it: &mut Peekable<Chars<'_>>) -> Option<String> {
    if it.next()? != '"' {
        return None;
    }
    let mut out = String::new();
    loop {
        match it.next()? {
            '"' => return Some(out),
            '\\' => match it.next()? {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'u' => {
                    let mut cp = 0u32;
                    for _ in 0..4 {
                        cp = cp * 16 + it.next()?.to_digit(16)?;
                    }
                    out.push(char::from_u32(cp).unwrap_or('\u{fffd}'));
                }
                _ => return None,
            },
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_escapes_specials() {
        assert_eq!(quote("a\"b\\c\n\t\u{1}"), r#""a\"b\\c\n\t\u0001""#);
    }

    #[test]
    fn roundtrip_nasty_strings() {
        for s in ["", "plain", "with space", "quo\"te", "back\\slash", "new\nline", "ملف عربي.txt", "emoji 🙂", "tab\there"] {
            let json = format!("{{\"k\":{},\"n\":42}}", quote(s));
            let m = parse_flat(&json).expect("parses");
            assert_eq!(m.get("k"), Some(&Val::Str(s.to_string())));
            assert_eq!(m.get("n"), Some(&Val::Num(42)));
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_flat("").is_none());
        assert!(parse_flat("[1,2]").is_none());
        assert!(parse_flat("{\"a\":}").is_none());
        assert!(parse_flat("{\"a\":\"x\"} trailing").is_none());
        assert!(parse_flat("{\"a\":\"unterminated}").is_none());
    }

    #[test]
    fn empty_object_and_whitespace() {
        assert!(parse_flat(" { } ").unwrap().is_empty());
        let m = parse_flat(" { \"a\" : \"b\" , \"c\" : 7 } ").unwrap();
        assert_eq!(m.len(), 2);
    }
}
