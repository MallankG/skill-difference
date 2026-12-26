//! Taking any skill out of agents, also one that we did not put there.
//!
//! `undeploy` knows only the places in our own list. A person sees no
//! difference, so this looks at every place where the agent finds the skill.

use std::path::{Path, PathBuf};

use super::places::{self, Reader, State, real_place};
use super::remove::{self, Affected, Plan, ask};
use super::{Confirm, Located, Target, adopt, delete, locate, note, rows, undeploy, unfinished};
use crate::app::App;
use crate::error::{Error, Result};
use crate::files;
use crate::parked::{self, Kind, Parked};

/// The places to empty for one skill.
struct Choice {
    skill: Located,
    paths: Vec<PathBuf>,
    /// The targets, and every agent with a row about one of the places.
    targets: Vec<Target>,
}

/// Takes skills out of agents. Library skills stay in the library. A skill that
/// is nowhere else goes to the trash.
pub fn take_out(
    app: &App,
    ids: &[String],
    targets: &[Target],
    confirm: Confirm,
) -> Result<Vec<Parked>> {
    let (choices, affected) = choose_all(app, ids, targets)?;
    ask(affected, confirm)?;
    let mut done = Vec::new();
    for choice in choices {
        match empty_places(app, choice) {
            Ok(parked) => done.extend(parked),
            Err(error) => {
                // The first error is the useful one. What cannot be put back
                // now is still in the trash.
                for parked in done.iter().rev() {
                    let _ = remove::undo(app, &parked.id);
                }
                return Err(error);
            }
        }
    }
    Ok(done)
}

/// What `take_out` would do. Changes nothing.
pub fn plan_take_out(app: &App, ids: &[String], targets: &[Target]) -> Result<Plan> {
    let (choices, affected) = choose_all(app, ids, targets)?;
    let paths = choices.into_iter().flat_map(|choice| choice.paths).collect();
    Ok(Plan { paths, shared: affected.agents, edited: affected.edited })
}

fn choose_all(app: &App, ids: &[String], targets: &[Target]) -> Result<(Vec<Choice>, Affected)> {
    if ids.is_empty() || targets.is_empty() {
        return Err(Error::invalid("Choose at least one skill and one agent."));
    }
    let agents = crate::agents::active(app)?;
    for target in targets {
        // Only to say so when there is no such agent or project.
        places::target_folder(app, &agents, target)?;
    }
    let readers = places::readers(app)?;
    let mut affected = Affected::default();
    let mut choices: Vec<Choice> = Vec::new();
    for id in ids {
        if !choices.iter().any(|choice| choice.skill.id == *id) {
            choices.push(choose(app, id, targets, &readers, &mut affected)?);
        }
    }
    Ok((choices, affected))
}

fn choose(
    app: &App,
    id: &str,
    targets: &[Target],
    readers: &[Reader],
    affected: &mut Affected,
) -> Result<Choice> {
    let skill = locate(app, id)?;
    remove::refuse_plugin(&skill.path)?;
    let known = rows::deployments(app)?;
    let mut choice = Choice { skill, paths: Vec::new(), targets: targets.to_vec() };
    for path in &choice.skill.locations {
        let mut found: Vec<Target> = Vec::new();
        for reader in places::readers_of(readers, path) {
            let agent_id = reader.agent_id.clone();
            found.push(Target { agent_id, project_id: reader.project_id.clone() });
        }
        // A linked folder has no readers. Only our list says who it is for.
        let place = real_place(path);
        let rows: Vec<_> = known.iter().filter(|row| real_place(&row.path) == place).collect();
        found.extend(rows.iter().map(|row| Target {
            agent_id: row.agent_id.clone(),
            project_id: row.project_id.clone(),
        }));
        if !found.iter().any(|target| targets.contains(target)) {
            continue;
        }

        remove::refuse_plugin(path)?;
        for target in found.iter().filter(|target| !targets.contains(target)) {
            let is_same = |reader: &&Reader| reader.installed && reader.agent_id == target.agent_id;
            if let Some(reader) = readers.iter().find(is_same) {
                affected.add_agent(&reader.name);
            }
        }
        let is_edited = |library: &Path| {
            !rows.is_empty() && rows.iter().all(|row| places::state(row, library) != State::Ours)
        };
        if choice.skill.slug.is_some() && is_edited(&choice.skill.path) {
            affected.edited.push(path.display().to_string());
        }
        for row in rows {
            let target =
                Target { agent_id: row.agent_id.clone(), project_id: row.project_id.clone() };
            if !choice.targets.contains(&target) {
                choice.targets.push(target);
            }
        }
        choice.paths.push(path.clone());
    }
    Ok(choice)
}

/// The person has agreed to everything by now.
fn empty_places(app: &App, choice: Choice) -> Result<Vec<Parked>> {
    let yes = Confirm { shared: true, edited: true, danger: true };
    let Choice { skill, paths, targets } = choice;
    if let Some(slug) = &skill.slug {
        let mut done = undeploy(app, std::slice::from_ref(slug), &targets, yes)?;
        // Links the person made themselves are not in our list.
        let left: Vec<PathBuf> = paths.into_iter().filter(|path| files::is_link(path)).collect();
        done.extend(park_links(app, &skill, &left)?);
        return Ok(done);
    }
    if paths.iter().all(|path| files::is_link(path)) {
        return Ok(park_links(app, &skill, &paths)?.into_iter().collect());
    }
    if paths.len() == skill.locations.len() {
        return Ok(vec![delete(app, std::slice::from_ref(&skill.id), yes)?]);
    }
    // Links in other agents lead to this folder. The library keeps the files,
    // so that those agents keep the skill.
    let adopted = adopt(app, &skill.path)?;
    undeploy(app, &[adopted.slug], &targets, yes)
}

/// Moves links away. The skill they lead to stays.
fn park_links(app: &App, skill: &Located, links: &[PathBuf]) -> Result<Option<Parked>> {
    if links.is_empty() {
        return Ok(None);
    }
    let _lock = unfinished::begin(app)?;
    let saved = rows::SavedSkill { id: skill.id.clone(), ..Default::default() };
    let extra = remove::extra(std::slice::from_ref(&saved))?;
    let parked = parked::park(app, Kind::Trash, &skill.name, links, extra)?;
    note(app, "undeploy", &skill.name);
    Ok(Some(parked))
}
