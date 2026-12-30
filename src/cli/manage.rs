//! Commands for everything around the skills: agents, presets, projects, tags,
//! MCP servers, backup, trash and the background job.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clap::{Subcommand, ValueEnum};
use serde_json::{Value, json};
use skill_difference::discover;
use skill_difference::error::{Error, Result};
use skill_difference::library;

use super::find::{self, all_skills, ids};
use super::get::found_skills;
use super::show::{joined, lines, or_none, problem, text};
use super::{Agree, How, Session, Where};

// ---- Insights ----

#[derive(clap::Args)]
pub struct UsageArgs {
    #[arg(long, default_value_t = 30)]
    days: u32,
    /// What to count by
    #[arg(long, value_enum, default_value_t = By::Skill)]
    by: By,
}

#[derive(Clone, Copy, ValueEnum)]
enum By {
    Skill,
    Agent,
    Project,
}

pub fn usage(session: &Session, args: &UsageArgs) -> Result<()> {
    let by = match args.by {
        By::Skill => "skill",
        By::Agent => "agent",
        By::Project => "project",
    };
    let answer = session.call("usage.chart", json!({ "days": args.days, "by": by }))?;
    let mut sums: BTreeMap<String, i64> = BTreeMap::new();
    for point in answer.as_array().into_iter().flatten() {
        *sums.entry(text(&point["key"])).or_default() += point["runs"].as_i64().unwrap_or(0);
    }
    let mut sums: Vec<(String, i64)> = sums.into_iter().collect();
    sums.sort_by_key(|(_, runs)| -runs);
    // The note goes to the error output, so scripts that read the JSON see it too.
    let none = if counts_uses(session)? {
        "No use found in the logs."
    } else {
        eprintln!("{NO_LOGS}");
        "No counts."
    };
    let table: Vec<String> = sums.iter().map(|(key, runs)| format!("{runs:>6}  {key}")).collect();
    session.print(&answer, or_none(table.join("\n"), none));
    Ok(())
}

pub fn use_cases() -> Vec<&'static str> {
    discover::USE_CASES.iter().map(|one| one.id).collect()
}

pub fn trending(session: &Session, use_case: Option<String>) -> Result<()> {
    let answer = match use_case {
        Some(id) => session.call("market.use_case", json!({ "id": id }))?,
        None => session.call("market.trends", json!({}))?,
    };
    let row = |skill: &Value| {
        let installed = if skill["installed_id"].is_null() { "" } else { "  [installed]" };
        let recent = skill["recent"].as_u64().map(|count| format!(", {count} in two weeks"));
        let recent = recent.unwrap_or_default();
        format!("  {}  {} installs{recent}{installed}", text(&skill["from"]), skill["installs"])
    };
    let part = |title: &str, skills: &Value| {
        format!("{title}\n{}", or_none(lines(skills, row), "  None."))
    };
    let mut parts =
        vec![part("Trending", &answer["trending"]), part("Most installed", &answer["popular"])];
    for group in answer["use_cases"].as_array().into_iter().flatten() {
        parts.push(part(&text(&group["id"]), &group["skills"]));
    }
    session.print(&answer, parts.join("\n\n"));
    Ok(())
}

#[derive(Subcommand)]
pub enum FolderAction {
    /// Also look for skills in this folder. Nothing in it is changed
    Add { folder: PathBuf },
    /// Stop looking in a folder. Its files stay
    Remove { folder: String },
    /// Keep your skills in this folder. It must be empty, and all skills move
    Store { folder: PathBuf },
}

pub fn folders(session: &Session, action: Option<FolderAction>) -> Result<()> {
    match action {
        Some(FolderAction::Add { folder }) => {
            let folder = std::path::absolute(&folder).unwrap_or(folder);
            session.call("projects.add", json!({ "path": folder, "kind": "linked" }))?;
        }
        Some(FolderAction::Remove { folder }) => {
            let id = find::project_id(session, &folder)?;
            session.call("projects.remove", json!({ "id": id }))?;
        }
        Some(FolderAction::Store { folder }) => {
            let folder = std::path::absolute(&folder).unwrap_or(folder);
            session.call("settings.save", json!({ "library_path": folder }))?;
        }
        None => {}
    }
    let library = session.call("settings.get", json!({}))?["library_path"].clone();
    let mut look_in = find::items(session.call("projects.list", json!({}))?);
    look_in.retain(|folder| folder["kind"] == "linked");
    let paths: Vec<Value> = look_in.iter().map(|folder| folder["path"].clone()).collect();
    let text = format!(
        "Skills are stored in {}\n\nAlso looking in:\n{}",
        text(&library),
        or_none(
            lines(&json!(paths), |path| format!("  {}", self::text(path))),
            "  No other folder."
        )
    );
    session.print(&json!({ "store": library, "look_in": paths }), text);
    Ok(())
}

#[derive(Clone, Copy, ValueEnum)]
pub enum LogsAction {
    /// Read them from now on
    Allow,
    /// Stop reading them
    Stop,
    /// Delete all counts
    Forget,
}

pub fn logs(session: &Session, action: Option<LogsAction>) -> Result<()> {
    match action {
        Some(LogsAction::Allow) => session.call("settings.save", json!({ "read_logs": true }))?,
        Some(LogsAction::Stop) => session.call("settings.save", json!({ "read_logs": false }))?,
        Some(LogsAction::Forget) => session.call("usage.forget", json!({}))?,
        None => Value::Null,
    };
    let allowed = session.call("settings.get", json!({}))?["read_logs"] == true;
    let text = match (action, allowed) {
        (Some(LogsAction::Forget), _) => "All counts are deleted.",
        (_, true) => "The logs of your agents are read to count uses. No text is saved.",
        (_, false) => NO_LOGS,
    };
    session.print(&json!({ "read_logs": allowed }), text.to_string());
    Ok(())
}

const NO_LOGS: &str = "The logs of your agents are not read, so uses are not counted. \
    Allow it with: skill-difference logs allow";

fn counts_uses(session: &Session) -> Result<bool> {
    Ok(session.call("settings.get", json!({}))?["read_logs"] == true)
}

pub fn unused(session: &Session, days: u32) -> Result<()> {
    let answer = session.call("insights.unused", json!({ "days": days }))?;
    let since = match answer["tracked_since"].as_str() {
        Some(since) => format!("The logs start on {}.", since.get(..10).unwrap_or(since)),
        None if !counts_uses(session)? => NO_LOGS.to_string(),
        None => "There are no logs yet, so nothing is known.".to_string(),
    };
    let unknown = answer["unknown_ids"].as_array().map_or(0, Vec::len);
    if answer["tracked_since"].is_null() {
        // Without logs, "no unused skills" would be wrong.
        session.print(&answer, since);
        return Ok(());
    }
    let list = or_none(named(session, &answer["ids"])?, "No unused skills.");
    session.print(&answer, format!("{list}\n\n{since} Unknown: {unknown} skills."));
    Ok(())
}

pub fn duplicates(session: &Session) -> Result<()> {
    let answer = session.call("insights.duplicates", json!({}))?;
    let paths: BTreeMap<String, String> = all_skills(session)?
        .iter()
        .map(|skill| (text(&skill["id"]), text(&skill["path"])))
        .collect();
    let list = lines(&answer, |group| {
        let kind = if group["kind"] == "identical" { "the same files" } else { "the same name" };
        let line = |id: &Value| {
            let id = text(id);
            format!("  {id}  {}", paths.get(&id).map_or("", String::as_str))
        };
        format!("{} ({kind})\n{}", text(&group["name"]), lines(&group["ids"], line))
    });
    session.print(&answer, or_none(list, "No duplicates."));
    Ok(())
}

/// Ids with the names of the skills.
fn named(session: &Session, ids: &Value) -> Result<String> {
    let skills = all_skills(session)?;
    Ok(lines(ids, |id| {
        let name = skills.iter().find(|skill| skill["id"] == *id).map(|skill| text(&skill["name"]));
        format!("{}  {}", name.unwrap_or_default(), text(id))
    }))
}

pub fn activity(session: &Session, limit: u32) -> Result<()> {
    let answer = session.call("activity.list", json!({ "limit": limit }))?;
    let list = lines(&answer, |one| {
        format!("{}  {}  {}", text(&one["at"]), text(&one["action"]), text(&one["detail"]))
    });
    session.print(&answer, or_none(list, "Nothing happened yet."));
    Ok(())
}

/// Everything that needs attention, in one place.
pub fn doctor(session: &Session) -> Result<()> {
    let list = session.call("skills.list", json!({}))?;
    let mut problems = Vec::new();
    for skill in list["skills"].as_array().into_iter().flatten() {
        let mut add = |kind: &str, path: &Value, message: String| {
            problems.push(json!({
                "kind": kind, "id": skill["id"], "path": path, "message": message,
            }));
        };
        for found in skill["problems"].as_array().into_iter().flatten() {
            add(&text(&found["kind"]), &skill["path"], problem(found));
        }
        for place in skill["locations"].as_array().into_iter().flatten() {
            if place["edited"] == true {
                add("edited_copy", &place["path"], "This copy was changed by hand".to_string());
            }
        }
        if skill["update_status"] == "gone" {
            add("gone", &skill["path"], "The skill is no longer in its source".to_string());
        }
    }
    for folder in list["unreadable_folders"].as_array().into_iter().flatten() {
        let message = format!("Could not read this folder: {}", text(&folder["reason"]));
        problems.push(
            json!({ "kind": "unreadable_folder", "path": folder["path"], "message": message }),
        );
    }
    let backup = session.call("backup.status", json!({}))?;
    if let Some(error) = backup["error"].as_str() {
        problems
            .push(json!({ "kind": "backup", "message": format!("The backup failed: {error}") }));
    }
    for conflict in backup["conflicts"].as_array().into_iter().flatten() {
        let slug = text(&conflict["slug"]);
        let message = format!("{slug} changed on two computers. Use: backup resolve {slug}");
        problems.push(json!({ "kind": "backup_conflict", "message": message }));
    }

    // One line for each folder, because a tool that left can leave hundreds.
    let mut links: BTreeMap<PathBuf, usize> = BTreeMap::new();
    let mut parts = Vec::new();
    for one in &problems {
        let path = text(&one["path"]);
        if one["kind"] == "broken_link" {
            let folder = Path::new(&path).parent().unwrap_or(Path::new("")).to_path_buf();
            *links.entry(folder).or_default() += 1;
        } else {
            parts.push(format!("{}\n    {path}", text(&one["message"])).trim_end().to_string());
        }
    }
    if !links.is_empty() {
        parts.push(format!(
            "{} links lead nowhere. Remove them with: skill-difference clean-links",
            links.values().sum::<usize>()
        ));
        parts.extend(
            links.iter().map(|(folder, count)| format!("{count:>6}  {}", folder.display())),
        );
    }
    session.print(&Value::Array(problems), or_none(parts.join("\n"), "Everything looks fine."));
    Ok(())
}

pub fn clean_links(session: &Session, dry_run: bool) -> Result<()> {
    let paths = library::broken_links(&session.app)?;
    if dry_run {
        let list = lines(&json!(paths), |path| format!("  {}", text(path)));
        let answer = json!({ "dry_run": true, "paths": paths });
        let message = match paths.len() {
            0 => "There are no broken links.".to_string(),
            count => format!("Would remove {count} links that lead nowhere:\n{list}"),
        };
        session.print(&answer, message);
        return Ok(());
    }
    let answer = session.call("skills.remove_broken_links", json!({}))?;
    let message = format!(
        "Removed {} links that led nowhere. Bring them back with: skill-difference undo",
        text(&answer["count"])
    );
    session.print(&answer, message);
    Ok(())
}

// ---- Agents ----

#[derive(Subcommand)]
pub enum AgentAction {
    /// List every agent
    List,
    /// Manage the skills of this agent
    On { agent: String },
    /// Leave this agent alone
    Off { agent: String },
}

pub fn agents(session: &Session, action: Option<AgentAction>) -> Result<()> {
    let (agent, on) = match action {
        None | Some(AgentAction::List) => {
            let answer = session.call("agents.list", json!({}))?;
            let list = lines(&answer, |agent| {
                let state = match (agent["installed"] == true, agent["enabled"] == true) {
                    (_, false) => "off",
                    (true, _) => "installed",
                    _ => "-",
                };
                let name = format!("{} ({})", text(&agent["name"]), text(&agent["id"]));
                format!("{name:<44} {state:<10} {}", text(&agent["skills_dir"]))
            });
            session.print(&answer, list);
            return Ok(());
        }
        Some(AgentAction::On { agent }) => (agent, true),
        Some(AgentAction::Off { agent }) => (agent, false),
    };
    let id = find::agent_id(session, &agent)?;
    let answer = session.call("agents.save", json!({ "id": id, "enabled": on }))?;
    session.print(&answer, format!("{agent} is {} now.", if on { "on" } else { "off" }));
    Ok(())
}

// ---- Presets ----

#[derive(Subcommand)]
pub enum PresetAction {
    /// List every preset
    List,
    /// Make a preset, or replace the skills of one
    Save {
        name: String,
        #[arg(required = true)]
        skills: Vec<String>,
    },
    /// Forget a preset. Its skills stay
    Delete { preset: String },
    /// Add all its skills to agents
    Add {
        preset: String,
        #[command(flatten)]
        place: Where,
        #[command(flatten)]
        how: How,
    },
    /// Take all its skills out of agents
    Remove {
        preset: String,
        #[command(flatten)]
        place: Where,
        #[command(flatten)]
        agree: Agree,
    },
}

pub fn presets(session: &Session, action: Option<PresetAction>) -> Result<()> {
    let (answer, message) = match action {
        None | Some(PresetAction::List) => {
            let answer = session.call("presets.list", json!({}))?;
            let list = lines(&answer, |preset| {
                format!("{}: {}", text(&preset["name"]), joined(&preset["slugs"]))
            });
            (answer, or_none(list, "No presets."))
        }
        Some(PresetAction::Save { name, skills }) => {
            (save_preset(session, &name, &skills)?, format!("Saved {name}."))
        }
        Some(PresetAction::Delete { preset }) => {
            let id = find::preset_id(session, &preset)?;
            let answer = session.call("presets.delete", json!({ "id": id }))?;
            (answer, format!("Deleted {preset}. Its skills are still there."))
        }
        Some(PresetAction::Add { preset, place, how }) => {
            let id = find::preset_id(session, &preset)?;
            let targets = find::targets(session, &place)?;
            let body = json!({ "id": id, "targets": targets, "mode": how.mode() });
            (session.call("presets.add_to", body)?, format!("Added the skills of {preset}."))
        }
        Some(PresetAction::Remove { preset, place, agree }) => {
            let id = find::preset_id(session, &preset)?;
            let targets = find::targets(session, &place)?;
            let body = json!({ "id": id, "targets": targets, "confirm": agree.confirm() });
            let answer = session.call("presets.remove_from", body)?;
            (answer, format!("Removed the skills of {preset}."))
        }
    };
    session.print(&answer, message);
    Ok(())
}

fn save_preset(session: &Session, name: &str, skills: &[String]) -> Result<Value> {
    let skills = find::skills(session, skills)?;
    let mut slugs = Vec::new();
    for skill in &skills {
        let slug = skill["slug"].as_str().ok_or_else(|| {
            let name = text(&skill["name"]);
            Error::invalid(format!(
                "Presets hold library skills. First: skill-difference adopt {name}"
            ))
        })?;
        slugs.push(slug.to_string());
    }
    let mut body = json!({ "name": name, "slugs": slugs });
    if let Ok(id) = find::preset_id(session, name) {
        body["id"] = json!(id);
    }
    session.call("presets.save", body)
}

// ---- Projects ----

#[derive(Subcommand)]
pub enum ProjectAction {
    /// List every project with its skills
    List,
    /// Remember a project folder
    Add {
        folder: PathBuf,
        #[arg(long)]
        name: Option<String>,
        /// The folder directly holds skills
        #[arg(long)]
        linked: bool,
    },
    /// Look for projects inside a folder
    Find { folder: PathBuf },
    /// Suggest skills that fit what a project is made with
    Ideas { project: String },
    /// Forget a project. Its files stay
    Remove { project: String },
    /// Copy a project's skill into the library
    Pull {
        project: String,
        skill: String,
        #[command(flatten)]
        agree: Agree,
    },
    /// Copy the library's skill into the project
    Push {
        project: String,
        skill: String,
        #[command(flatten)]
        agree: Agree,
    },
}

pub fn projects(session: &Session, action: Option<ProjectAction>) -> Result<()> {
    let (answer, message) = match action {
        None | Some(ProjectAction::List) => {
            let answer = session.call("projects.list", json!({}))?;
            let list = lines(&answer, |project| {
                let skill = |skill: &Value| {
                    let status = text(&skill["status"]).replace('_', " ");
                    format!("\n  {}: {status}", text(&skill["name"]))
                };
                let skills: String =
                    project["skills"].as_array().into_iter().flatten().map(skill).collect();
                format!("{}  {}{skills}", text(&project["name"]), text(&project["path"]))
            });
            (answer, or_none(list, "No projects."))
        }
        Some(ProjectAction::Add { folder, name, linked }) => {
            let kind = if linked { "linked" } else { "project" };
            let body = json!({ "path": full_path(&folder)?, "kind": kind, "name": name });
            (session.call("projects.add", body)?, format!("Added {}.", folder.display()))
        }
        Some(ProjectAction::Find { folder }) => {
            let answer = session.call("projects.find", json!({ "folder": full_path(&folder)? }))?;
            let list = lines(&answer["paths"], text);
            (answer, or_none(list, "No new projects there."))
        }
        Some(ProjectAction::Ideas { project }) => {
            let id = find::project_id(session, &project)?;
            let answer = session.call("projects.ideas", json!({ "id": id }))?;
            let uses = lines(&answer["uses"], |one| {
                format!("  {} ({})", text(&one["name"]), text(&one["file"]))
            });
            let list = if uses.is_empty() {
                "Found no file that says what this project is made with.".to_string()
            } else {
                format!("This project uses:\n{uses}\n\n{}", found_skills(&answer))
            };
            (answer, list)
        }
        Some(ProjectAction::Remove { project }) => {
            let id = find::project_id(session, &project)?;
            let answer = session.call("projects.remove", json!({ "id": id }))?;
            (answer, format!("Forgot {project}. Its files are still there."))
        }
        Some(ProjectAction::Pull { project, skill, agree }) => {
            let answer = sync(session, "projects.pull", &project, &skill, &agree)?;
            (answer, format!("Copied {skill} to the library."))
        }
        Some(ProjectAction::Push { project, skill, agree }) => {
            let answer = sync(session, "projects.push", &project, &skill, &agree)?;
            (answer, format!("Copied {skill} to the project."))
        }
    };
    session.print(&answer, message);
    Ok(())
}

fn sync(
    session: &Session,
    action: &str,
    project: &str,
    skill: &str,
    agree: &Agree,
) -> Result<Value> {
    let id = find::project_id(session, project)?;
    let projects = session.call("projects.list", json!({}))?;
    let project = projects.as_array().into_iter().flatten().find(|one| one["id"] == id);
    let skills = project.and_then(|one| one["skills"].as_array()).cloned().unwrap_or_default();
    let skill = find::pick(&skills, skill, &["name", "slug", "path"], "skill in this project")?;
    session.call(action, json!({ "id": id, "path": skill["path"], "confirm": agree.confirm() }))
}

fn full_path(folder: &Path) -> Result<PathBuf> {
    // `~` is for the library to understand.
    if folder.starts_with("~") {
        return Ok(folder.to_path_buf());
    }
    std::path::absolute(folder).map_err(|error| Error::io(folder, error))
}

// ---- Tags ----

#[derive(Subcommand)]
pub enum TagAction {
    /// List every tag
    List,
    /// Give a tag to skills
    Add {
        tag: String,
        #[arg(required = true)]
        skills: Vec<String>,
    },
    /// Take a tag off skills
    Remove {
        tag: String,
        #[arg(required = true)]
        skills: Vec<String>,
    },
    /// Give a tag another name
    Rename { tag: String, to: String },
    /// Take a tag off every skill
    Delete { tag: String },
}

pub fn tags(session: &Session, action: Option<TagAction>) -> Result<()> {
    let (answer, message) = match action {
        None | Some(TagAction::List) => {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for skill in all_skills(session)? {
                for tag in skill["tags"].as_array().into_iter().flatten() {
                    *counts.entry(text(tag)).or_default() += 1;
                }
            }
            let list: Vec<String> =
                counts.iter().map(|(tag, count)| format!("{tag}: {count} skills")).collect();
            (json!(counts), or_none(list.join("\n"), "No tags."))
        }
        Some(TagAction::Add { tag, skills }) => {
            let ids = ids(&find::skills(session, &skills)?);
            let answer = session.call("skills.label", json!({ "ids": ids, "add_tags": [tag] }))?;
            (answer, format!("Added the tag {tag}."))
        }
        Some(TagAction::Remove { tag, skills }) => {
            let ids = ids(&find::skills(session, &skills)?);
            let body = json!({ "ids": ids, "remove_tags": [tag] });
            (session.call("skills.label", body)?, format!("Removed the tag {tag}."))
        }
        Some(TagAction::Rename { tag, to }) => {
            let answer = session.call("tags.rename", json!({ "tag": tag, "to": to }))?;
            (answer, format!("{tag} is called {to} now."))
        }
        Some(TagAction::Delete { tag }) => {
            let answer = session.call("tags.delete", json!({ "tag": tag }))?;
            (answer, format!("Deleted the tag {tag}. Its skills are still there."))
        }
    };
    session.print(&answer, message);
    Ok(())
}

// ---- MCP servers ----

#[derive(Subcommand)]
pub enum McpAction {
    /// List the servers of every agent
    List,
    /// Add a server, or replace one of the same name
    Add {
        name: String,
        #[arg(long, short)]
        agent: String,
        /// The address of a server on the web
        #[arg(long, conflicts_with = "command", required_unless_present = "command")]
        url: Option<String>,
        /// NAME=VALUE for the command. Repeat it for more
        #[arg(long)]
        env: Vec<String>,
        /// NAME: VALUE for the address. Repeat it for more
        #[arg(long)]
        header: Vec<String>,
        /// The command to run, after `--`
        #[arg(last = true)]
        command: Vec<String>,
    },
    /// Remove a server
    Remove {
        name: String,
        #[arg(long, short)]
        agent: String,
    },
    /// Bring a removed server back
    Undo { id: String },
    /// Switch a server on
    On {
        name: String,
        #[arg(long, short)]
        agent: String,
    },
    /// Switch a server off and keep its settings
    Off {
        name: String,
        #[arg(long, short)]
        agent: String,
    },
}

pub fn mcp(session: &Session, action: Option<McpAction>) -> Result<()> {
    let (answer, message) = match action {
        None | Some(McpAction::List) => {
            let answer = session.call("mcp.list", json!({}))?;
            let list = lines(&answer, mcp_agent);
            (answer, or_none(list, "No agent with MCP servers is installed."))
        }
        Some(McpAction::Add { name, agent, url, env, header, command }) => {
            let transport = if url.is_some() { "http" } else { "stdio" };
            let server = json!({
                "name": name, "on": true, "transport": transport, "url": url,
                "command": command.first(), "args": command.get(1..).unwrap_or_default(),
                "env": pairs(&env, '=')?, "headers": pairs(&header, ':')?,
            });
            let id = find::agent_id(session, &agent)?;
            let body = json!({ "agent_id": id, "name": name, "server": server });
            (session.call("mcp.save", body)?, format!("Saved {name} for {agent}."))
        }
        Some(McpAction::Remove { name, agent }) => {
            let body = json!({ "agent_id": find::agent_id(session, &agent)?, "name": name });
            let answer = session.call("mcp.remove", body)?;
            let undo = text(&answer["undo_id"]);
            let message =
                format!("Removed {name}. To bring back: skill-difference mcp undo {undo}");
            (answer, message)
        }
        Some(McpAction::Undo { id }) => {
            (session.call("mcp.undo", json!({ "undo_id": id }))?, "Brought it back.".to_string())
        }
        Some(McpAction::On { name, agent }) => switch_mcp(session, &name, &agent, true)?,
        Some(McpAction::Off { name, agent }) => switch_mcp(session, &name, &agent, false)?,
    };
    session.print(&answer, message);
    Ok(())
}

fn mcp_agent(agent: &Value) -> String {
    let mut line = format!("{}  {}", text(&agent["agent_id"]), text(&agent["file"]));
    if let Some(error) = agent["error"].as_str() {
        line.push_str(&format!("\n  ! {error}"));
    }
    for server in agent["servers"].as_array().into_iter().flatten() {
        let state = if server["on"] == true { "on" } else { "off" };
        let how = if server["transport"] == "http" { &server["url"] } else { &server["command"] };
        line.push_str(&format!("\n  {} ({state}): {}", text(&server["name"]), text(how)));
    }
    line
}

fn switch_mcp(session: &Session, name: &str, agent: &str, on: bool) -> Result<(Value, String)> {
    let id = find::agent_id(session, agent)?;
    let answer = session.call("mcp.switch", json!({ "agent_id": id, "name": name, "on": on }))?;
    Ok((answer, format!("{name} is {} for {agent}.", if on { "on" } else { "off" })))
}

/// `NAME=VALUE` texts as a JSON object. The error does not repeat the text,
/// because it can hold a secret.
fn pairs(texts: &[String], between: char) -> Result<BTreeMap<String, String>> {
    let pair = |text: &String| {
        let (name, value) = text.split_once(between)?;
        Some((name.trim().to_string(), value.trim().to_string()))
    };
    texts
        .iter()
        .map(|text| {
            pair(text).ok_or_else(|| Error::invalid(format!("Write it as NAME{between}VALUE.")))
        })
        .collect()
}

// ---- Backup ----

#[derive(Subcommand)]
pub enum BackupAction {
    /// Show the state of the backup
    Status,
    /// Choose the Git repository
    Connect {
        url: String,
        #[arg(long)]
        branch: Option<String>,
        /// Go on although everybody can read the repository
        #[arg(long)]
        public: bool,
    },
    /// Forget the repository
    Disconnect,
    /// Send and get changes now
    Run,
    /// Back up a skill although something in it looks like a password
    Allow { slug: String },
    /// Decide about a skill that changed on two computers
    Resolve {
        slug: String,
        #[arg(long, value_enum)]
        keep: Keep,
    },
    /// List earlier states
    History,
    /// Go back to an earlier state
    Restore { id: String },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Keep {
    Mine,
    Theirs,
    Both,
}

pub fn backup(session: &Session, action: Option<BackupAction>) -> Result<()> {
    let (answer, message) = match action {
        None | Some(BackupAction::Status) => {
            let answer = session.call("backup.status", json!({}))?;
            let message = backup_state(&answer);
            (answer, message)
        }
        Some(BackupAction::Connect { url, branch, public }) => {
            let body = json!({ "url": url, "branch": branch, "allow_public": public });
            (session.call("backup.connect", body)?, "Connected.".to_string())
        }
        Some(BackupAction::Disconnect) => {
            (session.call("backup.disconnect", json!({}))?, "Disconnected.".to_string())
        }
        Some(BackupAction::Run) => {
            let answer = session.call("backup.run", json!({}))?;
            let message = backup_report(&answer);
            (answer, message)
        }
        Some(BackupAction::Allow { slug }) => {
            let answer = session.call("backup.allow", json!({ "slug": slug }))?;
            (answer, format!("The next backup includes {slug}."))
        }
        Some(BackupAction::Resolve { slug, keep }) => {
            let keep = match keep {
                Keep::Mine => "mine",
                Keep::Theirs => "theirs",
                Keep::Both => "both",
            };
            let answer = session.call("backup.resolve", json!({ "slug": slug, "keep": keep }))?;
            (answer, format!("Decided about {slug}."))
        }
        Some(BackupAction::History) => {
            let answer = session.call("backup.history", json!({}))?;
            let list = lines(&answer, |one| {
                let (id, at) = (text(&one["id"]), text(&one["at"]));
                format!("{id}  {at}  {}: {}", text(&one["device"]), text(&one["message"]))
            });
            (answer, or_none(list, "No backups yet."))
        }
        Some(BackupAction::Restore { id }) => {
            (session.call("backup.restore", json!({ "id": id }))?, "Restored.".to_string())
        }
    };
    session.print(&answer, message);
    Ok(())
}

fn backup_state(status: &Value) -> String {
    if status["connected"] != true {
        return "Not connected. Use: skill-difference backup connect ADDRESS".to_string();
    }
    let mut state = format!(
        "{} ({})\nLast backup: {}\nWaiting: {} skills",
        text(&status["url"]),
        text(&status["branch"]),
        or_none(text(&status["last_at"]), "never"),
        text(&status["pending"]),
    );
    if let Some(error) = status["error"].as_str() {
        state.push_str(&format!("\n! {error}"));
    }
    for conflict in status["conflicts"].as_array().into_iter().flatten() {
        state.push_str(&format!("\n! {} changed on two computers", text(&conflict["slug"])));
    }
    for held in status["held"].as_array().into_iter().flatten() {
        let (slug, reason) = (text(&held["slug"]), text(&held["reason"]));
        state.push_str(&format!("\n! {slug} waits. {reason}. If it is fine: backup allow {slug}"));
    }
    state
}

fn backup_report(report: &Value) -> String {
    let mut lines = Vec::new();
    for (field, title) in
        [("pushed", "Sent"), ("pulled", "Received"), ("conflicts", "Changed on two computers")]
    {
        let slugs = joined(&report[field]);
        if !slugs.is_empty() {
            lines.push(format!("{title}: {slugs}"));
        }
    }
    for skipped in report["skipped"].as_array().into_iter().flatten() {
        lines.push(format!("Skipped {}: {}", text(&skipped["slug"]), text(&skipped["reason"])));
    }
    or_none(lines.join("\n"), "Everything was backed up already.")
}

// ---- Trash and background job ----

#[derive(Subcommand)]
pub enum TrashAction {
    /// List what was deleted
    List,
    /// Bring something back
    Restore { id: String },
    /// Delete something forever. This cannot be undone
    Delete { id: String },
}

pub fn trash(session: &Session, action: Option<TrashAction>) -> Result<()> {
    let (answer, message) = match action {
        None | Some(TrashAction::List) => {
            let answer = session.call("trash.list", json!({}))?;
            let list = lines(&answer, |one| {
                format!("{}  {}  {}", text(&one["id"]), text(&one["at"]), text(&one["label"]))
            });
            (answer, or_none(list, "The trash is empty."))
        }
        Some(TrashAction::Restore { id }) => {
            (session.call("trash.restore", json!({ "id": id }))?, "Brought it back.".to_string())
        }
        Some(TrashAction::Delete { id }) => {
            let answer = session.call("trash.delete_forever", json!({ "id": id }))?;
            (answer, "Deleted forever.".to_string())
        }
    };
    session.print(&answer, message);
    Ok(())
}

#[derive(Clone, Copy, ValueEnum)]
pub enum ServiceAction {
    On,
    Off,
    Status,
}

pub fn service(session: &Session, action: ServiceAction) -> Result<()> {
    let answer = match action {
        ServiceAction::Status => session.call("service.status", json!({}))?,
        ServiceAction::On => session.call("service.set", json!({ "on": true }))?,
        ServiceAction::Off => session.call("service.set", json!({ "on": false }))?,
    };
    let message = match (answer["supported"] == true, answer["on"] == true) {
        (false, _) => "This system has no scheduler that Skill Difference can use.",
        (_, true) => "The background job is on.",
        (_, false) => "The background job is off.",
    };
    session.print(&answer, message.to_string());
    Ok(())
}

#[derive(Subcommand)]
pub enum AgentSkillAction {
    /// Put it in the library and add it to agents
    Install {
        #[command(flatten)]
        place: Where,
    },
}

pub fn agent_skill(session: &Session, action: AgentSkillAction) -> Result<()> {
    let AgentSkillAction::Install { place } = action;
    let targets = find::targets(session, &place)?;
    let answer = session.call("agent_skill.install", json!({ "targets": targets }))?;
    let agents = place.agents.join(", ");
    session.print(&answer, format!("{agents} can manage your skills now."));
    Ok(())
}
