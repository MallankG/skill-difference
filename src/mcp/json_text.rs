//! Changes one value in the text of a JSON file.
//!
//! Reading a whole file and writing it again would change its layout and some
//! numbers. These functions replace only the bytes of one value.

use std::ops::Range;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::error::{Error, Result};

/// One `"key": value` in the text.
struct Member {
    key: String,
    start: usize,
    value: Range<usize>,
}

struct Object {
    members: Vec<Member>,
    /// Between the braces.
    inside: Range<usize>,
}

/// Puts `value` at `path`, for example `["mcpServers", "github"]`, and adds the
/// objects on the way when they are missing. `text` must be valid JSON.
pub fn set(text: &str, path: &[String], value: &Value) -> Result<String> {
    let mut start = first_not_space(text, 0);
    for (depth, key) in path.iter().enumerate() {
        if text.as_bytes().get(start) != Some(&b'{') {
            return Err(Error::invalid("This settings file has an unexpected shape."));
        }
        let object = read_object(text, start);
        let Some(member) = object.members.iter().rfind(|member| member.key == *key) else {
            let value = nested(&path[depth + 1..], value.clone());
            return add_member(text, &object, depth, key, &value);
        };
        let is_last = depth + 1 == path.len();
        if is_last || &text[member.value.clone()] == "null" {
            let value = nested(&path[depth + 1..], value.clone());
            let new = pretty(text, &value, depth + 1)?;
            return Ok(replace(text, member.value.clone(), &new));
        }
        start = member.value.start;
    }
    Ok(text.to_string())
}

/// Takes out the value at `path`. Nothing changes when it is not there.
pub fn remove(text: &str, path: &[String]) -> String {
    let mut start = first_not_space(text, 0);
    for (depth, key) in path.iter().enumerate() {
        if text.as_bytes().get(start) != Some(&b'{') {
            break;
        }
        let object = read_object(text, start);
        let Some(index) = object.members.iter().rposition(|member| member.key == *key) else {
            break;
        };
        let member = &object.members[index];
        if depth + 1 < path.len() {
            start = member.value.start;
            continue;
        }
        // One comma has to go too: the next one, or else the one before.
        let range = if let Some(next) = object.members.get(index + 1) {
            member.start..next.start
        } else if index > 0 {
            object.members[index - 1].value.end..member.value.end
        } else {
            object.inside
        };
        return replace(text, range, "");
    }
    text.to_string()
}

/// `{"a": {"b": value}}` for the path `a`, `b`.
fn nested(path: &[String], value: Value) -> Value {
    path.iter().rev().fold(value, |value, key| {
        let mut object = Map::new();
        object.insert(key.clone(), value);
        Value::Object(object)
    })
}

fn add_member(
    text: &str,
    object: &Object,
    depth: usize,
    key: &str,
    value: &Value,
) -> Result<String> {
    let newline = newline(text);
    let indent = indent(text);
    let member = format!(
        "{newline}{}{}: {}",
        indent.repeat(depth + 1),
        serde_json::to_string(key)?,
        pretty(text, value, depth + 1)?
    );
    Ok(match object.members.last() {
        Some(last) => {
            let end = last.value.end;
            replace(text, end..end, &format!(",{member}"))
        }
        None => {
            let member = format!("{member}{newline}{}", indent.repeat(depth));
            replace(text, object.inside.clone(), &member)
        }
    })
}

fn replace(text: &str, range: Range<usize>, new: &str) -> String {
    format!("{}{new}{}", &text[..range.start], &text[range.end..])
}

/// Writes `value` with the file's own indentation and line ends.
fn pretty(text: &str, value: &Value, depth: usize) -> Result<String> {
    let indent = indent(text);
    let formatter = serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes());
    let mut bytes = Vec::new();
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut bytes, formatter))?;
    let new = String::from_utf8_lossy(&bytes);
    // Line ends inside JSON strings are always escaped, so these are all layout.
    Ok(new.replace('\n', &format!("{}{}", newline(text), indent.repeat(depth))))
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// The spaces before the first key, or two spaces.
fn indent(text: &str) -> &str {
    let start = first_not_space(text, 0) + 1;
    let space = text.get(start..first_not_space(text, start)).unwrap_or_default();
    match space.rsplit_once('\n') {
        Some((_, indent)) if !indent.is_empty() => indent,
        _ => "  ",
    }
}

/// Reads the object that starts at `start`. The text is known to be valid.
fn read_object(text: &str, start: usize) -> Object {
    let bytes = text.as_bytes();
    let mut members = Vec::new();
    let mut at = first_not_space(text, start + 1);
    while bytes.get(at) == Some(&b'"') {
        let key_end = skip_value(text, at);
        let key = serde_json::from_str(&text[at..key_end]).unwrap_or_default();
        let colon = first_not_space(text, key_end);
        let value_start = first_not_space(text, colon + 1);
        let value_end = skip_value(text, value_start);
        members.push(Member { key, start: at, value: value_start..value_end });
        at = first_not_space(text, value_end);
        if bytes.get(at) == Some(&b',') {
            at = first_not_space(text, at + 1);
        }
    }
    Object { members, inside: start + 1..at }
}

/// The position after the value that starts at `start`.
fn skip_value(text: &str, start: usize) -> usize {
    let mut depth = 0;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, byte) in text.as_bytes()[start..].iter().enumerate() {
        let at = start + offset;
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => {
                    in_string = false;
                    if depth == 0 {
                        return at + 1;
                    }
                }
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            // The end of a number or word at the end of the object around it.
            b'}' | b']' if depth == 0 => return at,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return at + 1;
                }
            }
            b',' | b' ' | b'\t' | b'\r' | b'\n' if depth == 0 => return at,
            _ => {}
        }
    }
    text.len()
}

fn first_not_space(text: &str, start: usize) -> usize {
    let rest = text.as_bytes().get(start..).unwrap_or_default();
    let spaces = rest.iter().take_while(|byte| byte.is_ascii_whitespace()).count();
    start + spaces
}

/// Takes out `//` and `/* */` comments and commas before a closing bracket.
pub fn without_comments(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    let mut in_string = false;
    while let Some(character) = characters.next() {
        match character {
            '\\' if in_string => {
                plain.push(character);
                plain.extend(characters.next());
                continue;
            }
            '"' => in_string = !in_string,
            '/' if !in_string && characters.peek() == Some(&'/') => {
                while characters.next_if(|next| *next != '\n').is_some() {}
                continue;
            }
            '/' if !in_string && characters.peek() == Some(&'*') => {
                characters.next();
                let mut last = ' ';
                for next in characters.by_ref() {
                    if last == '*' && next == '/' {
                        break;
                    }
                    last = next;
                }
                continue;
            }
            '}' | ']' if !in_string => {
                let end = plain.trim_end().len();
                if plain[..end].ends_with(',') {
                    plain.truncate(end - 1);
                }
            }
            _ => {}
        }
        plain.push(character);
    }
    plain
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn path(keys: &[&str]) -> Vec<String> {
        keys.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn replaces_only_the_named_value() {
        let text = "{\n    \"big\": 1e5, \"odd\":[1,2 ,3],\n    \"s\": {\"a\": {\"x\": \"}\\\"\"}, \"b\": 1}\n}\n";
        let new = set(text, &path(&["s", "b"]), &json!({"y": 2})).unwrap();
        assert!(new.starts_with(&text[..text.find("1}\n").unwrap()]));
        assert!(new.contains("\"b\": {\n            \"y\": 2\n        }}"));
        assert_eq!(serde_json::from_str::<Value>(&new).unwrap()["s"]["b"], json!({"y": 2}));
    }

    #[test]
    fn adds_missing_objects() {
        for text in
            ["{}", "{ }", "{\"a\":1}", "{\"s\": null}", "{\"s\":{}}", "{\r\n\t\"a\": 1\r\n}"]
        {
            let new = set(text, &path(&["s", "x"]), &json!(true)).unwrap();
            let value: Value = serde_json::from_str(&new).unwrap();
            assert_eq!(value["s"]["x"], json!(true), "{text}");
        }
        assert!(set("{\"s\": 5}", &path(&["s", "x"]), &json!(true)).is_err());
    }

    #[test]
    fn removes_first_middle_last_and_only() {
        let text = r#"{"s": {"a": 1, "b": [2], "c": "3"}}"#;
        for name in ["a", "b", "c"] {
            let new = remove(text, &path(&["s", name]));
            let value: Value = serde_json::from_str(&new).unwrap();
            assert_eq!(value["s"].as_object().unwrap().len(), 2);
            assert!(value["s"].get(name).is_none());
        }
        assert_eq!(remove(r#"{"s": {"a": 1}}"#, &path(&["s", "a"])), r#"{"s": {}}"#);
        assert_eq!(remove(text, &path(&["s", "missing"])), text);
    }

    #[test]
    fn what_is_added_can_be_removed_without_a_trace() {
        let text = "{\n  \"s\": {\n    \"a\": 1.50\n  },\n  \"z\": \"é\"\n}\n";
        let added = set(text, &path(&["s", "b"]), &json!({"k": [1]})).unwrap();
        assert_eq!(remove(&added, &path(&["s", "b"])), text);
    }

    #[test]
    fn reads_around_comments() {
        let text = "{ // one\n \"a\": \"http://x\", /* two */ \"b\": [1,], }";
        let value: Value = serde_json::from_str(&without_comments(text)).unwrap();
        assert_eq!(value, json!({"a": "http://x", "b": [1]}));
    }
}
