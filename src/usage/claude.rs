//! Claude Code: `~/.claude/projects/<project>/<session>.jsonl`, and
//! `<session>/subagents/agent-*.jsonl` for its helpers.
//!
//! This reader relies on two kinds of lines:
//!
//! ```text
//! {"type":"assistant","timestamp":..,"message":{"content":[
//!   {"type":"tool_use","id":"toolu_1","name":"Skill","input":{"skill":"pdf"}}]}}
//! {"type":"user","uuid":"..","timestamp":..,"message":{"content":
//!   "<command-message>pdf</command-message>\n<command-name>/pdf</command-name>"}}
//! ```
//!
//! Older versions wrote `input.command` instead of `input.skill`. Every line
//! also has `cwd`, the folder Claude Code works in.

use serde_json::Value;

use super::log_files::{Format, Found, LogState};
use super::{Kind, clean_name, tag, texts};

pub const FORMAT: Format = Format { folders: &[".claude/projects"], is_interesting, read_line };

fn is_interesting(line: &str, state: &LogState) -> bool {
    line.contains("\"Skill\"")
        || line.contains("<command-name>")
        // The person's next message ends the wait for Claude's own call.
        || (state.typed.is_some() && line.contains("\"user\""))
}

fn read_line(line: &Value, state: &mut LogState) -> Vec<Found> {
    if state.project.is_none() {
        state.project = line["cwd"].as_str().map(str::to_string);
    }
    let content = &line["message"]["content"];
    match line["type"].as_str() {
        Some("assistant") => skill_calls(content, state),
        // `isMeta` marks text that Claude Code added, such as the skill itself.
        Some("user") if line["isMeta"] != Value::Bool(true) => {
            typed_command(line, content, state).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

fn skill_calls(content: &Value, state: &mut LogState) -> Vec<Found> {
    let mut calls = Vec::new();
    for part in content.as_array().into_iter().flatten() {
        if part["type"] != "tool_use" || part["name"] != "Skill" {
            continue;
        }
        let input = &part["input"];
        let name = input["skill"].as_str().or(input["command"].as_str()).and_then(clean_name);
        let (Some(skill), Some(id)) = (name, part["id"].as_str()) else { continue };
        let was_typed = state.typed.as_deref().is_some_and(|typed| same_skill(typed, &skill));
        let kind = if was_typed {
            state.typed = None;
            Kind::AfterTyped
        } else {
            Kind::Called
        };
        calls.push(Found { id: id.to_string(), skill, kind });
    }
    calls
}

fn typed_command(line: &Value, content: &Value, state: &mut LogState) -> Option<Found> {
    // Results of tools are also "user" lines, but have no text of their own.
    let text = *texts(content).first()?;
    state.typed = None;
    // The tag must come first. Otherwise it is text that somebody pasted.
    if !text.trim_start().starts_with("<command-") {
        return None;
    }
    let skill = clean_name(tag(text, "command-name")?)?;
    let id = line["uuid"].as_str()?.to_string();
    state.typed = Some(skill.clone());
    Some(Found { id, skill, kind: Kind::Typed })
}

/// `/review` and `docs:review` can be the same skill of the plugin `docs`.
fn same_skill(typed: &str, called: &str) -> bool {
    typed == called || typed.rsplit(':').next() == called.rsplit(':').next()
}
