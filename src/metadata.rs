//! Reads the header at the top of a `SKILL.md` file.
//!
//! A header looks like this:
//!
//! ```text
//! ---
//! name: pdf-tools
//! description: Use when working with PDF files.
//! ---
//! ```

use serde::Serialize;
use serde_yaml_ng::Value;

/// Something wrong with a skill that its owner may want to fix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum Problem {
    /// The skill's link points to something that no longer exists.
    BrokenLink,
    /// The file or folder could not be read. Holds the reason.
    Unreadable(String),
    MissingHeader,
    /// The header is not valid YAML. Holds the reason.
    InvalidHeader(String),
    MissingName,
    MissingDescription,
    /// Something that looks like a password or key. Holds the place, never the
    /// secret.
    Secret(String),
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub name: Option<String>,
    pub description: Option<String>,
    pub problems: Vec<Problem>,
}

pub fn parse(text: &str) -> Metadata {
    let mut metadata = Metadata::default();

    let Some(header) = header(text) else {
        metadata.problems.push(Problem::MissingHeader);
        return metadata;
    };

    match serde_yaml_ng::from_str::<Value>(&header) {
        Ok(yaml) => {
            metadata.name = text_field(&yaml, "name");
            metadata.description = text_field(&yaml, "description");
        }
        Err(error) => {
            // Many real skills have a small YAML mistake, such as an unquoted
            // colon. Report it, but still show the name if we can.
            metadata.problems.push(Problem::InvalidHeader(error.to_string()));
            metadata.name = simple_field(&header, "name");
            metadata.description = simple_field(&header, "description");
        }
    }

    if metadata.name.is_none() {
        metadata.problems.push(Problem::MissingName);
    }
    if metadata.description.is_none() {
        metadata.problems.push(Problem::MissingDescription);
    }
    metadata
}

/// The text after the header, which an agent reads only when it uses the skill.
/// Without a header this is the whole file.
pub fn body(text: &str) -> &str {
    if header(text).is_none() {
        return text;
    }
    let mut position = 0;
    let mut markers = 0;
    for line in text.split_inclusive('\n') {
        position += line.len();
        if line.trim_start_matches('\u{feff}').trim_end() == "---" {
            markers += 1;
        }
        if markers == 2 {
            break;
        }
    }
    &text[position..]
}

/// Returns the lines between the first two `---` lines.
fn header(text: &str) -> Option<String> {
    // Some Windows editors add an invisible marker at the start of a file.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // `lines` handles both Unix and Windows line endings.
    let mut lines = text.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }

    let mut header = String::new();
    for line in lines {
        if line.trim_end() == "---" {
            return Some(header);
        }
        header.push_str(line);
        header.push('\n');
    }
    // The closing `---` never came.
    None
}

fn text_field(yaml: &Value, key: &str) -> Option<String> {
    let text = match yaml.get(key)? {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => number.to_string(),
        Value::Bool(value) => value.to_string(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

/// A backup for broken YAML: finds a line that starts with `key:`.
fn simple_field(header: &str, key: &str) -> Option<String> {
    header.lines().find_map(|line| {
        let value = line.strip_prefix(key)?.strip_prefix(':')?.trim();
        let value = value.trim_matches(['"', '\'']);
        let is_block_marker = value.starts_with(['|', '>']);
        (!value.is_empty() && !is_block_marker).then(|| value.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_name_and_description() {
        let metadata =
            parse("---\nname: pdf\ndescription: >\n  Works with\n  PDF files\n---\n# PDF");
        assert_eq!(metadata.name.as_deref(), Some("pdf"));
        assert_eq!(metadata.description.as_deref(), Some("Works with PDF files"));
        assert!(metadata.problems.is_empty());
    }

    #[test]
    fn accepts_windows_files() {
        let metadata = parse("\u{feff}---\r\nname: pdf\r\ndescription: PDF files\r\n---\r\n");
        assert_eq!(metadata.name.as_deref(), Some("pdf"));
        assert!(metadata.problems.is_empty());
    }

    #[test]
    fn dashes_inside_a_value_do_not_end_the_header() {
        let metadata = parse("---\nname: pdf\ndescription: before --- after\n---\n");
        assert_eq!(metadata.description.as_deref(), Some("before --- after"));
    }

    #[test]
    fn broken_yaml_is_reported_but_still_named() {
        let metadata = parse("---\nname: pdf\ndescription: Use when: a PDF is open\n---\n");
        assert_eq!(metadata.name.as_deref(), Some("pdf"));
        assert_eq!(metadata.description.as_deref(), Some("Use when: a PDF is open"));
        assert!(matches!(metadata.problems[..], [Problem::InvalidHeader(_)]));
    }

    #[test]
    fn finds_the_text_after_the_header() {
        assert_eq!(body("---\nname: pdf\n---\n# PDF\n---\nmore"), "# PDF\n---\nmore");
        assert_eq!(body("\u{feff}---\r\nname: pdf\r\n---\r\ntext"), "text");
        assert_eq!(body("---\nname: pdf\n---"), "");
        assert_eq!(body("# No header"), "# No header");
    }

    #[test]
    fn reports_missing_parts() {
        assert_eq!(parse("# Just text").problems, [Problem::MissingHeader]);
        assert_eq!(parse("---\nname: pdf\n").problems, [Problem::MissingHeader]);
        assert_eq!(parse("").problems, [Problem::MissingHeader]);
        assert_eq!(
            parse("---\nname: ''\n---\n").problems,
            [Problem::MissingName, Problem::MissingDescription]
        );
    }
}
