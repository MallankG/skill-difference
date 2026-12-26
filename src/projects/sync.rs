//! Copies a skill between a project and the library.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, params};
use serde_json::Value;

use super::{Project, ProjectSkill, Status, find_saved, folder_name, skills, text};
use crate::app::App;
use crate::error::{Error, Need, Result};
use crate::library::{self, Confirm, Source, SourceKind};
use crate::parked;
use crate::{agents, files};

/// Copies the project's version of a skill into the library.
///
/// Does not take the write lock, because `library::install` and
/// `library::replace` take it themselves.
pub fn pull(app: &App, id: &str, path: &Path, confirm: Confirm) -> Result<()> {
    let (project, skill) = find_skill(app, id, path)?;
    let slug = match &skill.slug {
        None => install(app, &skill)?,
        Some(slug) => {
            check_pull(app, &skill, slug, confirm)?;
            if skill.status != Status::Same {
                let source = library::get(app, slug)?.source;
                library::replace(app, slug, &real_folder(&skill.path)?, source, "edit")?;
            }
            slug.clone()
        }
    };
    // The library's hash is the right one to save: if someone edits the
    // project's copy right now, it will correctly show up as changed.
    let hash = files::hash_folder(&library_copy(app, &slug)?)?;
    save_placed(app, &project, &skill, &slug, &hash)?;
    app.record("project_pull", &format!("{slug} from {}", project.name))
}

/// Copies the library's version of a skill into the project. The project's old
/// copy goes to the trash first.
pub fn push(app: &App, id: &str, path: &Path, confirm: Confirm) -> Result<()> {
    let _lock = app.write_lock()?;
    let (project, skill) = find_skill(app, id, path)?;
    let Some(slug) = &skill.slug else {
        return Err(Error::not_found(format!(
            "{} is not in the library yet. Copy it to the library first.",
            skill.name
        )));
    };
    let loses_changes = matches!(skill.status, Status::ProjectNewer | Status::BothChanged);
    if loses_changes && !confirm.edited {
        return Err(needs_confirmation(
            "The project's copy has its own changes. They will move to the trash.",
            Need::Edited,
            [skill.path.display().to_string()],
        ));
    }
    let from = library_copy(app, slug)?;
    let hash = files::hash_folder(&from)?;
    if skill.status != Status::Same {
        replace_project_copy(app, &skill, &from)?;
    }
    save_placed(app, &project, &skill, slug, &hash)?;
    app.record("project_push", &format!("{slug} to {}", project.name))
}

/// `path` comes from outside, so only a skill we list ourselves is accepted.
fn find_skill(app: &App, id: &str, path: &Path) -> Result<(Project, ProjectSkill)> {
    let project = find_saved(app, id)?;
    if !project.exists {
        return Err(Error::not_found(format!(
            "The folder of {} is missing. It may have been moved or deleted.",
            project.name
        ))
        .with_details([project.path.display().to_string()]));
    }
    let skill = skills::list(app, &project)?
        .into_iter()
        .find(|skill| skill.path == path)
        .ok_or_else(|| Error::not_found("That skill is not in this project."))?;
    Ok((project, skill))
}

/// Asks before the library loses changes, and before other places change too.
fn check_pull(app: &App, skill: &ProjectSkill, slug: &str, confirm: Confirm) -> Result<()> {
    if skill.status == Status::Same {
        return Ok(());
    }
    let loses_changes = matches!(skill.status, Status::LibraryNewer | Status::BothChanged);
    if loses_changes && !confirm.edited {
        return Err(needs_confirmation(
            "The library's copy has its own changes. They will be replaced and kept as an old version.",
            Need::Edited,
            [slug.to_string()],
        ));
    }
    let others = other_places(app, slug, &skill.path)?;
    if !others.is_empty() && !confirm.shared {
        return Err(needs_confirmation(
            "This skill is also used in other places. They will get this version too.",
            Need::Shared,
            others,
        ));
    }
    Ok(())
}

fn needs_confirmation(
    message: &str,
    need: Need,
    details: impl IntoIterator<Item = String>,
) -> Error {
    Error::needs_confirmation(message, &[need]).with_details(details)
}

fn other_places(app: &App, slug: &str, path: &Path) -> Result<Vec<String>> {
    let db = app.db();
    let mut query = db.prepare(
        "SELECT DISTINCT path FROM deployments WHERE slug = ?1 AND path <> ?2 ORDER BY path",
    )?;
    let paths = query.query_map([slug, text(path)?], |row| row.get(0))?;
    Ok(paths.collect::<rusqlite::Result<_>>()?)
}

/// Adds a skill the library does not have yet, and returns its name there.
fn install(app: &App, skill: &ProjectSkill) -> Result<String> {
    let from = real_folder(&skill.path)?;
    let source = Source {
        kind: SourceKind::Local,
        url: Some(text(&skill.path)?.to_string()),
        reference: None,
        subpath: None,
        // Tells later whether the project's copy changed, or only the library's.
        revision: Some(files::hash_folder(&from)?),
    };
    // The folder name is how a project's skill is matched with the library.
    let name = folder_name(&skill.path);
    let installed = library::install(app, &from, Some(&name), source)?;
    Ok(installed.slug)
}

/// The project may hold a link. The library needs the folder it leads to.
fn real_folder(path: &Path) -> Result<PathBuf> {
    files::canonicalize(path).map_err(|error| Error::io(path, error))
}

fn library_copy(app: &App, slug: &str) -> Result<PathBuf> {
    let folder = app.library()?.join(slug);
    if !folder.is_dir() {
        return Err(Error::not_found(format!("The library's files for {slug} are missing."))
            .with_details([folder.display().to_string()]));
    }
    Ok(folder)
}

/// Moves the old copy to the trash and puts the library's copy in its place.
/// When copying fails, the old one comes back.
fn replace_project_copy(app: &App, skill: &ProjectSkill, from: &Path) -> Result<()> {
    let old = parked::park(
        app,
        parked::Kind::Trash,
        &skill.name,
        std::slice::from_ref(&skill.path),
        Value::Null,
    )?;
    if let Err(error) = files::copy_folder(from, &skill.path) {
        parked::restore(app, &old.id)?;
        return Err(error);
    }
    Ok(())
}

/// Remembers the content that the project and the library now share. Later
/// comparisons use it to tell which side changed.
fn save_placed(
    app: &App,
    project: &Project,
    skill: &ProjectSkill,
    slug: &str,
    hash: &str,
) -> Result<()> {
    // A link always shows the library's files, so there is nothing to compare.
    if is_in_library(app, &skill.path)? {
        return Ok(());
    }
    let path = text(&skill.path)?;
    let db = app.db();
    // Agents that share the folder each have a row for the same path.
    let updated = db.execute(
        "UPDATE deployments SET content_hash = ?1, mode = 'copy'
         WHERE slug = ?2 AND project_id = ?3 AND path = ?4",
        [hash, slug, &project.id, path],
    )?;
    if updated == 0 {
        insert_placed(&db, project, skill, slug, hash)?;
    }
    Ok(())
}

/// Adds a row for a skill we did not put there ourselves. One agent is enough,
/// because comparing goes by path. A folder that no installed agent reads gets
/// no row, since every row needs an agent.
fn insert_placed(
    db: &Connection,
    project: &Project,
    skill: &ProjectSkill,
    slug: &str,
    hash: &str,
) -> Result<()> {
    let Some(agent) = skill.agents.first() else { return Ok(()) };
    // `OR IGNORE`: the agent may already have this skill elsewhere in the
    // project. That row must stay, or we would lose track of that copy.
    db.execute(
        "INSERT OR IGNORE INTO deployments (slug, agent_id, project_id, path, mode, content_hash)
         VALUES (?1, ?2, ?3, ?4, 'copy', ?5)",
        params![slug, agent, project.id, text(&skill.path)?, hash],
    )?;
    Ok(())
}

fn is_in_library(app: &App, path: &Path) -> Result<bool> {
    let library = agents::real_path(&app.library()?);
    Ok(agents::real_path(path).starts_with(library))
}
