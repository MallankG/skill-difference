//! Turns what a person types into ids.

use std::path::Path;

use serde_json::{Value, json};
use skill_difference::error::{Error, Result};
use skill_difference::files;

use super::show::text;
use super::{Session, Where};

/// Every skill, as `skills.list` gives it.
pub fn all_skills(session: &Session) -> Result<Vec<Value>> {
    Ok(items(session.call("skills.list", json!({}))?["skills"].take()))
}

pub fn skills(session: &Session, names: &[String]) -> Result<Vec<Value>> {
    let all = all_skills(session)?;
    let found: Result<Vec<Value>> =
        names.iter().map(|name| pick(&all, name, &["slug", "name"], "skill").cloned()).collect();
    found
}

pub fn skill(session: &Session, name: &str) -> Result<Value> {
    pick(&all_skills(session)?, name, &["slug", "name"], "skill").cloned()
}

pub fn agent_id(session: &Session, name: &str) -> Result<String> {
    let agents = items(session.call("agents.list", json!({}))?);
    Ok(text(&pick(&agents, name, &["name"], "agent")?["id"]))
}

pub fn preset_id(session: &Session, name: &str) -> Result<String> {
    let presets = items(session.call("presets.list", json!({}))?);
    Ok(text(&pick(&presets, name, &["name"], "preset")?["id"]))
}

pub fn project_id(session: &Session, name: &str) -> Result<String> {
    let projects = items(session.call("projects.list", json!({}))?);
    // `.` and other short forms of the path work too.
    let path = files::canonicalize(Path::new(name)).unwrap_or_default();
    if let Some(project) = projects.iter().find(|one| Path::new(&text(&one["path"])) == path) {
        return Ok(text(&project["id"]));
    }
    Ok(text(&pick(&projects, name, &["name", "path"], "project")?["id"]))
}

/// The targets for the API. No agent at all is a mistake here.
pub fn targets(session: &Session, place: &Where) -> Result<Vec<Value>> {
    if place.agents.is_empty() {
        return Err(Error::invalid("Say which agent, such as --agent claude-code."));
    }
    let project = place.project.as_deref().map(|name| project_id(session, name)).transpose()?;
    let mut targets = Vec::new();
    for name in &place.agents {
        targets.push(json!({ "agent_id": agent_id(session, name)?, "project_id": project }));
    }
    Ok(targets)
}

/// The one item with this id, or with this text in one of the fields.
pub fn pick<'a>(
    items: &'a [Value],
    wanted: &str,
    fields: &[&str],
    what: &str,
) -> Result<&'a Value> {
    if let Some(item) = items.iter().find(|item| item["id"] == wanted) {
        return Ok(item);
    }
    let wanted_small = wanted.to_lowercase();
    let is_match = |item: &&Value| {
        fields.iter().any(|field| {
            item[*field].as_str().is_some_and(|text| text.to_lowercase() == wanted_small)
        })
    };
    let found: Vec<&Value> = items.iter().filter(is_match).collect();
    match found.as_slice() {
        [one] => Ok(one),
        [] => Err(Error::not_found(format!("There is no {what} called \"{wanted}\"."))),
        // Guessing could delete the wrong one.
        _ => Err(Error::invalid(format!(
            "There is more than one {what} called \"{wanted}\". Use an id."
        ))
        .with_details(
            found.iter().map(|item| format!("{}  {}", text(&item["id"]), text(&item["path"]))),
        )),
    }
}

/// The parts of a JSON list.
pub fn items(value: Value) -> Vec<Value> {
    match value {
        Value::Array(items) => items,
        _ => Vec::new(),
    }
}

pub fn ids(skills: &[Value]) -> Vec<String> {
    skills.iter().map(|skill| text(&skill["id"])).collect()
}
