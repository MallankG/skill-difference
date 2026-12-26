//! Codex: `~/.codex/sessions/<year>/<month>/<day>/rollout-*.jsonl`. Finished
//! sessions can move to `~/.codex/archived_sessions`.
//!
//! Codex has no log entry for "used a skill". It opens the skill's file with an
//! ordinary command, so we count tool calls that name a `SKILL.md`. This is an
//! estimate. We rely on these lines (`ResponseItem` in Codex's source code):
//!
//! ```text
//! {"type":"session_meta","payload":{"cwd":"/work"}}
//! {"type":"response_item","timestamp":..,"payload":{"type":"function_call",
//!   "name":"exec_command","call_id":"call_1","arguments":"{\"cmd\":\"cat a/SKILL.md\"}"}}
//! ```
//!
//! `custom_tool_call` has `input` instead of `arguments`, and `local_shell_call`
//! has `action.command`. Other lines are not searched: the instructions at the
//! start of a session name every installed skill.
//!
//! When the person asks for a skill with `$name`, Codex adds a message that
//! starts with `<skill>` and has the name in `<name>`.

use serde_json::Value;

use super::log_files::{Format, Found, LogState};
use super::{Kind, clean_name, skills_in_paths, tag, texts};

pub const FORMAT: Format = Format {
    folders: &[".codex/sessions", ".codex/archived_sessions"],
    is_interesting: |line, _| line.contains("SKILL.md") || line.contains("<skill>"),
    read_line,
};

fn read_line(line: &Value, state: &mut LogState) -> Vec<Found> {
    let payload = &line["payload"];
    if state.project.is_none() {
        state.project = payload["cwd"].as_str().map(str::to_string);
    }
    if line["type"] != "response_item" {
        return Vec::new();
    }
    let arguments = match payload["type"].as_str() {
        Some("message") => return attached_skills(line, payload),
        Some("function_call") => &payload["arguments"],
        Some("custom_tool_call") => &payload["input"],
        Some("local_shell_call") => &payload["action"]["command"],
        _ => return Vec::new(),
    };
    if is_edit(payload, arguments) {
        return Vec::new();
    }
    let Some(call) = payload["call_id"].as_str().or(payload["id"].as_str()) else {
        return Vec::new();
    };
    // The arguments are usually JSON inside a text.
    let inner = arguments.as_str().and_then(|text| serde_json::from_str::<Value>(text).ok());
    skills_in_paths(inner.as_ref().unwrap_or(arguments))
        .into_iter()
        .map(|skill| Found { id: format!("{call}:{skill}"), skill, kind: Kind::Called })
        .collect()
}

/// Writing a skill is not using it.
fn is_edit(payload: &Value, arguments: &Value) -> bool {
    payload["name"] == "apply_patch" || arguments.to_string().contains("*** Begin Patch")
}

fn attached_skills(line: &Value, message: &Value) -> Vec<Found> {
    if message["role"] != "user" {
        return Vec::new();
    }
    let time = line["timestamp"].as_str().unwrap_or_default();
    texts(&message["content"])
        .into_iter()
        .filter(|text| text.trim_start().starts_with("<skill>"))
        .filter_map(|text| clean_name(tag(text, "name")?))
        .map(|skill| Found { id: format!("{time}:{skill}"), skill, kind: Kind::Called })
        .collect()
}
