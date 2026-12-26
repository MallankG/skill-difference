//! Pi: `~/.pi/agent/sessions/<project>/<time>_<id>.jsonl`.
//!
//! Like Codex, Pi opens a skill with an ordinary tool, so this is an estimate.
//! We rely on these lines (Pi's `session-format.md`):
//!
//! ```text
//! {"type":"session","cwd":"/work","timestamp":..}
//! {"type":"message","id":"a1b2c3d4","timestamp":..,"message":{"role":"assistant",
//!   "content":[{"type":"toolCall","id":"call_1","name":"read","arguments":{"path":"a/SKILL.md"}}]}}
//! ```
//!
//! When the person types `/skill:name`, Pi writes a user message that starts
//! with `<skill name="..." location="...">`.

use serde_json::Value;

use super::log_files::{Format, Found, LogState};
use super::{Kind, clean_name, skills_in_paths, texts};

pub const FORMAT: Format = Format {
    folders: &[".pi/agent/sessions"],
    is_interesting: |line, _| line.contains("SKILL.md") || line.contains("<skill name="),
    read_line,
};

fn read_line(line: &Value, state: &mut LogState) -> Vec<Found> {
    if state.project.is_none() {
        state.project = line["cwd"].as_str().map(str::to_string);
    }
    let message = &line["message"];
    match message["role"].as_str() {
        Some("assistant") => opened_skills(&message["content"]),
        Some("user") => typed_skill(line, &message["content"]).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn opened_skills(content: &Value) -> Vec<Found> {
    let mut found = Vec::new();
    for part in content.as_array().into_iter().flatten() {
        // Writing a skill is not using it.
        let is_edit = part["name"] == "write" || part["name"] == "edit";
        let Some(call) = part["id"].as_str() else { continue };
        if part["type"] == "toolCall" && !is_edit {
            found.extend(skills_in_paths(&part["arguments"]).into_iter().map(|skill| Found {
                id: format!("{call}:{skill}"),
                skill,
                kind: Kind::Called,
            }));
        }
    }
    found
}

fn typed_skill(line: &Value, content: &Value) -> Option<Found> {
    let text = *texts(content).first()?;
    let skill = clean_name(text.strip_prefix("<skill name=\"")?.split('"').next()?)?;
    // Short ids such as `a1b2c3d4` are unique in one session only.
    let id = format!("{}:{}:{skill}", line["timestamp"].as_str()?, line["id"].as_str()?);
    Some(Found { id, skill, kind: Kind::Called })
}
