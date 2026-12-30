//! Commands for the skills on this computer.

use std::path::{Path, PathBuf};

use clap::Args;
use serde_json::{Value, json};
use skill_difference::error::{Error, Result};
use skill_difference::library::{self, Mode, Plan, Target};
use skill_difference::usage;

use super::find::{self, ids};
use super::show::{joined, lines, or_none, problem, text};
use super::{Agree, How, Session, Where};

#[derive(Args)]
pub struct ListArgs {
    /// Only skills that this agent can use
    #[arg(long, short)]
    agent: Option<String>,
    /// Only skills with this tag
    #[arg(long)]
    tag: Option<String>,
}

pub fn list(session: &Session, args: &ListArgs) -> Result<()> {
    if session.json {
        // Otherwise a new install would say that nothing was ever used. The
        // list is still right without fresh counts.
        let _ = usage::refresh_if_stale(&session.app);
    }
    let mut answer = session.call("skills.list", json!({}))?;
    let agent = args.agent.as_deref().map(|name| find::agent_id(session, name)).transpose()?;
    if let Some(skills) = answer["skills"].as_array_mut() {
        skills.retain(|skill| {
            let has = |field: &str, wanted: &Option<String>| match wanted {
                Some(wanted) => {
                    skill[field].as_array().is_some_and(|all| all.iter().any(|one| one == wanted))
                }
                None => true,
            };
            has("agents", &agent) && has("tags", &args.tag)
        });
    }
    // Hundreds of dead links would hide the skills.
    let (broken, working): (Vec<Value>, Vec<Value>) =
        find::items(answer["skills"].clone()).into_iter().partition(is_broken_link);
    let count = working.len();
    let mut text = or_none(lines(&json!(working), one_line), "No skills.");
    if !broken.is_empty() {
        text.push_str(&format!(
            "\n\n! {} links lead nowhere. See them with: skill-difference doctor",
            broken.len()
        ));
    }
    for folder in answer["unreadable_folders"].as_array().into_iter().flatten() {
        let (path, reason) = (self::text(&folder["path"]), self::text(&folder["reason"]));
        text.push_str(&format!("\n! Could not read {path}: {reason}"));
    }
    session.print(&answer, format!("{text}\n\n{count} skills"));
    Ok(())
}

/// A link to a folder that is gone.
pub fn is_broken_link(skill: &Value) -> bool {
    skill["problems"]
        .as_array()
        .is_some_and(|all| all.iter().any(|one| one["kind"] == "broken_link"))
}

fn one_line(skill: &Value) -> String {
    let state = if skill["off_id"].is_string() {
        "switched off".to_string()
    } else {
        or_none(joined(&skill["agents"]), "no agent")
    };
    let mut line = format!("{}  [{state}]  {}", text(&skill["name"]), text(&skill["id"]));
    for found in skill["problems"].as_array().into_iter().flatten() {
        line.push_str(&format!("\n    ! {}", problem(found)));
    }
    line
}

#[derive(Args)]
pub struct ShowArgs {
    skill: String,
    /// Print one file of the skill instead
    #[arg(long, value_name = "PATH")]
    file: Option<String>,
}

pub fn show(session: &Session, args: &ShowArgs) -> Result<()> {
    let id = text(&find::skill(session, &args.skill)?["id"]);
    if let Some(path) = &args.file {
        let answer = session.call("skills.read_file", json!({ "id": id, "path": path }))?;
        let content = match answer["text"].as_str() {
            Some(content) => content.to_string(),
            None => format!("This file cannot be shown: {}.", text(&answer["reason"])),
        };
        session.print(&answer, content);
        return Ok(());
    }
    let skill = session.call("skills.get", json!({ "id": id }))?;
    let places = lines(&skill["locations"], |place| format!("  {}", text(&place["path"])));
    let files = lines(&skill["file_list"], |file| format!("  {}", text(&file["path"])));
    let answer = format!(
        "{}  {id}\n{}\n\nFiles are in {}\n\nAgents: {}\n{places}\n\nFiles:\n{files}\n\n{}",
        text(&skill["name"]),
        text(&skill["description"]),
        text(&skill["path"]),
        or_none(joined(&skill["agents"]), "none"),
        text(&skill["document"]),
    );
    session.print(&skill, answer);
    Ok(())
}

#[derive(Args)]
pub struct NewArgs {
    /// A short name, such as release-notes
    name: String,
    /// When an agent should use it
    #[arg(long, short)]
    description: String,
    #[command(flatten)]
    place: Where,
}

pub fn new(session: &Session, args: &NewArgs) -> Result<()> {
    let targets = if args.place.agents.is_empty() {
        Vec::new()
    } else {
        find::targets(session, &args.place)?
    };
    let body = json!({ "name": args.name, "description": args.description, "targets": targets });
    let mut answer = session.call("skills.create", body)?;
    let slug = text(&answer["slug"]);
    let file = library::get(&session.app, &slug)?.path.join("SKILL.md");
    answer["file"] = json!(file);
    session.print(&answer, format!("Made {slug}. Now write its steps in {}", file.display()));
    Ok(())
}

#[derive(Args)]
pub struct AddArgs {
    #[arg(required = true)]
    skills: Vec<String>,
    #[command(flatten)]
    place: Where,
    #[command(flatten)]
    how: How,
    /// Only say what would change
    #[arg(long)]
    dry_run: bool,
}

pub fn add(session: &Session, args: &AddArgs) -> Result<()> {
    let skills = find::skills(session, &args.skills)?;
    let targets = find::targets(session, &args.place)?;
    if args.dry_run {
        return add_dry_run(session, &skills, targets, args.how.mode());
    }
    let mode = args.how.mode();
    let body = json!({ "ids": ids(&skills), "targets": targets, "mode": mode });
    let answer = session.call("skills.deploy", body)?;
    session
        .print(&answer, format!("Added {} to {}.", names(&skills), args.place.agents.join(", ")));
    Ok(())
}

fn add_dry_run(
    session: &Session,
    skills: &[Value],
    targets: Vec<Value>,
    mode: Option<&str>,
) -> Result<()> {
    let slugs: Vec<String> =
        skills.iter().filter_map(|skill| Some(skill["slug"].as_str()?.to_string())).collect();
    let outside: Vec<String> = skills
        .iter()
        .filter(|skill| skill["slug"].is_null())
        .map(|skill| text(&skill["path"]))
        .collect();
    let mode: Option<Mode> = serde_json::from_value(json!(mode))?;
    let paths = library::plan_deploy(&session.app, &slugs, &read_targets(targets)?, mode)?;

    let mut text = or_none(path_lines("Would add:", &paths), "");
    if !outside.is_empty() {
        let first = "Would move these to the library first, and then add them:";
        text.push_str(&format!("\n{first}\n  {}", outside.join("\n  ")));
    }
    let answer = json!({ "dry_run": true, "paths": paths, "moves_to_library": outside });
    session.print(&answer, or_none(text.trim().to_string(), "Nothing would change."));
    Ok(())
}

fn read_targets(targets: Vec<Value>) -> Result<Vec<Target>> {
    Ok(serde_json::from_value(Value::Array(targets))?)
}

#[derive(Args)]
pub struct RemoveArgs {
    #[arg(required = true)]
    skills: Vec<String>,
    #[command(flatten)]
    place: Where,
    #[command(flatten)]
    agree: Agree,
    /// Only say what would change
    #[arg(long)]
    dry_run: bool,
}

pub fn remove(session: &Session, args: &RemoveArgs) -> Result<()> {
    let skills = find::skills(session, &args.skills)?;
    let targets = find::targets(session, &args.place)?;
    if args.dry_run {
        let plan = library::plan_take_out(&session.app, &ids(&skills), &read_targets(targets)?)?;
        print_plan(session, &plan);
        return Ok(());
    }
    let confirm = args.agree.confirm();
    let body = json!({ "ids": ids(&skills), "targets": targets, "confirm": confirm });
    let answer = session.call("skills.undeploy", body)?;
    let agents = args.place.agents.join(", ");
    session.print(&answer, format!("Removed {} from {agents}.", names(&skills)));
    Ok(())
}

#[derive(Args)]
pub struct DeleteArgs {
    #[arg(required = true)]
    skills: Vec<String>,
    #[command(flatten)]
    agree: Agree,
    /// Only say what would change
    #[arg(long)]
    dry_run: bool,
}

pub fn delete(session: &Session, args: &DeleteArgs) -> Result<()> {
    let skills = find::skills(session, &args.skills)?;
    if args.dry_run {
        print_plan(session, &library::plan_delete(&session.app, &ids(&skills))?);
        return Ok(());
    }
    let body = json!({ "ids": ids(&skills), "confirm": args.agree.confirm() });
    let answer = session.call("skills.delete", body)?;
    let undo = text(&answer["undo_id"]);
    session.print(
        &answer,
        format!("Deleted {}. To bring back: skill-difference undo {undo}", names(&skills)),
    );
    Ok(())
}

fn print_plan(session: &Session, plan: &Plan) {
    let mut text = or_none(path_lines("Would move to the trash:", &plan.paths), "Nothing to move.");
    if !plan.shared.is_empty() {
        let agents = plan.shared.join(", ");
        text.push_str(&format!("\nThese agents are affected too: {agents}. This needs --shared."));
    }
    if !plan.edited.is_empty() {
        let edited = plan.edited.join("\n  ");
        text.push_str(&format!("\nYou changed files here. This needs --edited.\n  {edited}"));
    }
    let answer = json!({
        "dry_run": true, "paths": plan.paths, "shared": plan.shared, "edited": plan.edited,
    });
    session.print(&answer, text);
}

fn path_lines(title: &str, paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return String::new();
    }
    let paths: Vec<String> = paths.iter().map(|path| format!("  {}", path.display())).collect();
    format!("{title}\n{}", paths.join("\n"))
}

pub fn undo(session: &Session, id: Option<String>) -> Result<()> {
    let trash = session.call("trash.list", json!({}))?;
    // The list starts with the newest.
    let newest = trash.get(0).map(|parked| text(&parked["id"]));
    let id = id.or(newest).ok_or_else(|| Error::not_found("There is nothing to bring back."))?;
    let label = trash.as_array().into_iter().flatten().find(|parked| parked["id"] == id);
    let label = label.map_or(id.clone(), |parked| text(&parked["label"]));
    session.call("trash.restore", json!({ "id": id }))?;
    session.print(&json!({ "id": id }), format!("Brought back {label}."));
    Ok(())
}

pub fn on(session: &Session, name: &str) -> Result<()> {
    let skill = find::skill(session, name)?;
    if skill["off_id"].is_null() {
        return Err(Error::invalid(format!("{} is on already.", text(&skill["name"]))));
    }
    let answer = session.call("skills.switch_on", json!({ "id": skill["off_id"] }))?;
    session.print(&answer, format!("Switched on {}.", text(&skill["name"])));
    Ok(())
}

#[derive(Args)]
pub struct OffArgs {
    skill: String,
    #[command(flatten)]
    agree: Agree,
}

pub fn off(session: &Session, args: &OffArgs) -> Result<()> {
    let skill = find::skill(session, &args.skill)?;
    let body = json!({ "id": skill["id"], "confirm": args.agree.confirm() });
    let answer = session.call("skills.switch_off", body)?;
    session.print(&answer, format!("Switched off {}.", text(&skill["name"])));
    Ok(())
}

pub fn adopt(session: &Session, names: &[String]) -> Result<()> {
    let skills = find::skills(session, names)?;
    let answer = session.call("skills.adopt", json!({ "ids": ids(&skills) }))?;
    session.print(&answer, format!("In the library now: {}", joined(&answer["slugs"])));
    Ok(())
}

pub fn export(session: &Session, name: &str, folder: &Path) -> Result<()> {
    let skill = find::skill(session, name)?;
    // The API does not know in which folder the person is.
    let folder = std::path::absolute(folder).map_err(|error| Error::io(folder, error))?;
    let answer = session.call("skills.export", json!({ "id": skill["id"], "folder": folder }))?;
    session.print(&answer, format!("Copied to {}", text(&answer["path"])));
    Ok(())
}

fn names(skills: &[Value]) -> String {
    skills.iter().map(|skill| text(&skill["name"])).collect::<Vec<_>>().join(", ")
}
