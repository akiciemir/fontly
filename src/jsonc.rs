//! Edits one value in a JSON-with-comments file and leaves every other byte alone.

use std::ops::Range;

struct Member {
    key: String,
    key_start: usize,
    value: Range<usize>,
    comma: Option<usize>,
}

struct Obj {
    open: usize,
    close: usize,
    members: Vec<Member>,
}

struct Scanner<'a> {
    t: &'a str,
    s: &'a [u8],
}

impl Scanner<'_> {
    /// Skips whitespace, comments and a leading BOM.
    fn skip(&self, mut i: usize) -> usize {
        let s = self.s;
        loop {
            if s[i..].starts_with("\u{feff}".as_bytes()) {
                i += 3;
            } else if i < s.len() && s[i].is_ascii_whitespace() {
                i += 1;
            } else if s[i..].starts_with(b"//") {
                while i < s.len() && s[i] != b'\n' {
                    i += 1;
                }
            } else if s[i..].starts_with(b"/*") {
                i += 2;
                while i < s.len() && !s[i..].starts_with(b"*/") {
                    i += 1;
                }
                i = (i + 2).min(s.len());
            } else {
                return i;
            }
        }
    }

    fn string_end(&self, mut i: usize) -> Result<usize, String> {
        i += 1;
        while i < self.s.len() {
            match self.s[i] {
                b'\\' => i += 2,
                b'"' => return Ok(i + 1),
                _ => i += 1,
            }
        }
        Err("unterminated string".into())
    }

    /// Returns the value's range; `i` points at its first byte.
    fn value(&self, i: usize) -> Result<Range<usize>, String> {
        match self.s.get(i) {
            None => Err("unexpected end of file".into()),
            Some(b'{') => Ok(i..self.object(i)?.close + 1),
            Some(b'[') => {
                let mut j = self.skip(i + 1);
                if self.s.get(j) == Some(&b']') {
                    return Ok(i..j + 1);
                }
                loop {
                    j = self.skip(self.value(j)?.end);
                    match self.s.get(j) {
                        Some(b',') => {
                            j = self.skip(j + 1);
                            if self.s.get(j) == Some(&b']') {
                                return Ok(i..j + 1);
                            }
                        }
                        Some(b']') => return Ok(i..j + 1),
                        _ => return Err(format!("expected , or ] at byte {j}")),
                    }
                }
            }
            Some(b'"') => Ok(i..self.string_end(i)?),
            Some(_) => {
                let mut j = i;
                while j < self.s.len() && !b" \t\r\n,:{}[]/".contains(&self.s[j]) {
                    j += 1;
                }
                if j == i {
                    Err(format!("unexpected character at byte {i}"))
                } else {
                    Ok(i..j)
                }
            }
        }
    }

    fn object(&self, open: usize) -> Result<Obj, String> {
        let mut members = Vec::new();
        let mut i = self.skip(open + 1);
        loop {
            match self.s.get(i) {
                Some(b'}') => {
                    return Ok(Obj {
                        open,
                        close: i,
                        members,
                    });
                }
                Some(b'"') => {}
                _ => return Err(format!("expected key at byte {i}")),
            }
            let key_end = self.string_end(i)?;
            let key = unescape(&self.text()[i..key_end]);
            let colon = self.skip(key_end);
            if self.s.get(colon) != Some(&b':') {
                return Err(format!("expected : at byte {colon}"));
            }
            let value = self.value(self.skip(colon + 1))?;
            let after = self.skip(value.end);
            let comma = (self.s.get(after) == Some(&b',')).then_some(after);
            members.push(Member {
                key,
                key_start: i,
                value,
                comma,
            });
            i = match comma {
                Some(c) => self.skip(c + 1),
                None => after,
            };
        }
    }

    fn text(&self) -> &str {
        self.t
    }
}

fn unescape(quoted: &str) -> String {
    serde_json::from_str(quoted).unwrap_or_default()
}

fn quote(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

fn root(text: &str) -> Result<Obj, String> {
    let sc = Scanner {
        t: text,
        s: text.as_bytes(),
    };
    let i = sc.skip(0);
    if text.as_bytes().get(i) != Some(&b'{') {
        return Err("settings file is not a JSON object".into());
    }
    sc.object(i)
}

/// Walks the path as far as it exists: the deepest object reached and how many keys it consumed.
fn walk(text: &str, path: &[&str]) -> Result<(Obj, usize), String> {
    let sc = Scanner {
        t: text,
        s: text.as_bytes(),
    };
    let mut obj = root(text)?;
    for (depth, key) in path.iter().enumerate() {
        let Some(m) = obj.members.iter().rev().find(|m| m.key == *key) else {
            return Ok((obj, depth));
        };
        if depth + 1 == path.len() {
            return Ok((obj, depth));
        }
        if text.as_bytes()[m.value.start] != b'{' {
            return Err(format!("\"{key}\" is not an object"));
        }
        let start = m.value.start;
        obj = sc.object(start)?;
    }
    Ok((obj, path.len()))
}

pub fn get(text: &str, path: &[&str]) -> Option<Range<usize>> {
    let (obj, depth) = walk(text, path).ok()?;
    if depth + 1 != path.len() {
        return None;
    }
    let key = path[depth];
    obj.members
        .into_iter()
        .rev()
        .find(|m| m.key == key)
        .map(|m| m.value)
}

pub fn get_string(text: &str, path: &[&str]) -> Option<String> {
    let r = get(text, path)?;
    text[r.clone()].starts_with('"').then(|| unescape(&text[r]))
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Leading whitespace of the line that holds byte `i`.
fn line_indent(text: &str, i: usize) -> &str {
    let start = text[..i].rfind('\n').map_or(0, |n| n + 1);
    let rest = &text[start..];
    let end = rest
        .find(|c: char| c != ' ' && c != '\t')
        .unwrap_or(rest.len());
    &rest[..end]
}

/// The whitespace before byte `i` when nothing else precedes it on its line.
fn own_line_indent(text: &str, i: usize) -> Option<&str> {
    let start = text[..i].rfind('\n').map_or(0, |n| n + 1);
    let lead = &text[start..i];
    lead.chars().all(|c| c == ' ' || c == '\t').then_some(lead)
}

/// Skips spaces and comments on the same line; returns the newline's position if the line ends there.
fn line_end(text: &str, mut i: usize) -> Option<usize> {
    let s = text.as_bytes();
    loop {
        match s.get(i) {
            Some(b' ' | b'\t') => i += 1,
            Some(b'\r' | b'\n') | None => return Some(i),
            Some(b'/') if s.get(i + 1) == Some(&b'/') => {
                return Some(text[i..].find(['\r', '\n']).map_or(s.len(), |n| i + n));
            }
            Some(b'/') if s.get(i + 1) == Some(&b'*') => {
                let close = text[i + 2..].find("*/")? + i + 4;
                if text[i..close].contains('\n') {
                    return None;
                }
                i = close;
            }
            _ => return None,
        }
    }
}

pub fn set_string(text: &str, path: &[&str], value: &str) -> Result<String, String> {
    if path.is_empty() {
        return Err("empty key path".into());
    }
    if text.trim_start_matches('\u{feff}').trim().is_empty() {
        return set_string("{}", path, value);
    }
    if let Some(r) = get(text, path) {
        return Ok(format!(
            "{}{}{}",
            &text[..r.start],
            quote(value),
            &text[r.end..]
        ));
    }
    let (obj, depth) = walk(text, path)?;
    let nl = newline(text);
    let root_obj = root(text)?;
    let unit = root_obj
        .members
        .first()
        .and_then(|m| own_line_indent(text, m.key_start))
        .filter(|s| !s.is_empty())
        .unwrap_or("    ")
        .to_string();
    let base = line_indent(text, obj.open).to_string();
    let indent = obj
        .members
        .first()
        .and_then(|m| own_line_indent(text, m.key_start))
        .map(str::to_string)
        .unwrap_or_else(|| format!("{base}{unit}"));

    let rest = &path[depth..];
    let mut member = String::new();
    for (n, key) in rest.iter().enumerate() {
        member.push_str(&quote(key));
        member.push_str(": ");
        if n + 1 < rest.len() {
            member.push('{');
            member.push_str(nl);
            member.push_str(&indent);
            member.push_str(&unit.repeat(n + 1));
        } else {
            member.push_str(&quote(value));
        }
    }
    for n in (0..rest.len() - 1).rev() {
        member.push_str(nl);
        member.push_str(&indent);
        member.push_str(&unit.repeat(n));
        member.push('}');
    }

    let Some(last) = obj.members.last() else {
        let inner = &text[obj.open + 1..obj.close];
        let insert = format!("{nl}{indent}{member}{nl}{base}");
        return Ok(if inner.trim().is_empty() {
            format!("{}{insert}{}", &text[..=obj.open], &text[obj.close..])
        } else {
            format!("{}{insert}{}", &text[..=obj.open], &text[obj.open + 1..])
        });
    };
    let anchor = last.comma.map_or(last.value.end, |c| c + 1);
    let at = line_end(text, anchor).unwrap_or(anchor);
    let trailing = if last.comma.is_some() { "," } else { "" };
    let insert = format!("{nl}{indent}{member}{trailing}");
    Ok(match last.comma {
        Some(_) => format!("{}{insert}{}", &text[..at], &text[at..]),
        None => format!(
            "{},{}{insert}{}",
            &text[..last.value.end],
            &text[last.value.end..at],
            &text[at..]
        ),
    })
}

pub fn remove(text: &str, path: &[&str]) -> Result<String, String> {
    let (obj, depth) = walk(text, path)?;
    if depth + 1 != path.len() {
        return Ok(text.to_string());
    }
    let Some(k) = obj.members.iter().rposition(|m| m.key == path[depth]) else {
        return Ok(text.to_string());
    };
    let m = &obj.members[k];
    let (start, end) = if let Some(c) = m.comma {
        let start = match own_line_indent(text, m.key_start) {
            Some(lead) => m.key_start - lead.len(),
            None => m.key_start,
        };
        let end = match line_end(text, c + 1) {
            Some(e) if start != m.key_start => {
                let s = text.as_bytes();
                let mut e = e;
                if s.get(e) == Some(&b'\r') {
                    e += 1;
                }
                if s.get(e) == Some(&b'\n') {
                    e += 1;
                }
                e
            }
            _ => {
                let rest = &text[c + 1..];
                c + 1 + (rest.len() - rest.trim_start_matches([' ', '\t']).len())
            }
        };
        (start, end)
    } else if k > 0 {
        let prev = &obj.members[k - 1];
        (prev.comma.unwrap_or(prev.value.end), m.value.end)
    } else {
        (obj.open + 1, m.value.end)
    };
    Ok(format!("{}{}", &text[..start], &text[end..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const VSCODE: &str = "{\n    // editor\n    \"editor.fontSize\": 14,\n    \"editor.fontFamily\": \"Consolas, 'Courier New'\", /* keep */\n    \"files.autoSave\": \"off\",\n}\n";

    #[test]
    fn replace_keeps_rest_byte_for_byte() {
        let out = set_string(VSCODE, &["editor.fontFamily"], "X").unwrap();
        let r = get(VSCODE, &["editor.fontFamily"]).unwrap();
        assert_eq!(&VSCODE[r.clone()], "\"Consolas, 'Courier New'\"");
        let expected = format!("{}\"X\"{}", &VSCODE[..r.start], &VSCODE[r.end..]);
        assert_eq!(out, expected);
    }

    #[test]
    fn insert_when_missing() {
        let input = "{\n  // c\n  \"a\": 1,\n}\n";
        let out = set_string(input, &["b"], "X").unwrap();
        assert_eq!(out, "{\n  // c\n  \"a\": 1,\n  \"b\": \"X\",\n}\n");
        let input = "{\n  \"a\": 1\n}";
        let out = set_string(input, &["b"], "X").unwrap();
        assert_eq!(out, "{\n  \"a\": 1,\n  \"b\": \"X\"\n}");
    }

    #[test]
    fn insert_into_empty_object() {
        assert_eq!(
            set_string("{}", &["b"], "X").unwrap(),
            "{\n    \"b\": \"X\"\n}"
        );
        assert_eq!(
            set_string("", &["b"], "X").unwrap(),
            "{\n    \"b\": \"X\"\n}"
        );
    }

    #[test]
    fn insert_nested_creates_objects() {
        let input = "{\"profiles\":{\"list\":[]}}";
        let path = ["profiles", "defaults", "font", "face"];
        let out = set_string(input, &path, "X").unwrap();
        assert_eq!(get_string(&out, &path).as_deref(), Some("X"));
        assert!(out.contains("\"list\":[]"));
        let again = set_string(&out, &path, "Y").unwrap();
        assert_eq!(get_string(&again, &path).as_deref(), Some("Y"));
    }

    #[test]
    fn crlf_and_bom_preserved() {
        let input = "\u{feff}{\r\n  \"a\": 1\r\n}\r\n";
        let out = set_string(input, &["b"], "X").unwrap();
        assert!(out.starts_with('\u{feff}'));
        let bytes = out.as_bytes();
        for (i, b) in bytes.iter().enumerate() {
            if *b == b'\n' {
                assert_eq!(bytes[i - 1], b'\r', "bare LF in {out:?}");
            }
        }
        assert_eq!(get_string(&out, &["b"]).as_deref(), Some("X"));
    }

    #[test]
    fn set_replaces_non_string_value() {
        assert_eq!(
            set_string("{\"a\": null}", &["a"], "X").unwrap(),
            "{\"a\": \"X\"}"
        );
        assert_eq!(get_string("{\"a\": 3}", &["a"]), None);
    }

    #[test]
    fn remove_restores_original_bytes() {
        let input = "{\n  // c\n  \"a\": 1,\n}\n";
        let added = set_string(input, &["b"], "X").unwrap();
        assert_eq!(remove(&added, &["b"]).unwrap(), input);
        let input = "{\n  \"a\": 1\n}";
        let added = set_string(input, &["b"], "X").unwrap();
        assert_eq!(remove(&added, &["b"]).unwrap(), input);
        let removed = remove(VSCODE, &["editor.fontFamily"]).unwrap();
        assert_eq!(get(&removed, &["editor.fontFamily"]), None);
        assert!(removed.contains("\"editor.fontSize\": 14,"));
        assert!(removed.contains("\"files.autoSave\": \"off\","));
        assert_eq!(remove(input, &["zzz"]).unwrap(), input);
    }

    #[test]
    fn remove_first_of_many() {
        let input = "{\n  \"a\": 1,\n  \"b\": 2\n}";
        assert_eq!(remove(input, &["a"]).unwrap(), "{\n  \"b\": 2\n}");
    }

    #[test]
    fn strings_with_slashes_not_comments() {
        let input = "{\"u\":\"http://x/*y*/\", \"a\":\"1\"}";
        let out = set_string(input, &["a"], "2").unwrap();
        assert_eq!(out, "{\"u\":\"http://x/*y*/\", \"a\":\"2\"}");
    }

    #[test]
    fn nested_key_with_same_name_not_matched() {
        let input = "{\"x\": {\"a\": \"inner\"}, \"a\": \"outer\"}";
        assert_eq!(get_string(input, &["a"]).as_deref(), Some("outer"));
    }

    #[test]
    fn escapes_value() {
        let out = set_string("{}", &["a"], "a\"b\\c").unwrap();
        assert!(out.contains(r#""a\"b\\c""#));
        assert_eq!(get_string(&out, &["a"]).as_deref(), Some("a\"b\\c"));
        assert_eq!(get_string(r#"{"a":"ç\n"}"#, &["a"]).as_deref(), Some("ç\n"));
    }

    #[test]
    fn non_object_root_is_error() {
        assert!(set_string("[]", &["a"], "X").is_err());
        assert!(set_string("{\"a\": 1}", &["a", "b"], "X").is_err());
        assert!(set_string("{\"a\": ", &["a"], "X").is_err());
    }
}
