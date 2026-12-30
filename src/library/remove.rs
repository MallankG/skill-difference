//! Deleting, switching off, and undoing both.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};

use super::places::{self, State, real_place};
use super::rows::{self, SavedSkill};
use super::{
    Confirm, Located, change, is_off_error, locate, locate_in, note, off_entry, unfinished,
};
use crate::agents;
use crate::app::App;
use crate::error::{Code, Error, Need, Result};
use crate::files;
use crate::metadata::Problem;
use crate::parked::{self, Kind, Parked};
use crate::scan::{self, Origin, Skill};

/// What an action would do beyond what was asked.
#[derive(Default)]
pub struct Affected {
    /// Names of other agents that would lose the skill.
    pub agents: Vec<String>,
    /// Places with files the person edited.
    pub edited: Vec<String>,
}

impl Affected {
    pub fn add_agent(&mut self, name: &str) {
        if !self.agents.iter().any(|known| known == name) {
            self.agents.push(name.to_string());
        }
    }
}

/// Fails with `NeedsConfirmation` unless the person agreed to everything. Asks
/// about everything at once, so nobody has to answer twice.
pub fn ask(affected: Affected, confirm: Confirm) -> Result<()> {
    let mut sentences = Vec::new();
    let mut details = Vec::new();
    let mut needs = Vec::new();
    if !affected.agents.is_empty() && !confirm.shared {
        let names = affected.agents.join(", ");
        sentences.push(format!("These agents use the same folder and are affected too: {names}."));
        details.extend(affected.agents);
        needs.push(Need::Shared);
    }
    if !affected.edited.is_empty() && !confirm.edited {
        sentences.push("Some copies were edited. They will be moved away too.".to_string());
        details.extend(affected.edited);
        needs.push(Need::Edited);
    }
    if sentences.is_empty() {
        return Ok(());
    }
    Err(Error::needs_confirmation(sentences.join(" "), &needs).with_details(details))
}

/// What an action would do, for showing it before it happens.
#[derive(Debug, Default, Serialize)]
pub struct Plan {
    /// Places that would be emptied.
    pub paths: Vec<PathBuf>,
    /// Other agents that would lose the skill.
    pub shared: Vec<String>,
    /// Places with files the person edited.
    pub edited: Vec<String>,
}

/// Everything to take away for one skill.
struct Removal {
    name: String,
    paths: Vec<PathBuf>,
    saved: SavedSkill,
}

/// Moves skills to the trash, with every link and copy. One entry undoes all.
pub fn delete(app: &App, ids: &[String], confirm: Confirm) -> Result<Parked> {
    let _lock = unfinished::begin(app)?;
    let (removals, affected) = find_removals(app, ids)?;
    ask(affected, confirm)?;
    park_all(app, Kind::Trash, "delete", removals)
}

/// Links that lead nowhere, such as the ones another tool left behind. No agent
/// can use them, so removing them takes nothing away from anyone.
pub fn broken_links(app: &App) -> Result<Vec<PathBuf>> {
    Ok(find_broken_links(app)?.into_iter().map(|skill| skill.path).collect())
}

fn find_broken_links(app: &App) -> Result<Vec<Skill>> {
    let ours: HashSet<PathBuf> = rows::deployments(app)?.into_iter().map(|row| row.path).collect();
    let mut links = scan::scan_app(app)?.skills;
    links.retain(|skill| {
        skill.problems.contains(&Problem::BrokenLink)
            && skill.locations.iter().all(|place| place.origin != Origin::Plugin)
            // Those belong to a library skill, which has its own way to go.
            && !ours.contains(&skill.path)
    });
    Ok(links)
}

/// Removes all of them in one step that can be undone.
pub fn remove_broken_links(app: &App) -> Result<Parked> {
    let _lock = unfinished::begin(app)?;
    let links = find_broken_links(app)?;
    if links.is_empty() {
        return Err(Error::not_found("There are no broken links."));
    }
    let saved =
        links.iter().map(|link| rows::snapshot(app, &link.id)).collect::<Result<Vec<_>>>()?;
    let paths: Vec<PathBuf> = links.into_iter().map(|link| link.path).collect();
    let label = match paths.len() {
        1 => "1 broken link".to_string(),
        count => format!("{count} broken links"),
    };
    let parked = parked::park(app, Kind::Trash, &label, &paths, extra(&saved)?)?;
    if let Err(error) = rows::remove(app, &saved) {
        parked::restore(app, &parked.id)?;
        return Err(error);
    }
    note(app, "delete", &label);
    Ok(parked)
}

/// What `delete` would do. Changes nothing.
pub fn plan_delete(app: &App, ids: &[String]) -> Result<Plan> {
    let (removals, affected) = find_removals(app, ids)?;
    let paths = removals.into_iter().flat_map(|removal| removal.paths).collect();
    Ok(Plan { paths, shared: affected.agents, edited: affected.edited })
}

fn find_removals(app: &App, ids: &[String]) -> Result<(Vec<Removal>, Affected)> {
    let report = scan::scan_app(app)?;
    let mut affected = Affected::default();
    let mut removals: Vec<Removal> = Vec::new();
    for id in ids {
        if removals.iter().any(|removal| removal.saved.id == *id) {
            continue;
        }
        if off_entry(app, id)?.is_some() {
            return Err(is_off_error(id));
        }
        let skill = locate_in(app, id, &report)?;
        let mut saved = rows::snapshot(app, id)?;
        let mut paths = Vec::new();
        if skill.slug.is_some() && files::occupied(&skill.path) {
            paths.push(skill.path.clone());
        }
        let versions = change::versions_folder(app, rows::version_key(id));
        if files::occupied(&versions) {
            paths.push(versions);
        }
        paths.extend(take_places(app, &skill, &mut saved, &mut affected)?);
        removals.push(Removal { name: skill.name, paths, saved });
    }
    if removals.is_empty() {
        return Err(Error::invalid("Choose at least one skill."));
    }
    Ok((removals, affected))
}

/// Takes a skill away from every agent, but keeps it to switch on again. A
/// library skill stays in the library.
pub fn switch_off(app: &App, id: &str, confirm: Confirm) -> Result<Parked> {
    let _lock = unfinished::begin(app)?;
    if off_entry(app, id)?.is_some() {
        return Err(Error::conflict("This skill is switched off already."));
    }
    let skill = locate(app, id)?;
    let mut affected = Affected::default();
    let mut saved = SavedSkill { id: id.to_string(), ..Default::default() };
    if let Some(slug) = &skill.slug {
        saved.deployments = rows::deployments_of(app, slug)?;
    }
    let paths = take_places(app, &skill, &mut saved, &mut affected)?;
    if paths.is_empty() {
        return Err(Error::invalid("No agent uses this skill, so there is nothing to switch off."));
    }
    ask(affected, confirm)?;
    park_all(app, Kind::Off, "switch_off", vec![Removal { name: skill.name, paths, saved }])
}

/// Puts a switched-off skill back in every place it was.
pub fn switch_on(app: &App, off_id: &str) -> Result<Parked> {
    let _lock = unfinished::begin(app)?;
    if parked::get(app, off_id)?.kind != Kind::Off {
        return Err(Error::invalid("This item is in the trash, not switched off."));
    }
    let parked = put_back(app, off_id)?;
    for id in skill_ids(&parked) {
        if let Some(slug) = id.strip_prefix("lib:") {
            // The skill is on again whatever happens here. A copy that stays
            // old is refreshed by the next update.
            let _ = change::refresh_after_switch_on(app, slug);
        }
    }
    note(app, "switch_on", &parked.label);
    Ok(parked)
}

/// Undoes a delete, an undeploy or a switch-off: files and saved details.
pub fn undo(app: &App, parked_id: &str) -> Result<Parked> {
    let _lock = unfinished::begin(app)?;
    let parked = put_back(app, parked_id)?;
    note(app, "undo", &parked.label);
    Ok(parked)
}

/// The ids of the skills that a parked item holds.
pub fn skill_ids(parked: &Parked) -> Vec<String> {
    let skills = parked.extra["skills"].as_array();
    skills
        .into_iter()
        .flatten()
        .filter_map(|skill| skill["id"].as_str().map(str::to_string))
        .collect()
}

/// What we store with parked files.
pub fn extra(saved: &[SavedSkill]) -> Result<Value> {
    Ok(json!({ "skills": serde_json::to_value(saved)? }))
}

/// The places to empty for one skill. Adds what the person must agree to, and
/// the deployment rows that belong to a disk skill.
fn take_places(
    app: &App,
    skill: &Located,
    saved: &mut SavedSkill,
    affected: &mut Affected,
) -> Result<Vec<PathBuf>> {
    refuse_plugin(&skill.path)?;
    if skill.slug.is_some() {
        for row in &saved.deployments {
            let path = row.path.display().to_string();
            let is_new = !affected.edited.contains(&path);
            if is_new && places::state(row, &skill.path) == State::Changed {
                affected.edited.push(path);
            }
        }
    } else {
        if skill.agents.len() > 1 {
            for agent in agents::active(app)? {
                if skill.agents.contains(&agent.id) {
                    affected.add_agent(&agent.name);
                }
            }
        }
        // To the scanner, a copy we made is a skill of its own.
        let places: Vec<PathBuf> = skill.locations.iter().map(|path| real_place(path)).collect();
        for row in rows::deployments(app)? {
            if places.contains(&real_place(&row.path)) {
                saved.deployments.push(row);
            }
        }
    }

    for path in &skill.locations {
        refuse_plugin(path)?;
    }
    // Real folders first. Then restoring puts a folder back before its links.
    let (links, folders): (Vec<PathBuf>, Vec<PathBuf>) =
        skill.locations.iter().cloned().partition(|path| files::is_link(path));
    Ok(folders.into_iter().chain(links).collect())
}

fn park_all(app: &App, kind: Kind, action: &str, removals: Vec<Removal>) -> Result<Parked> {
    let mut names = Vec::new();
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    let mut saved = Vec::new();
    for removal in removals {
        names.push(removal.name);
        for path in removal.paths {
            // A copy we made can be chosen twice: with its library skill, and
            // as a skill of its own.
            if seen.insert(real_place(&path)) {
                paths.push(path);
            }
        }
        saved.push(removal.saved);
    }
    let label = names.join(", ");
    let parked = parked::park(app, kind, &label, &paths, extra(&saved)?)?;
    if let Err(error) = rows::remove(app, &saved) {
        parked::restore(app, &parked.id)?;
        return Err(error);
    }
    note(app, action, &label);
    Ok(parked)
}

/// Restores rows and files. The caller holds the write lock.
///
/// The rows go first. If the computer stops in between, the parked item still
/// exists and the same undo works again.
fn put_back(app: &App, parked_id: &str) -> Result<Parked> {
    let parked = parked::get(app, parked_id)?;
    // A project's old copy has no rows of its own.
    let saved: Vec<SavedSkill> = match parked.extra.get("skills") {
        Some(skills) => serde_json::from_value(skills.clone())?,
        None => Vec::new(),
    };
    parked::check_free(app, &parked)?;
    refuse_dead_links(app, &parked, &saved)?;

    let mut before = Vec::new();
    for skill in &saved {
        before.push(rows::snapshot(app, &skill.id)?);
    }
    rows::restore(app, &saved)?;
    if let Err(error) = parked::restore(app, parked_id) {
        rows::unrestore(app, &saved, &before)?;
        return Err(error);
    }
    Ok(parked)
}

/// Links to a library skill are useless while that skill is itself deleted.
fn refuse_dead_links(app: &App, parked: &Parked, saved: &[SavedSkill]) -> Result<()> {
    if parked.items.iter().all(|item| item.link_target.is_none()) {
        return Ok(());
    }
    for skill in saved.iter().filter(|skill| skill.library.is_none()) {
        if let Some(slug) = skill.id.strip_prefix("lib:")
            && !rows::has_skill(app, slug)?
        {
            return Err(Error::not_found(format!(
                "{slug} is no longer in the library. Restore it from the trash first."
            )));
        }
    }
    Ok(())
}

/// Plugins replace their own files, so a change here would not last.
pub fn refuse_plugin(path: &Path) -> Result<()> {
    let text = path.to_string_lossy().replace('\\', "/");
    if text.contains("/.claude/plugins/") || text.contains("/.claude/skills/synced/") {
        return Err(Error::new(
            Code::Unsupported,
            "A Claude Code plugin or your Claude account manages this skill. Change it there instead.",
        )
        .with_details([path.display().to_string()]));
    }
    Ok(())
}
