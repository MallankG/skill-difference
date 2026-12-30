//! Skills this tool manages, and the places they were put.

//!
//! Each file in `library/` holds one job. Public functions take the write lock
//! and then call private helpers, because the lock cannot be taken twice.

mod adopt;
mod change;
mod deploy;
mod move_library;
mod places;
mod remove;
mod rows;
mod take_out;
mod unfinished;

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::app::{App, now};
use crate::error::{Error, Result};
use crate::parked::{self, Kind, Parked};
use crate::{files, scan};

pub use adopt::adopt;
pub use change::{edit_file, path_inside, replace, restore_version, versions};
pub use deploy::{deploy, plan_deploy, undeploy};
pub use move_library::move_library;
pub(crate) use places::{Reader, readers, readers_of};
pub use remove::{
    Plan, broken_links, delete, plan_delete, remove_broken_links, skill_ids, switch_off, switch_on,
    undo,
};
pub use take_out::{plan_take_out, take_out};

use places::{State, real_folder, real_place};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Local,
    Archive,
    Git,
    SkillsSh,
}

/// Where a library skill came from, so it can be updated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub kind: SourceKind,
    /// A repository address, or a local path.
    pub url: Option<String>,
    /// Branch or tag.
    pub reference: Option<String>,
    /// Folder inside the repository.
    pub subpath: Option<String>,
    /// The exact commit that is installed.
    pub revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibrarySkill {
    /// The folder name in the library. Unique.
    pub slug: String,
    pub path: PathBuf,
    pub content_hash: String,
    pub source: Source,
    /// unknown | current | available | gone | error
    pub update_status: String,
    pub update_detail: Option<String>,
    pub checked_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// An agent's global folder, or its folder inside one project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub agent_id: String,
    #[serde(default)]
    pub project_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Link,
    Copy,
}

/// Things the person has agreed to. All false means "ask me first".
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Confirm {
    /// Other agents read the same folder and are affected too.
    pub shared: bool,
    /// Files the person edited will be moved to the trash or replaced.
    pub edited: bool,
    /// The new version of a skill has risks that the old one did not have.
    pub danger: bool,
}

/// What `replace` did to the copies and links agents use.
#[derive(Debug, Default, Serialize)]
pub struct Replaced {
    /// Copies that stay on the old version: the person edited them, or they
    /// could not be written.
    pub kept_copies: Vec<PathBuf>,
}

/// One place a library skill was put.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deployment {
    pub slug: String,
    pub agent_id: String,
    pub project_id: Option<String>,
    pub path: PathBuf,
    pub mode: Mode,
    /// The content we copied, to notice later edits.
    pub content_hash: String,
    /// The skill is still there. False when someone removed it by hand.
    pub present: bool,
}

/// An older state of a skill that can be brought back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub at: String,
    /// update | edit | restore
    pub reason: String,
    pub content_hash: String,
}

/// Where the skill with a given id is on disk.
#[derive(Debug, Clone, Serialize)]
pub struct Located {
    pub id: String,
    pub name: String,
    /// Set for library skills.
    pub slug: Option<String>,
    /// Where the files really are.
    pub path: PathBuf,
    /// Every place agents find it: links, copies we made and real folders. The
    /// library folder itself is not in this list.
    pub locations: Vec<PathBuf>,
    /// Installed agents that can use it now.
    pub agents: Vec<String>,
}

/// The id of a skill outside the library. It depends only on the real path.
pub fn disk_id(path: &Path) -> String {
    let real = files::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let hash = Sha256::digest(real.to_string_lossy().as_bytes());
    let digits: String = hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    format!("disk:{digits}")
}

/// The id of a library skill.
pub fn library_id(slug: &str) -> String {
    format!("lib:{slug}")
}

/// Copies the skill folder `from` into the library. Puts it in no agent.
/// Fails with `Conflict` when the name is taken.
pub fn install(app: &App, from: &Path, name: Option<&str>, source: Source) -> Result<LibrarySkill> {
    let _lock = unfinished::begin(app)?;
    let from = files::canonicalize(from).map_err(|error| Error::io(from, error))?;
    require_skill_file(&from)?;
    let slug = free_slug(app, &from, name)?;
    refuse_library_inside(app, &from)?;

    let folder = app.library()?.join(&slug);
    let hash = files::hash_folder(&from)?;
    // A crash between copying and saving leaves the right files with no row.
    let left_over = files::occupied(&folder);
    if left_over && !has_content(&folder, &hash) {
        return Err(Error::conflict("Something is already in the library under this name.")
            .with_details([folder.display().to_string()]));
    }
    if !left_over {
        files::copy_folder(&from, &folder)?;
    }
    let skill = new_skill(slug, folder, hash, source);
    if let Err(error) = rows::add_skill(app, &skill) {
        if !left_over {
            let _ = fs::remove_dir_all(&skill.path);
        }
        return Err(error);
    }
    note(app, "install", &skill.slug);
    Ok(skill)
}

pub fn list(app: &App) -> Result<Vec<LibrarySkill>> {
    unfinished::recover_if_free(app);
    rows::skills(app)
}

pub fn get(app: &App, slug: &str) -> Result<LibrarySkill> {
    unfinished::recover_if_free(app);
    rows::skill(app, slug)
}

/// Changes where updates come from. `None` means there is no such place.
pub fn set_source(app: &App, slug: &str, source: Option<Source>) -> Result<()> {
    let _lock = unfinished::begin(app)?;
    let mut skill = rows::skill(app, slug)?;
    skill.source = source.unwrap_or_else(no_source);
    skill.update_status = "unknown".to_string();
    skill.update_detail = None;
    skill.checked_at = None;
    rows::save_skill(app, &skill)?;
    note(app, "set_source", slug);
    Ok(())
}

/// Every place library skills were put, and whether they are still there.
pub fn deployments(app: &App) -> Result<Vec<Deployment>> {
    unfinished::recover_if_free(app);
    let library = app.library()?;
    let mut rows = rows::deployments(app)?;
    for row in &mut rows {
        row.present = match row.mode {
            Mode::Link => places::leads_to(&row.path, &library.join(&row.slug)),
            Mode::Copy => row.path.is_dir(),
        };
    }
    Ok(rows)
}

/// Copies a skill into `folder`, for sharing it. Returns the new folder.
pub fn export(app: &App, id: &str, folder: &Path) -> Result<PathBuf> {
    let _lock = unfinished::begin(app)?;
    let skill = locate(app, id)?;
    let real = real_folder(folder);
    if real.starts_with(real_folder(&skill.path)) {
        return Err(Error::invalid("Choose a folder outside the skill itself."));
    }
    let folder_name = skill.path.file_name().unwrap_or(skill.name.as_ref());
    let to = real.join(folder_name);
    files::copy_folder(&skill.path, &to)?;
    note(app, "export", &skill.name);
    Ok(to)
}

/// Finds a skill by its id. Looks at the disk each time, because people move
/// things around.
pub fn locate(app: &App, id: &str) -> Result<Located> {
    locate_in(app, id, &scan::scan_app(app)?)
}

/// Like `locate`, for many skills: one look at the disk is enough for all.
fn locate_in(app: &App, id: &str, report: &scan::Report) -> Result<Located> {
    let slug = id.strip_prefix("lib:");
    let wanted = match slug {
        Some(slug) => Some(real_folder(&rows::skill(app, slug)?.path)),
        None => None,
    };
    let found = report.skills.iter().find(|skill| match &wanted {
        Some(path) => skill.path == *path,
        None => skill.id == id,
    });

    if let (None, Some(skill)) = (slug, found) {
        refuse_library_skill(app, &skill.path)?;
    }

    let mut located = match (slug, found) {
        (Some(slug), found) => Located {
            id: id.to_string(),
            name: slug.to_string(),
            slug: Some(slug.to_string()),
            path: rows::skill(app, slug)?.path,
            agents: found.as_ref().map(|skill| skill.agents.clone()).unwrap_or_default(),
            locations: found.map(paths_of).unwrap_or_default(),
        },
        (None, Some(skill)) => Located {
            id: id.to_string(),
            name: skill.name.clone(),
            slug: None,
            path: skill.path.clone(),
            locations: paths_of(skill),
            agents: skill.agents.clone(),
        },
        (None, None) if off_entry(app, id)?.is_some() => return Err(is_off_error(id)),
        (None, None) => return Err(Error::not_found("That skill is no longer there.")),
    };
    if let Some(slug) = slug {
        add_recorded_places(app, slug, &mut located)?;
    }
    keep_each_place_once(&mut located);
    Ok(located)
}

/// A library skill also has rows. An action that takes it for a skill on disk
/// would forget those.
fn refuse_library_skill(app: &App, path: &Path) -> Result<()> {
    let skills = rows::skills(app)?;
    match skills.iter().find(|skill| real_folder(&skill.path) == path) {
        Some(skill) => Err(Error::invalid("This skill is in the library. Use its library id.")
            .with_details([library_id(&skill.slug)])),
        None => Ok(()),
    }
}

/// Copies are separate folders to the scanner, and projects may not be scanned,
/// so the recorded places are added too.
fn add_recorded_places(app: &App, slug: &str, located: &mut Located) -> Result<()> {
    let readers = places::readers(app)?;
    for row in rows::deployments_of(app, slug)? {
        if places::state(&row, &located.path) == State::Missing {
            continue;
        }
        for reader in places::readers_of(&readers, &row.path) {
            if reader.installed && !located.agents.contains(&reader.agent_id) {
                located.agents.push(reader.agent_id.clone());
            }
        }
        located.locations.push(row.path);
    }
    Ok(())
}

/// Two agents can reach one folder by different paths, when one agent's folder
/// is a link to the other's.
fn keep_each_place_once(located: &mut Located) {
    let mut seen = Vec::new();
    if located.slug.is_some() {
        seen.push(real_place(&located.path));
    }
    located.locations.retain(|path| {
        let place = real_place(path);
        let is_new = !seen.contains(&place);
        seen.push(place);
        is_new
    });
}

fn paths_of(skill: &scan::Skill) -> Vec<PathBuf> {
    skill.locations.iter().map(|location| location.path.clone()).collect()
}

/// The "switched off" entry that holds this skill, if there is one.
fn off_entry(app: &App, id: &str) -> Result<Option<Parked>> {
    let all = parked::list(app, Kind::Off)?;
    Ok(all.into_iter().find(|parked| skill_ids(parked).iter().any(|known| known == id)))
}

fn is_off_error(name: &str) -> Error {
    // The id of a disk skill means nothing to a person.
    let name = match name.strip_prefix("lib:") {
        None if name.starts_with("disk:") => "This skill",
        slug => slug.unwrap_or(name),
    };
    Error::conflict(format!("{name} is switched off. Switch it on first."))
}

fn require_skill_file(folder: &Path) -> Result<()> {
    if folder.join("SKILL.md").is_file() || folder.join("skill.md").is_file() {
        return Ok(());
    }
    Err(Error::invalid(format!("{} has no SKILL.md file.", folder.display())))
}

/// Copying a folder into something inside itself would never end.
fn refuse_library_inside(app: &App, folder: &Path) -> Result<()> {
    if real_folder(&app.library()?).starts_with(real_folder(folder)) {
        return Err(Error::invalid("This folder contains the library itself."));
    }
    Ok(())
}

/// The library name for a folder, or `Conflict` when it is taken.
fn free_slug(app: &App, folder: &Path, name: Option<&str>) -> Result<String> {
    let folder_name = folder.file_name().unwrap_or_default().to_string_lossy();
    let slug = files::slug(name.unwrap_or(&folder_name))
        .ok_or_else(|| Error::invalid("This skill needs a name with letters or digits."))?;
    if rows::has_skill(app, &slug)? {
        return Err(Error::conflict(format!("The library already has a skill called {slug}."))
            .with_details([slug]));
    }
    Ok(slug)
}

fn new_skill(slug: String, path: PathBuf, content_hash: String, source: Source) -> LibrarySkill {
    let now = now();
    LibrarySkill {
        slug,
        path,
        content_hash,
        source,
        update_status: "unknown".to_string(),
        update_detail: None,
        checked_at: None,
        created_at: now.clone(),
        updated_at: now,
    }
}

fn no_source() -> Source {
    Source { kind: SourceKind::Local, url: None, reference: None, subpath: None, revision: None }
}

/// True when `folder` is a real folder with exactly this content.
fn has_content(folder: &Path, hash: &str) -> bool {
    !files::is_link(folder)
        && folder.is_dir()
        && files::hash_folder(folder).is_ok_and(|found| found == hash)
}

/// Adds to the activity log. The action itself already worked, so a failure
/// here must not look like a failure of the action.
fn note(app: &App, action: &str, detail: &str) {
    let _ = app.record(action, detail);
}
