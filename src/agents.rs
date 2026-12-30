//! The list of supported agents and the folders they read.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Deserializer, Serialize};

use crate::app::App;
use crate::error::{Error, Result};
use crate::organize::{clean_name, new_order};
use crate::usage::{self, Quality};
use crate::{files, mcp};

/// `include_str!` copies the file into the program while it compiles, so the
/// finished program does not need `agents.json` next to it.
const AGENTS_JSON: &str = include_str!("../data/agents.json");

/// The longest name a person can give an agent.
const MAX_NAME: usize = 80;

/// One AI tool. Paths are relative to the home folder, except `project_dir`,
/// which is relative to a project. A `skills_dir` the person chose may also be
/// a full path or start with `~`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub name: String,
    /// The agent's own skills folder.
    pub skills_dir: String,
    /// `None` when the agent has no known project folder.
    pub project_dir: Option<String>,
    /// The agent counts as installed when any of these exist.
    pub detect: Vec<String>,
    /// Other folders the agent also reads, such as `.agents/skills`.
    #[serde(default)]
    pub also_reads: Vec<String>,
    /// The agent sorts skills into folders inside folders.
    #[serde(default)]
    pub nested: bool,
    /// The person chose the skills folder. They clearly use the agent, so it
    /// counts as installed wherever its own files are.
    #[serde(default)]
    pub chosen_folder: bool,
}

impl Agent {
    pub fn is_installed(&self, home: &Path) -> bool {
        self.chosen_folder
            || self
                .detect
                .iter()
                .flat_map(|relative| candidates(home, relative))
                .any(|path| path.exists() && !self.is_leftover(home, &path))
    }

    /// Other tools make a skills folder for agents nobody installed. So a folder
    /// that holds nothing but an empty skills folder, or one full of broken
    /// links, says nothing about the agent.
    fn is_leftover(&self, home: &Path, folder: &Path) -> bool {
        let skills = candidates(home, &self.skills_dir);
        let mut folder = folder.to_path_buf();
        loop {
            let Ok(entries) = files::entries(&folder) else { return false };
            let [only] = entries.as_slice() else { return false };
            if skills.contains(only) {
                return !files::entries(only)
                    .unwrap_or_default()
                    .iter()
                    // `is_dir` follows links, so a broken one does not count.
                    .any(|entry| entry.is_dir());
            }
            if !skills.iter().any(|skills| skills.starts_with(only)) {
                return false;
            }
            folder = only.clone();
        }
    }

    /// Every folder this agent may read skills from, whether it exists or not.
    pub fn skill_roots(&self, home: &Path) -> Vec<PathBuf> {
        std::iter::once(&self.skills_dir)
            .chain(&self.also_reads)
            .flat_map(|relative| candidates(home, relative))
            .collect()
    }
}

/// The built-in agents.
pub fn built_in() -> Vec<Agent> {
    serde_json::from_str(AGENTS_JSON).expect("data/agents.json is checked by the tests")
}

/// The agents to use now: built-in ones with the person's changes applied, plus
/// custom ones, in the person's order. Disabled agents are left out.
pub fn active(app: &App) -> Result<Vec<Agent>> {
    let known = all(app)?;
    Ok(known.into_iter().filter(|known| known.settings.enabled).map(|known| known.agent).collect())
}

/// What the page shows about one agent.
#[derive(Debug, Clone, Serialize)]
pub struct AgentRow {
    pub id: String,
    pub name: String,
    pub skills_dir: String,
    pub project_dir: Option<String>,
    pub also_reads: Vec<String>,
    pub installed: bool,
    pub enabled: bool,
    pub custom: bool,
    pub icon: Option<String>,
    /// The built-in folder, to show next to a changed one.
    pub default_skills_dir: Option<String>,
    /// How well we can count what this agent uses.
    pub usage: Quality,
    /// We can show and change its MCP servers.
    pub mcp: bool,
}

/// Every agent, including disabled ones, in the person's order.
pub fn rows(app: &App) -> Result<Vec<AgentRow>> {
    let rows = all(app)?.into_iter().map(|known| AgentRow {
        installed: known.agent.is_installed(&app.home),
        usage: usage::quality(&known.agent.id),
        mcp: mcp::is_supported(&known.agent.id),
        id: known.agent.id,
        name: known.agent.name,
        skills_dir: known.agent.skills_dir,
        project_dir: known.agent.project_dir,
        also_reads: known.agent.also_reads,
        enabled: known.settings.enabled,
        custom: known.default_skills_dir.is_none(),
        icon: known.settings.icon,
        default_skills_dir: known.default_skills_dir,
    });
    Ok(rows.collect())
}

/// A change to one agent. An unknown `id` adds a custom agent.
///
/// The double `Option` keeps three cases apart: a missing field (`None`) keeps
/// the old value, `null` (`Some(None)`) resets it, and a value sets it.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct AgentChange {
    pub id: String,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    pub skills_dir: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub project_dir: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub custom_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    pub icon: Option<Option<String>>,
}

/// Serde calls this only when the field is there, so `null` becomes
/// `Some(None)`. Without it, `null` and a missing field look the same.
pub(crate) fn present<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Option<String>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

/// Changes a built-in agent, or adds or changes a custom one.
pub fn save(app: &App, change: AgentChange) -> Result<()> {
    // Deploying takes the same lock, so no skill can be put in the old folder
    // between the check and the change.
    let _lock = app.write_lock()?;
    let id = change.id.clone();
    let before = all(app)?.into_iter().find(|known| known.agent.id == id);
    let default = built_in().into_iter().find(|agent| agent.id == id);

    if before.is_none() && files::slug(&id).as_deref() != Some(id.as_str()) {
        return Err(Error::invalid(
            "An agent id can only have small letters, digits, dots, dashes and underscores.",
        ));
    }
    if default.is_some() && matches!(change.custom_name, Some(Some(_))) {
        return Err(Error::conflict(format!(
            "{id} is a built-in agent, so it cannot be renamed or added again. Use another id."
        )));
    }

    let old = before.as_ref().map(|known| known.settings.clone()).unwrap_or_default();
    let settings = changed(app, old, change)?;
    let after = match default {
        Some(agent) => with_settings(agent, &settings),
        None => custom_agent(&id, &settings)
            .ok_or_else(|| Error::invalid("An agent you add needs a name and a skills folder."))?,
    };
    if let Some(before) = before {
        refuse_moving_deployed(app, &before.agent, &after)?;
    }
    write_settings(app, &id, &settings)
}

/// Forgets a custom agent. Its folder and files stay.
pub fn delete(app: &App, id: &str) -> Result<()> {
    let _lock = app.write_lock()?;
    let known = all(app)?
        .into_iter()
        .find(|known| known.agent.id == id)
        .ok_or_else(|| Error::not_found(format!("There is no agent called {id}.")))?;
    if known.default_skills_dir.is_some() {
        return Err(Error::invalid(format!(
            "{} is built in. You can turn it off, but not delete it.",
            known.agent.name
        )));
    }
    let mut slugs = deployed(app, id, false)?;
    slugs.extend(deployed(app, id, true)?);
    refuse_deployed(&known.agent.name, slugs)?;
    app.db().execute("DELETE FROM agent_settings WHERE agent_id = ?1", [id])?;
    Ok(())
}

/// Puts agents in this order. Agents that are not named follow after them.
pub fn order(app: &App, ids: &[String]) -> Result<()> {
    let current: Vec<String> = all(app)?.into_iter().map(|known| known.agent.id).collect();
    let ids = new_order(&current, ids)?;
    let mut db = app.db();
    let change = db.transaction()?;
    for (position, id) in (0_i64..).zip(&ids) {
        change.execute(
            "INSERT INTO agent_settings (agent_id, position) VALUES (?1, ?2)
             ON CONFLICT (agent_id) DO UPDATE SET position = excluded.position",
            params![id, position],
        )?;
    }
    change.commit()?;
    Ok(())
}

/// One row of the `agent_settings` table.
#[derive(Debug, Clone)]
struct Settings {
    enabled: bool,
    position: Option<i64>,
    skills_dir: Option<String>,
    project_dir: Option<String>,
    custom_name: Option<String>,
    icon: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            position: None,
            skills_dir: None,
            project_dir: None,
            custom_name: None,
            icon: None,
        }
    }
}

/// An agent with the person's changes already applied.
struct Known {
    agent: Agent,
    settings: Settings,
    /// `None` for custom agents.
    default_skills_dir: Option<String>,
}

/// Built-in and custom agents, also disabled ones, in the person's order.
fn all(app: &App) -> Result<Vec<Known>> {
    let mut saved = read_settings(app)?;
    let mut known = Vec::new();
    for agent in built_in() {
        let settings = saved.remove(&agent.id).unwrap_or_default();
        let default_skills_dir = Some(agent.skills_dir.clone());
        known.push(Known { agent: with_settings(agent, &settings), settings, default_skills_dir });
    }
    // What is left belongs to custom agents.
    for (id, settings) in saved {
        if let Some(agent) = custom_agent(&id, &settings) {
            known.push(Known { agent, settings, default_skills_dir: None });
        }
    }
    // Agents without a position come last. The sort keeps their usual order.
    known.sort_by_key(|known| known.settings.position.unwrap_or(i64::MAX));
    Ok(known)
}

fn with_settings(mut agent: Agent, settings: &Settings) -> Agent {
    if let Some(folder) = &settings.skills_dir {
        agent.skills_dir = folder.clone();
        agent.chosen_folder = true;
    }
    if let Some(folder) = &settings.project_dir {
        agent.project_dir = Some(folder.clone());
    }
    agent
}

/// `None` when the row is not a complete custom agent.
fn custom_agent(id: &str, settings: &Settings) -> Option<Agent> {
    Some(Agent {
        id: id.to_string(),
        name: settings.custom_name.clone()?,
        skills_dir: settings.skills_dir.clone()?,
        project_dir: settings.project_dir.clone(),
        detect: Vec::new(),
        also_reads: Vec::new(),
        nested: false,
        chosen_folder: true,
    })
}

fn read_settings(app: &App) -> Result<BTreeMap<String, Settings>> {
    let db = app.db();
    let mut query = db.prepare(
        "SELECT agent_id, enabled, position, skills_dir, project_dir, custom_name, icon
         FROM agent_settings",
    )?;
    let rows = query.query_map([], |row| {
        let settings = Settings {
            enabled: row.get(1)?,
            position: row.get(2)?,
            skills_dir: row.get(3)?,
            project_dir: row.get(4)?,
            custom_name: row.get(5)?,
            icon: row.get(6)?,
        };
        Ok((row.get(0)?, settings))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn write_settings(app: &App, id: &str, settings: &Settings) -> Result<()> {
    app.db().execute(
        "INSERT OR REPLACE INTO agent_settings
         (agent_id, enabled, position, skills_dir, project_dir, custom_name, icon)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            id,
            settings.enabled,
            settings.position,
            settings.skills_dir,
            settings.project_dir,
            settings.custom_name,
            settings.icon
        ],
    )?;
    Ok(())
}

/// The old settings with the change applied, after checking every new value.
fn changed(app: &App, old: Settings, change: AgentChange) -> Result<Settings> {
    let mut new = old;
    if let Some(enabled) = change.enabled {
        new.enabled = enabled;
    }
    if let Some(folder) = change.skills_dir {
        new.skills_dir = folder.map(|folder| clean_skills_dir(app, &folder)).transpose()?;
    }
    if let Some(folder) = change.project_dir {
        new.project_dir = folder.map(|folder| clean_project_dir(&folder)).transpose()?;
    }
    if let Some(name) = change.custom_name {
        new.custom_name = name.map(|name| clean_name(&name, MAX_NAME)).transpose()?;
    }
    if let Some(icon) = change.icon {
        new.icon = icon.filter(|icon| !icon.trim().is_empty());
    }
    Ok(new)
}

/// Checks a skills folder the person typed. Skills are added to and removed
/// from it, so places that hold other things are refused.
fn clean_skills_dir(app: &App, typed: &str) -> Result<String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Err(Error::invalid("Choose a skills folder. It cannot be empty."));
    }
    if typed.split(['/', '\\']).any(|part| part == "..") {
        return Err(Error::invalid("Write the skills folder without \"..\"."));
    }
    let full = expand(&app.home, typed);
    let real = real_path(&full);
    // Also true for home itself and for the top of the disk.
    if app.home.starts_with(&real) {
        return Err(Error::invalid(
            "The skills folder cannot be your home folder or a folder around it.",
        ));
    }
    if is_ours(app, &real)? {
        return Err(Error::invalid("That folder belongs to Skill Difference. Choose another one."));
    }
    if full.exists() && !full.is_dir() {
        return Err(Error::invalid(format!("{} is a file, not a folder.", full.display())));
    }
    // `.config/…` without `~` would get the special rule for built-in agents.
    let is_plain = !typed.starts_with('~') && !Path::new(typed).has_root();
    Ok(if is_plain && full.starts_with(&app.home) { format!("~/{typed}") } else { typed.into() })
}

fn clean_project_dir(typed: &str) -> Result<String> {
    let typed = typed.trim();
    let mut parts = Vec::new();
    // Splitting on both signs refuses the same text on every system.
    for part in typed.split(['/', '\\']).filter(|part| !part.is_empty() && *part != ".") {
        // On Windows, `C:` is a drive and not a normal name.
        let is_name =
            Path::new(part).components().all(|piece| matches!(piece, Component::Normal(_)));
        if !is_name {
            return Err(Error::invalid("The project folder must stay inside the project."));
        }
        parts.push(part);
    }
    if parts.is_empty() || typed.starts_with(['/', '\\', '~']) {
        return Err(Error::invalid(
            "The project folder must be a folder inside the project, such as .claude/skills.",
        ));
    }
    Ok(parts.join("/"))
}

/// Skills already in the old folder would be forgotten there, so the person has
/// to take them out first.
fn refuse_moving_deployed(app: &App, before: &Agent, after: &Agent) -> Result<()> {
    let old_folder = real_path(&expand(&app.home, &before.skills_dir));
    let new_folder = real_path(&expand(&app.home, &after.skills_dir));
    let mut slugs = Vec::new();
    if old_folder != new_folder {
        slugs.extend(deployed(app, &before.id, false)?);
    }
    if before.project_dir != after.project_dir {
        slugs.extend(deployed(app, &before.id, true)?);
    }
    refuse_deployed(&before.name, slugs)
}

fn refuse_deployed(agent: &str, mut slugs: Vec<String>) -> Result<()> {
    slugs.sort();
    slugs.dedup();
    if slugs.is_empty() {
        return Ok(());
    }
    Err(Error::conflict(format!("{agent} still has these skills. Remove them from it first."))
        .with_details(slugs))
}

/// Library skills in this agent's global folder, or in its project folders.
/// Projects that are not in the list any more do not count: nobody could take
/// the skills out there.
fn deployed(app: &App, id: &str, in_projects: bool) -> Result<Vec<String>> {
    let db = app.db();
    let mut query = db.prepare(
        "SELECT DISTINCT slug FROM deployments
         WHERE agent_id = ?1 AND (project_id <> '') = ?2
           AND (project_id = '' OR project_id IN (SELECT id FROM projects))",
    )?;
    let slugs = query.query_map(params![id, in_projects], |row| row.get(0))?;
    Ok(slugs.collect::<rusqlite::Result<_>>()?)
}

/// True for our data folder, the library, and everything inside them.
pub(crate) fn is_ours(app: &App, real: &Path) -> Result<bool> {
    let library = real_path(&app.library()?);
    Ok(real.starts_with(&app.data) || real.starts_with(library))
}

/// Follows links like `fs::canonicalize`, but also works when the last folders
/// do not exist yet.
pub(crate) fn real_path(path: &Path) -> PathBuf {
    if let Ok(real) = files::canonicalize(path) {
        return real;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => real_path(parent).join(name),
        _ => path.to_path_buf(),
    }
}

/// Turns `~`, `~/folder`, a path relative to home, or a full path into a full
/// path. `join` already keeps full paths as they are.
pub(crate) fn expand(home: &Path, path: &str) -> PathBuf {
    if path == "~" {
        return home.to_path_buf();
    }
    let inside_home = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\"));
    files::join(home, inside_home.unwrap_or(path))
}

/// Turns a path into the real places to look.
///
/// Tools that keep settings in `~/.config` on Linux often use a different
/// folder on macOS and Windows, so both are possible there. This is only for
/// built-in paths: a folder the person chose is exactly the one they mean.
fn candidates(home: &Path, path: &str) -> Vec<PathBuf> {
    let mut paths = vec![expand(home, path)];
    if let Some(rest) = path.strip_prefix(".config/") {
        if cfg!(target_os = "macos") {
            paths.push(files::join(&home.join("Library/Application Support"), rest));
        } else if cfg!(windows) {
            paths.push(files::join(&home.join("AppData/Roaming"), rest));
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn has_59_agents_with_unique_ids() {
        let agents = built_in();
        let ids: HashSet<_> = agents.iter().map(|agent| &agent.id).collect();
        assert_eq!(agents.len(), 59);
        assert_eq!(ids.len(), 59);
    }

    #[test]
    fn every_path_stays_inside_its_base_folder() {
        for agent in built_in() {
            let paths = [&agent.skills_dir]
                .into_iter()
                .chain(&agent.project_dir)
                .chain(&agent.detect)
                .chain(&agent.also_reads);
            for path in paths {
                assert!(!path.is_empty(), "{} has an empty path", agent.id);
                assert!(!path.starts_with('/'), "{}: {path}", agent.id);
                assert!(!path.contains(".."), "{}: {path}", agent.id);
            }
        }
    }

    #[test]
    fn folders_can_be_relative_absolute_or_start_with_a_tilde() {
        let home = std::env::temp_dir().join("home");
        let elsewhere = std::env::temp_dir().join("elsewhere");
        assert_eq!(candidates(&home, "~/my skills"), [home.join("my skills")]);
        assert_eq!(candidates(&home, "~/.config/x"), [home.join(".config/x")]);
        assert_eq!(candidates(&home, ".claude/skills"), [home.join(".claude/skills")]);
        assert_eq!(candidates(&home, elsewhere.to_str().unwrap()), [elsewhere]);
    }

    #[test]
    fn project_folders_stay_inside_the_project() {
        assert_eq!(clean_project_dir(" ./.my//skills/ ").unwrap(), ".my/skills");
        for bad in ["", ".", "/", "/etc", "\\server", "../x", "a/../../b", "a\\..\\b", "~/x"] {
            assert!(clean_project_dir(bad).is_err(), "{bad} was accepted");
        }
    }

    #[test]
    fn missing_null_and_a_value_are_three_different_things() {
        let read = |json| serde_json::from_str::<AgentChange>(json).unwrap().skills_dir;
        assert_eq!(read(r#"{"id": "x"}"#), None);
        assert_eq!(read(r#"{"id": "x", "skills_dir": null}"#), Some(None));
        assert_eq!(read(r#"{"id": "x", "skills_dir": "~/s"}"#), Some(Some("~/s".into())));
    }
}
