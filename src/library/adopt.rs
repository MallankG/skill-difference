//! Moving a skill that is already on disk into the library.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::places::{self, real_folder, real_place};
use super::unfinished::{self, Work};
use super::{
    Deployment, LibrarySkill, Mode, change, disk_id, free_slug, locate, new_skill, no_source, note,
    remove, require_skill_file, rows,
};
use crate::app::App;
use crate::error::{Code, Error, Result};
use crate::files;

/// Everything needed to go back to how it was.
#[derive(Clone, Serialize, Deserialize)]
pub struct Adoption {
    slug: String,
    old_id: String,
    /// Where the skill was, and where a link or copy is left.
    place: PathBuf,
    /// Its new home in the library.
    folder: PathBuf,
    /// Links from other places. They will lead to the library.
    links: Vec<OldLink>,
}

#[derive(Clone, Serialize, Deserialize)]
struct OldLink {
    path: PathBuf,
    target: PathBuf,
}

/// Moves a skill folder into the library and leaves a link or a copy behind, so
/// every agent keeps working.
pub fn adopt(app: &App, path: &Path) -> Result<LibrarySkill> {
    let _lock = unfinished::begin(app)?;
    let place = check_place(app, path)?;
    let slug = free_slug(app, &place, None)?;
    let folder = app.library()?.join(&slug);
    files::refuse_occupied(&folder)?;

    let old_id = disk_id(&place);
    let mut links = Vec::new();
    let locations = match locate(app, &old_id) {
        Ok(skill) => skill.locations,
        // The scan does not cover every folder, such as those in projects.
        Err(error) if error.code == Code::NotFound => Vec::new(),
        Err(error) => return Err(error),
    };
    for link in locations {
        if files::is_link(&link) {
            let target = files::link_target(&link).map_err(|error| Error::io(&link, error))?;
            links.push(OldLink { path: link, target });
        }
    }

    let readers = places::readers(app)?;
    let must_copy = places::readers_of(&readers, &place)
        .any(|reader| places::needs_copy(&reader.agent_id, reader.project_id.as_deref()));
    let mode = if must_copy { Mode::Copy } else { places::chosen_mode(app, None)? };

    let hash = files::hash_folder(&place)?;
    let skill = new_skill(slug.clone(), folder.clone(), hash, no_source());
    let adoption = Adoption { slug, old_id, place, folder, links };
    unfinished::write_down(app, &Work::Adopt(adoption.clone()))?;
    if let Err(error) = carry_out(app, &adoption, &skill, mode, &readers) {
        go_back(app, &adoption)?;
        unfinished::finished(app)?;
        return Err(error);
    }
    unfinished::finished(app)?;
    note(app, "adopt", &skill.slug);
    Ok(skill)
}

/// Refuses everything that cannot be adopted. Returns the real place.
fn check_place(app: &App, path: &Path) -> Result<PathBuf> {
    if files::is_link(path) {
        return Err(Error::invalid(format!(
            "{} is a link. Adopt the folder it leads to instead.",
            path.display()
        )));
    }
    if !path.is_dir() {
        return Err(Error::not_found(format!("{} is not a folder.", path.display())));
    }
    let place = real_place(path);
    remove::refuse_plugin(path)?;
    remove::refuse_plugin(&place)?;
    require_skill_file(&place)?;
    let library = real_folder(&app.library()?);
    let is_ours = place.starts_with(&library)
        || rows::deployments(app)?.iter().any(|row| real_place(&row.path) == place);
    if is_ours {
        return Err(Error::conflict("This skill is in the library already."));
    }
    if library.starts_with(&place) {
        return Err(Error::invalid("This folder contains the library itself."));
    }
    if places::readers_of(&places::readers(app)?, &place).next().is_none() {
        return Err(Error::invalid(
            "No agent reads this folder. Install the skill from it instead.",
        ));
    }
    files::refuse_outside_links(&place)?;
    Ok(place)
}

fn carry_out(
    app: &App,
    adoption: &Adoption,
    skill: &LibrarySkill,
    mode: Mode,
    readers: &[places::Reader],
) -> Result<()> {
    files::move_path(&adoption.place, &adoption.folder)?;
    let made = places::put(&adoption.folder, &adoption.place, mode)?;
    for link in &adoption.links {
        files::remove_link(&link.path)?;
        files::link_folder(&adoption.folder, &link.path)?;
    }
    let old_versions = change::versions_folder(app, &adoption.old_id);
    if files::occupied(&old_versions) {
        files::move_path(&old_versions, &change::versions_folder(app, &adoption.slug))?;
    }

    let mut rows: Vec<Deployment> = Vec::new();
    let links = adoption.links.iter().map(|link| (&link.path, Mode::Link));
    for (path, mode) in std::iter::once((&adoption.place, made.mode)).chain(links) {
        for reader in places::readers_of(readers, path) {
            // One row for each agent, even when it finds the skill twice.
            let is_known = rows
                .iter()
                .any(|row| row.agent_id == reader.agent_id && row.project_id == reader.project_id);
            if !is_known {
                rows.push(Deployment {
                    slug: adoption.slug.clone(),
                    agent_id: reader.agent_id.clone(),
                    project_id: reader.project_id.clone(),
                    path: path.clone(),
                    mode,
                    content_hash: skill.content_hash.clone(),
                    present: true,
                });
            }
        }
    }
    rows::adopt(app, &adoption.old_id, skill, &rows)
}

/// After a crash: the rows are saved last, so they tell whether it was done.
pub fn recover(app: &App, adoption: &Adoption) -> Result<()> {
    if rows::has_skill(app, &adoption.slug)? { Ok(()) } else { go_back(app, adoption) }
}

/// Undoes `carry_out`, wherever it stopped.
fn go_back(app: &App, adoption: &Adoption) -> Result<()> {
    if files::occupied(&adoption.folder) {
        if places::leads_to(&adoption.place, &adoption.folder) {
            files::remove_link(&adoption.place)?;
        } else if adoption.place.is_dir() {
            // A copy: ours, or the original during a move between disks. The
            // library has the complete files, so it may go if it is the same.
            if files::hash_folder(&adoption.place)? == files::hash_folder(&adoption.folder)? {
                fs::remove_dir_all(&adoption.place)
                    .map_err(|error| Error::io(&adoption.place, error))?;
            }
        }
        // Someone may have put other files there after a crash. Then both stay
        // where they are, and nothing is lost.
        if !files::occupied(&adoption.place) {
            files::move_path(&adoption.folder, &adoption.place)?;
        }
    }
    for link in &adoption.links {
        if files::link_target(&link.path).ok().as_ref() == Some(&link.target) {
            continue;
        }
        if files::is_link(&link.path) {
            files::remove_link(&link.path)?;
        }
        if !files::occupied(&link.path) {
            files::link_folder(&link.target, &link.path)?;
        }
    }
    let new_versions = change::versions_folder(app, &adoption.slug);
    let old_versions = change::versions_folder(app, &adoption.old_id);
    if files::occupied(&new_versions) && !files::occupied(&old_versions) {
        files::move_path(&new_versions, &old_versions)?;
    }
    Ok(())
}
