//! Project folders, and the skills inside them.
//!
//! This file keeps the list of projects. [`skills`] compares their skills with
//! the library, and [`sync`] copies skills between the two.

mod skills;
mod sync;

use std::collections::{BTreeSet, VecDeque};
use std::path::{Path, PathBuf};

use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::agents;
use crate::app::App;
use crate::error::{Error, Result};
use crate::files;
use crate::organize::{clean_name, new_order};

pub use skills::{ProjectSkill, Status};
pub use sync::{pull, push};

const MAX_NAME: usize = 80;
/// How many folders below the starting folder `find` looks.
const MAX_FIND_DEPTH: usize = 4;
/// `find` stops after this many folders, so a huge disk cannot keep it busy.
const MAX_FIND_FOLDERS: usize = 2_000;
/// Big folders that never hold a person's projects. Hidden ones are skipped too.
const SKIPPED_FOLDERS: [&str; 3] = ["node_modules", "target", "Library"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// A project with folders such as `.claude/skills` inside.
    #[default]
    Project,
    /// A folder that directly holds skills.
    Linked,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Project => "project",
            Kind::Linked => "linked",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub kind: Kind,
    /// False when the folder was moved or deleted. We never create it again.
    pub exists: bool,
    pub skills: Vec<ProjectSkill>,
}

/// Every project with its skills, in the person's order.
pub fn list(app: &App) -> Result<Vec<Project>> {
    let mut projects = saved(app)?;
    for project in &mut projects {
        project.skills = skills::list(app, project)?;
    }
    Ok(projects)
}

/// Remembers a project folder and returns its id. Changes nothing inside it.
pub fn add(app: &App, path: &Path, kind: Kind, name: Option<&str>) -> Result<String> {
    let path = existing_folder(app, path)?;
    // Home itself is full of global skills, and folders around it are not
    // projects either.
    if app.home.starts_with(&path) {
        return Err(Error::invalid("Your home folder cannot be a project. Choose one inside it."));
    }
    if agents::is_ours(app, &path)? {
        return Err(Error::invalid("That folder belongs to Skill Difference. Choose another one."));
    }
    if saved(app)?.iter().any(|project| project.path == path) {
        return Err(Error::conflict("That project is already in the list.")
            .with_details([path.display().to_string()]));
    }
    let name = match name {
        Some(name) => clean_name(name, MAX_NAME)?,
        None => folder_name(&path),
    };

    let id = id_of(&path)?;
    app.db().execute(
        "INSERT INTO projects (id, name, path, kind, position)
         VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(position) + 1, 0) FROM projects))",
        params![id, name, text(&path)?, kind.as_str()],
    )?;
    Ok(id)
}

/// The same folder always gets the same id, so a project that is added again
/// finds the links we put there before.
fn id_of(path: &Path) -> Result<String> {
    let hash = Sha256::digest(text(path)?);
    Ok(hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect())
}

/// Finds folders below `folder` that hold skills for any agent and are not in
/// the list yet. Only looks.
pub fn find(app: &App, folder: &Path) -> Result<Vec<PathBuf>> {
    let start = existing_folder(app, folder)?;
    let skill_folders: BTreeSet<String> =
        agents::active(app)?.into_iter().filter_map(|agent| agent.project_dir).collect();
    let added: BTreeSet<PathBuf> = saved(app)?.into_iter().map(|project| project.path).collect();

    let mut found = Vec::new();
    for folder in folders_below(start) {
        let has_skills = skill_folders.iter().any(|inside| folder.join(inside).is_dir());
        if has_skills && !added.contains(&folder) && !app.home.starts_with(&folder) {
            found.push(folder);
        }
    }
    found.sort();
    Ok(found)
}

/// Forgets a project. Its folder and every skill in it stay.
///
/// The rows about links stay too. Deleting a library skill later must still
/// find its links, or it would leave broken ones behind.
pub fn remove(app: &App, id: &str) -> Result<()> {
    // Deploying takes the same lock, so it cannot add rows for this project
    // while it is being forgotten.
    let _lock = app.write_lock()?;
    find_saved(app, id)?;
    let mut db = app.db();
    let saving = db.transaction()?;
    saving.execute("DELETE FROM deployments WHERE project_id = ?1 AND mode <> 'link'", [id])?;
    saving.execute("DELETE FROM projects WHERE id = ?1", [id])?;
    saving.commit()?;
    Ok(())
}

/// Changes only the name shown in the list.
pub fn rename(app: &App, id: &str, name: &str) -> Result<()> {
    let name = clean_name(name, MAX_NAME)?;
    find_saved(app, id)?;
    app.db().execute("UPDATE projects SET name = ?2 WHERE id = ?1", [id, &name])?;
    Ok(())
}

/// Puts projects in this order. Projects that are not named follow after them.
pub fn order(app: &App, ids: &[String]) -> Result<()> {
    let current: Vec<String> = saved(app)?.into_iter().map(|project| project.id).collect();
    let ids = new_order(&current, ids)?;
    let mut db = app.db();
    let saving = db.transaction()?;
    for (position, id) in (0_i64..).zip(&ids) {
        saving.execute("UPDATE projects SET position = ?2 WHERE id = ?1", params![id, position])?;
    }
    saving.commit()?;
    Ok(())
}

/// Every project as `scan::scan_projects` wants it: id, path, and whether the
/// path is itself a skills folder.
pub fn folders(app: &App) -> Result<Vec<(String, PathBuf, bool)>> {
    let projects = saved(app)?.into_iter();
    Ok(projects.map(|project| (project.id, project.path, project.kind == Kind::Linked)).collect())
}

/// The saved list, without looking for skills.
fn saved(app: &App) -> Result<Vec<Project>> {
    let db = app.db();
    let mut query =
        db.prepare("SELECT id, name, path, kind FROM projects ORDER BY position, name")?;
    let projects = query.query_map([], |row| {
        let path = PathBuf::from(row.get::<_, String>(2)?);
        let is_linked = row.get::<_, String>(3)? == Kind::Linked.as_str();
        Ok(Project {
            id: row.get(0)?,
            name: row.get(1)?,
            exists: path.is_dir(),
            path,
            kind: if is_linked { Kind::Linked } else { Kind::Project },
            skills: Vec::new(),
        })
    })?;
    Ok(projects.collect::<rusqlite::Result<_>>()?)
}

pub(crate) fn find_saved(app: &App, id: &str) -> Result<Project> {
    saved(app)?
        .into_iter()
        .find(|project| project.id == id)
        .ok_or_else(|| Error::not_found("That project is not in the list."))
}

/// The real path of a folder the person typed or chose.
fn existing_folder(app: &App, path: &Path) -> Result<PathBuf> {
    let path = agents::expand(&app.home, text(path)?);
    let real = files::canonicalize(&path).map_err(|error| Error::io(&path, error))?;
    if !real.is_dir() {
        return Err(Error::invalid(format!("{} is not a folder.", path.display())));
    }
    Ok(real)
}

/// Paths are saved as text. Refusing the rare ones that are not text is safer
/// than saving a changed path that leads somewhere else.
fn text(path: &Path) -> Result<&str> {
    path.to_str().ok_or_else(|| {
        Error::invalid(format!("{} has characters that cannot be saved.", path.display()))
    })
}

fn folder_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// `start` and the folders below it, nearest first. A queue instead of
/// recursion means the limit cuts off the deepest folders, not whole projects.
fn folders_below(start: PathBuf) -> Vec<PathBuf> {
    let mut waiting = VecDeque::from([(start, 0)]);
    let mut folders = Vec::new();
    while let Some((folder, depth)) = waiting.pop_front() {
        if folders.len() == MAX_FIND_FOLDERS {
            break;
        }
        if depth < MAX_FIND_DEPTH {
            // Folders we may not read are left out: there is nothing to add.
            for path in files::entries(&folder).unwrap_or_default() {
                if is_worth_looking(&path) {
                    waiting.push_back((path, depth + 1));
                }
            }
        }
        folders.push(folder);
    }
    folders
}

fn is_worth_looking(path: &Path) -> bool {
    let name = folder_name(path);
    !name.starts_with('.')
        && !SKIPPED_FOLDERS.contains(&name.as_str())
        && !files::is_link(path)
        && path.is_dir()
}
