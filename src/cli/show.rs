//! Small helpers that turn answers into lines for people.

use serde_json::Value;

/// A JSON value as plain text. Nothing becomes empty text.
pub fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// `["a", "b"]` as `a, b`.
pub fn joined(value: &Value) -> String {
    let parts: Vec<String> = value.as_array().into_iter().flatten().map(text).collect();
    parts.join(", ")
}

/// One line for each item of a list.
pub fn lines(list: &Value, line: impl Fn(&Value) -> String) -> String {
    let lines: Vec<String> = list.as_array().into_iter().flatten().map(line).collect();
    lines.join("\n")
}

/// Says so when there is nothing to list.
pub fn or_none(lines: String, none: &str) -> String {
    if lines.is_empty() { none.to_string() } else { lines }
}

/// A problem of a skill in words.
pub fn problem(problem: &Value) -> String {
    let detail = text(&problem["detail"]);
    match problem["kind"].as_str().unwrap_or_default() {
        "broken_link" => "The link points to a folder that no longer exists".into(),
        "unreadable" => format!("Could not read SKILL.md: {detail}"),
        "missing_header" => "SKILL.md has no header".into(),
        "invalid_header" => format!("The header has a mistake: {detail}"),
        "missing_name" => "The header has no name".into(),
        "secret" => format!("Something looks like a password or key: {detail}"),
        "missing_description" => "The header has no description".into(),
        other => other.to_string(),
    }
}

/// A finding of the safety check in words.
pub fn finding(finding: &Value) -> String {
    let place = match finding["line"].as_u64() {
        Some(line) => format!("{}:{line}", text(&finding["file"])),
        None => text(&finding["file"]),
    };
    format!("{}: {} ({place})", text(&finding["level"]), text(&finding["title"]))
}
