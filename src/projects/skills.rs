//! Finds the skills in a project and compares them with the library.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::{Kind, Project, folder_name};
use crate::agents;
use crate::app::App;
use crate::error::Result;
use crate::{files, metadata};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectSkill {
    pub name: String,
    pub path: PathBuf,
    /// Installed agents that read this skill inside the project.
    pub agents: Vec<String>,
    /// The library skill it belongs to.
    pub slug: Option<String>,
    pub status: Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The library has no such skill.
    ProjectOnly,
    Same,
    /// Only the project's copy changed.
    ProjectNewer,
    /// Only the library's copy changed.
    LibraryNewer,
    /// Both changed, or we do not know which one did.
    BothChanged,
}

/// What we know about the library while comparing one project.
struct Library {
    folder: PathBuf,
    slugs: BTreeSet<String>,
    /// The skills we put in this project, by path.
    placed: BTreeMap<PathBuf, Placed>,
}

struct Placed {
    slug: String,
    content_hash: String,
}

/// The skills in one project, sorted by path. Only reads.
pub(super) fn list(app: &App, project: &Project) -> Result<Vec<ProjectSkill>> {
    let library = read_library(app, &project.id)?;
    let mut skills = Vec::new();
    for (path, agents) in find_skills(app, project)? {
        let slug = library.slug_for(&path);
        let status = match &slug {
            Some(slug) => library.compare(&path, slug),
            None => Status::ProjectOnly,
        };
        let name = read_name(&path).unwrap_or_else(|| folder_name(&path));
        skills.push(ProjectSkill { name, path, agents, slug, status });
    }
    Ok(skills)
}

fn read_library(app: &App, project_id: &str) -> Result<Library> {
    let folder = agents::real_path(&app.library()?);
    let db = app.db();
    let slugs = db
        .prepare("SELECT slug FROM library")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let placed = db
        .prepare("SELECT path, slug, content_hash FROM deployments WHERE project_id = ?1")?
        .query_map([project_id], |row| {
            let path = PathBuf::from(row.get::<_, String>(0)?);
            Ok((path, Placed { slug: row.get(1)?, content_hash: row.get(2)? }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Library { folder, slugs, placed })
}

impl Library {
    /// The library skill that belongs to the one at `path`: the one it leads
    /// to, else the one we put there, else the one with the same folder name.
    fn slug_for(&self, path: &Path) -> Option<String> {
        self.slug_inside(path)
            .or_else(|| self.placed.get(path).map(|placed| placed.slug.clone()))
            .or_else(|| files::slug(&folder_name(path)))
            .filter(|slug| self.slugs.contains(slug))
    }

    /// Set when `path` is a link into the library.
    fn slug_inside(&self, path: &Path) -> Option<String> {
        let real = files::canonicalize(path).ok()?;
        let inside = real.strip_prefix(&self.folder).ok()?;
        Some(inside.components().next()?.as_os_str().to_string_lossy().into_owned())
    }

    fn compare(&self, path: &Path, slug: &str) -> Status {
        if self.slug_inside(path).is_some() {
            return Status::Same;
        }
        // An unreadable copy has no hash, so it is never called the same.
        let project = files::hash_folder(path).ok();
        let library = files::hash_folder(&self.folder.join(slug)).ok();
        let placed = self.placed.get(path).map(|placed| placed.content_hash.as_str());
        compare(project.as_deref(), library.as_deref(), placed)
    }
}

/// Decides who changed. `placed` is the content when both were last the same.
fn compare(project: Option<&str>, library: Option<&str>, placed: Option<&str>) -> Status {
    if project.is_some() && project == library {
        Status::Same
    } else if placed.is_some() && project == placed {
        Status::LibraryNewer
    } else if placed.is_some() && library == placed {
        Status::ProjectNewer
    } else {
        Status::BothChanged
    }
}

/// Every skill folder in the project, and the installed agents that read it.
fn find_skills(app: &App, project: &Project) -> Result<BTreeMap<PathBuf, Vec<String>>> {
    let mut found: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for (folder, readers) in skill_folders(app, project)? {
        for path in skills_in(&folder, true) {
            let agents = found.entry(path).or_default();
            for reader in &readers {
                if !agents.contains(reader) {
                    agents.push(reader.clone());
                }
            }
        }
    }
    Ok(found)
}

/// The skills folders of a project, each with the installed agents that read
/// it. Several agents often share one.
fn skill_folders(app: &App, project: &Project) -> Result<BTreeMap<PathBuf, Vec<String>>> {
    let mut folders: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    if project.kind == Kind::Linked {
        folders.insert(project.path.clone(), Vec::new());
        return Ok(folders);
    }
    for agent in agents::active(app)? {
        let Some(inside) = &agent.project_dir else { continue };
        let readers = folders.entry(files::join(&project.path, inside)).or_default();
        if agent.is_installed(&app.home) {
            readers.push(agent.id);
        }
    }
    Ok(folders)
}

/// Skills in a folder. With `look_deeper`, also those in a group folder, which
/// is a subfolder that is not a skill itself. Links to groups are not followed.
fn skills_in(folder: &Path, look_deeper: bool) -> Vec<PathBuf> {
    let mut skills = Vec::new();
    // Most projects have only a few of the folders, so a missing one is normal.
    for path in files::entries(folder).unwrap_or_default() {
        if folder_name(&path).starts_with(files::TEMPORARY) {
            continue;
        }
        if skill_file(&path).is_some() {
            skills.push(path);
        } else if look_deeper && path.is_dir() && !files::is_link(&path) {
            skills.extend(skills_in(&path, false));
        }
    }
    skills
}

/// Finds `SKILL.md`, or the older spelling `skill.md`.
fn skill_file(folder: &Path) -> Option<PathBuf> {
    ["SKILL.md", "skill.md"].iter().map(|name| folder.join(name)).find(|path| path.is_file())
}

fn read_name(folder: &Path) -> Option<String> {
    let bytes = fs::read(skill_file(folder)?).ok()?;
    metadata::parse(&String::from_utf8_lossy(&bytes)).name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_placed_content_shows_who_changed() {
        let placed = Some("old");
        assert_eq!(compare(Some("a"), Some("a"), None), Status::Same);
        assert_eq!(compare(Some("new"), Some("old"), placed), Status::ProjectNewer);
        assert_eq!(compare(Some("old"), Some("new"), placed), Status::LibraryNewer);
        assert_eq!(compare(Some("new"), Some("other"), placed), Status::BothChanged);
        assert_eq!(compare(Some("a"), Some("b"), None), Status::BothChanged);
        assert_eq!(compare(None, None, None), Status::BothChanged);
    }
}
