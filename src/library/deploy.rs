//! Putting library skills into agents, and taking them out.

use std::path::{Path, PathBuf};

use super::places::{self, Reader, State, real_folder, real_place, state};
use super::remove::{Affected, ask};
use super::{
    Confirm, Deployment, Mode, Target, has_content, is_off_error, library_id, note, off_entry,
    rows, unfinished,
};
use crate::agents::{self, Agent};
use crate::app::App;
use crate::error::{Error, Result};
use crate::files;
use crate::parked::{self, Kind, Parked};

/// One place to fill, for one or more agents that share it.
struct Step {
    slug: String,
    library: PathBuf,
    path: PathBuf,
    place: PathBuf,
    mode: Mode,
    hash: String,
    /// Something that counts as this skill is there already.
    exists: bool,
    targets: Vec<Target>,
}

/// Puts library skills into agents. All of it happens, or none of it.
pub fn deploy(app: &App, slugs: &[String], targets: &[Target], mode: Option<Mode>) -> Result<()> {
    let _lock = unfinished::begin(app)?;
    let mode = places::chosen_mode(app, mode)?;
    let steps = plan(app, slugs, targets, mode)?;

    let known = rows::deployments(app)?;
    let mut made = Vec::new();
    let mut rows = Vec::new();
    for step in &steps {
        let mut used = step.mode;
        if !step.exists {
            match places::put(&step.library, &step.path, step.mode) {
                Ok(new) => {
                    used = new.mode;
                    made.push(new);
                }
                Err(error) => {
                    places::take_back(&made);
                    return Err(error);
                }
            }
        }
        if !step.exists {
            // Other agents share this folder and lost the skill earlier. They
            // have it again now, so their rows must describe the new one.
            for row in &known {
                if row.slug == step.slug && real_place(&row.path) == step.place {
                    let mut row = row.clone();
                    row.mode = used;
                    row.content_hash = step.hash.clone();
                    rows.push(row);
                }
            }
        }
        rows.extend(step.targets.iter().map(|target| Deployment {
            slug: step.slug.clone(),
            agent_id: target.agent_id.clone(),
            project_id: target.project_id.clone(),
            path: step.path.clone(),
            mode: used,
            content_hash: step.hash.clone(),
            present: true,
        }));
    }
    if let Err(error) = rows::save_deployments(app, &rows) {
        places::take_back(&made);
        return Err(error);
    }
    for slug in unique(slugs) {
        note(app, "deploy", slug);
    }
    Ok(())
}

/// Where `deploy` would put something new. Changes nothing, and fails for the
/// same reasons.
pub fn plan_deploy(
    app: &App,
    slugs: &[String],
    targets: &[Target],
    mode: Option<Mode>,
) -> Result<Vec<PathBuf>> {
    let steps = plan(app, slugs, targets, places::chosen_mode(app, mode)?)?;
    Ok(steps.into_iter().filter(|step| !step.exists).map(|step| step.path).collect())
}

/// Decides everything before anything changes.
fn plan(app: &App, slugs: &[String], targets: &[Target], mode: Mode) -> Result<Vec<Step>> {
    let agents = agents::active(app)?;
    let readers = places::readers(app)?;
    let mut steps: Vec<Step> = Vec::new();
    let mut taken = Vec::new();

    for slug in unique(slugs) {
        let library = places::library_folder(app, slug)?;
        if off_entry(app, &library_id(slug))?.is_some() {
            return Err(is_off_error(slug));
        }
        let hash = files::hash_folder(&library)?;
        let known = rows::deployments_of(app, slug)?;

        for target in targets {
            let folder = places::target_folder(app, &agents, target)?;
            if is_deployed(&known, target, &library, &folder, &readers)? {
                continue;
            }
            let path = folder.join(slug);
            let place = real_place(&path);
            refuse_inside_library(app, &path)?;

            let copy = places::needs_copy(&target.agent_id, target.project_id.as_deref());
            if let Some(step) = steps.iter_mut().find(|step| step.place == place) {
                if copy && !step.exists {
                    step.mode = Mode::Copy;
                }
                step.targets.push(target.clone());
                continue;
            }
            let mut step = Step {
                slug: slug.clone(),
                library: library.clone(),
                path,
                place,
                mode: if copy { Mode::Copy } else { mode },
                hash: hash.clone(),
                exists: false,
                targets: vec![target.clone()],
            };
            if files::occupied(&step.path) && !use_what_is_there(&mut step, &known) {
                taken.push(step.path.display().to_string());
                continue;
            }
            steps.push(step);
        }
    }
    if !taken.is_empty() {
        let message = "Something else is already in these places. Nothing was changed.";
        return Err(Error::conflict(message).with_details(taken));
    }
    Ok(steps)
}

/// True when the target has the skill already.
fn is_deployed(
    known: &[Deployment],
    target: &Target,
    library: &Path,
    folder: &Path,
    readers: &[Reader],
) -> Result<bool> {
    let Some(row) = known.iter().find(|row| is_for(row, target)) else { return Ok(false) };
    let is_there = match state(row, library) {
        State::Missing => false,
        State::Ours => true,
        // An edited copy is still this skill. A replaced link is not.
        State::Changed => row.mode == Mode::Copy && !files::is_link(&row.path),
    };
    if !is_there {
        return Ok(false);
    }
    let still_read = real_place(&row.path).starts_with(real_folder(folder))
        || places::readers_of(readers, &row.path).any(|reader| reader.is_target(target));
    if still_read {
        return Ok(true);
    }
    // The agent's folder was changed. There is one row for each agent, so a
    // second place would make us forget the first.
    Err(Error::conflict("This agent still has the skill in its old folder. Remove it there first.")
        .with_details([row.path.display().to_string()]))
}

/// Accepts our own link or copy, and a folder with the same content. Returns
/// false when something else is there.
fn use_what_is_there(step: &mut Step, known: &[Deployment]) -> bool {
    step.exists = true;
    if places::leads_to(&step.path, &step.library) {
        step.mode = Mode::Link;
        return true;
    }
    if files::is_link(&step.path) {
        return false;
    }
    step.mode = Mode::Copy;
    // Another agent's copy in a shared folder, maybe edited: keep its hash, so
    // that the edits are still noticed.
    let copy = known.iter().find(|row| {
        row.mode == Mode::Copy && step.path.is_dir() && real_place(&row.path) == step.place
    });
    if let Some(row) = copy {
        step.hash = row.content_hash.clone();
        return true;
    }
    has_content(&step.path, &step.hash)
}

/// An agent folder can be a link to the library itself. Then every skill is
/// there already, and "removing" one would remove the original.
fn refuse_inside_library(app: &App, path: &Path) -> Result<()> {
    if real_place(path).starts_with(real_folder(&app.library()?)) {
        return Err(Error::invalid(
            "This agent's skills folder is the library itself, so it has every skill already.",
        ));
    }
    Ok(())
}

/// One place to empty.
struct Removal {
    path: PathBuf,
    place: PathBuf,
    /// Every row about the place, also those of agents that share it.
    rows: Vec<Deployment>,
}

/// Takes library skills out of agents. The library keeps them.
///
/// Returns one entry for each skill that was taken out of at least one place.
pub fn undeploy(
    app: &App,
    slugs: &[String],
    targets: &[Target],
    confirm: Confirm,
) -> Result<Vec<Parked>> {
    let _lock = unfinished::begin(app)?;
    let agents = agents::active(app)?;
    let readers = places::readers(app)?;
    let mut affected = Affected::default();
    let mut plan = Vec::new();
    for slug in unique(slugs) {
        let library = rows::skill(app, slug)?.path;
        let removals = find_removals(app, &agents, slug, targets)?;
        for removal in &removals {
            check(removal, targets, &library, &readers, &mut affected);
        }
        plan.push((slug, removals));
    }
    ask(affected, confirm)?;

    let mut done: Vec<Parked> = Vec::new();
    let mut saved = Vec::new();
    for (slug, removals) in plan {
        let deployments: Vec<Deployment> =
            removals.iter().flat_map(|removal| removal.rows.clone()).collect();
        let paths: Vec<PathBuf> = removals
            .into_iter()
            .map(|removal| removal.path)
            .filter(|path| files::occupied(path))
            .collect();
        let skill = rows::SavedSkill { id: library_id(slug), deployments, ..Default::default() };
        if !paths.is_empty() {
            let extra = super::remove::extra(std::slice::from_ref(&skill))?;
            match parked::park(app, Kind::Trash, slug, &paths, extra) {
                Ok(parked) => done.push(parked),
                Err(error) => {
                    put_all_back(app, &done)?;
                    return Err(error);
                }
            }
        }
        saved.push(skill);
    }
    if let Err(error) = rows::remove(app, &saved) {
        put_all_back(app, &done)?;
        return Err(error);
    }
    for parked in &done {
        note(app, "undeploy", &parked.label);
    }
    Ok(done)
}

fn put_all_back(app: &App, done: &[Parked]) -> Result<()> {
    done.iter().try_for_each(|parked| parked::restore(app, &parked.id).map(|_| ()))
}

/// Finds where the targets have the skill. Targets without it are skipped.
fn find_removals(
    app: &App,
    agents: &[Agent],
    slug: &str,
    targets: &[Target],
) -> Result<Vec<Removal>> {
    let known = rows::deployments_of(app, slug)?;
    let mut removals: Vec<Removal> = Vec::new();
    for target in targets {
        // The recorded path is right even when the agent's settings changed.
        let path = match known.iter().find(|row| is_for(row, target)) {
            Some(row) => row.path.clone(),
            None => places::target_folder(app, agents, target)?.join(slug),
        };
        let place = real_place(&path);
        if removals.iter().any(|removal| removal.place == place) {
            continue;
        }
        let rows: Vec<Deployment> =
            known.iter().filter(|row| real_place(&row.path) == place).cloned().collect();
        if !rows.is_empty() {
            removals.push(Removal { path, place, rows });
        }
    }
    Ok(removals)
}

/// Notes who else would lose the skill, and whether there are edits.
fn check(
    removal: &Removal,
    targets: &[Target],
    library: &Path,
    readers: &[Reader],
    affected: &mut Affected,
) {
    if !files::occupied(&removal.path) {
        return;
    }
    let was_asked = |agent_id: &str, project_id: &Option<String>| {
        targets.iter().any(|target| target.agent_id == agent_id && target.project_id == *project_id)
    };
    for reader in readers.iter().filter(|reader| reader.installed) {
        let reads_it = places::readers_of(std::slice::from_ref(reader), &removal.path).count() > 0;
        // A linked folder is known only through the rows.
        let has_row = removal.rows.iter().any(|row| {
            row.agent_id == reader.agent_id && !was_asked(&row.agent_id, &row.project_id)
        });
        if has_row || (reads_it && !was_asked(&reader.agent_id, &reader.project_id)) {
            affected.add_agent(&reader.name);
        }
    }
    if removal.rows.iter().all(|row| state(row, library) != State::Ours) {
        affected.edited.push(removal.path.display().to_string());
    }
}

fn is_for(row: &Deployment, target: &Target) -> bool {
    row.agent_id == target.agent_id && row.project_id == target.project_id
}

fn unique(slugs: &[String]) -> Vec<&String> {
    let mut unique = Vec::new();
    for slug in slugs {
        if !unique.contains(&slug) {
            unique.push(slug);
        }
    }
    unique
}
