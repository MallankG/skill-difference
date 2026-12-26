//! What the hourly background job does.

use serde_json::{Value, json};
use skill_difference::error::{Code, Error, Result};
use skill_difference::{release, service};

use super::Session;
use super::get::refuse_unfinished;
use super::show::{lines, text};

/// Does everything that is due. One failure does not stop the rest.
pub fn run(session: &Session) -> Result<()> {
    let due = service::due(&session.app)?;
    let mut steps = vec![step("usage", session.call("usage.refresh", json!({})).map(drop))];
    steps.push(step("release", release::check_if_due(&session.app)));
    if due.check_updates {
        steps.push(step("updates", update(session, due.apply_updates)));
    }
    if due.backup {
        steps.push(step("backup", session.call("backup.run", json!({})).map(drop)));
    }

    let answer = Value::Array(steps);
    let line = |step: &Value| match step["error"].as_str() {
        Some(error) => format!("{}: {error}", text(&step["step"])),
        None => format!("{}: done", text(&step["step"])),
    };
    session.print(&answer, lines(&answer, line));
    let failed: Vec<String> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter(|step| step["error"].is_string())
        .map(|step| text(&step["step"]))
        .collect();
    if failed.is_empty() {
        return Ok(());
    }
    Err(Error::new(Code::Io, "Some of the work failed:").with_details(failed))
}

fn step(name: &str, result: Result<()>) -> Value {
    json!({ "step": name, "error": result.err().map(|error| error.message) })
}

/// Nobody is there to ask, so skills that need an answer wait for the person.
fn update(session: &Session, apply: bool) -> Result<()> {
    let checked = session.call("updates.check", json!({}))?;
    let is_available = |one: &&Value| one["status"] == "available";
    let available: Vec<String> = checked
        .as_array()
        .into_iter()
        .flatten()
        .filter(is_available)
        .map(|one| format!("lib:{}", text(&one["slug"])))
        .collect();
    if !apply || available.is_empty() {
        return Ok(());
    }
    let mut applied = session.call("updates.apply", json!({ "ids": available }))?;
    if let Some(applied) = applied.as_array_mut() {
        applied.retain(|one| one["status"] == "error");
    }
    refuse_unfinished(&applied)
}
