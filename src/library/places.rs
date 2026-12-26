//! Which folder belongs to which agent, and what is in it now.

use std::fs;
use std::path::{Path, PathBuf};

use super::{Deployment, Mode, Target, has_content, rows};
use crate::agents::{self, Agent};
use crate::app::App;
use crate::error::{Code, Error, Result};
use crate::files;

/// An agent that reads skills from a folder. Agents often share folders.
pub struct Reader {
    pub agent_id: String,
    pub name: String,
    pub installed: bool,
    pub project_id: Option<String>,
    /// The real folder, after following links.
    pub root: PathBuf,
}

impl Reader {
    pub fn is_target(&self, target: &Target) -> bool {
        self.agent_id == target.agent_id && self.project_id == target.project_id
    }
}

/// Every pair of agent and folder, for home and for all projects.
pub fn readers(app: &App) -> Result<Vec<Reader>> {
    let projects = rows::projects(app)?;
    let mut readers = Vec::new();
    for agent in agents::active(app)? {
        let installed = agent.is_installed(&app.home);
        let mut add = |project_id: Option<String>, root: &Path| {
            readers.push(Reader {
                agent_id: agent.id.clone(),
                name: agent.name.clone(),
                installed,
                project_id,
                root: real_folder(root),
            });
        };
        for root in agent.skill_roots(&app.home) {
            add(None, &root);
        }
        // A linked folder belongs to no known agent.
        for project in projects.iter().filter(|project| !project.linked) {
            if let Some(folder) = &agent.project_dir {
                add(Some(project.id.clone()), &files::join(&project.path, folder));
            }
        }
    }
    Ok(readers)
}

/// The readers that find a skill at `path`.
pub fn readers_of<'a>(readers: &'a [Reader], path: &Path) -> impl Iterator<Item = &'a Reader> {
    let place = real_place(path);
    readers.iter().filter(move |reader| place != reader.root && place.starts_with(&reader.root))
}

/// The skills folder that a target means.
pub fn target_folder(app: &App, agents: &[Agent], target: &Target) -> Result<PathBuf> {
    let agent = agents.iter().find(|agent| agent.id == target.agent_id).ok_or_else(|| {
        Error::not_found(format!("There is no agent called {}.", target.agent_id))
    })?;
    let Some(project_id) = &target.project_id else {
        return agent
            .skill_roots(&app.home)
            .into_iter()
            .next()
            .ok_or_else(|| Error::not_found(format!("{} has no skills folder.", agent.name)));
    };

    let project = rows::projects(app)?
        .into_iter()
        .find(|project| project.id == *project_id)
        .ok_or_else(|| Error::not_found("That project is not in the list."))?;
    if !project.path.is_dir() {
        return Err(Error::not_found(format!("{} is not there.", project.path.display())));
    }
    if project.linked {
        return Ok(project.path);
    }
    let folder = agent.project_dir.as_ref().ok_or_else(|| {
        let message = format!("{} has no skills folder inside projects.", agent.name);
        Error::new(Code::Unsupported, message)
    })?;
    Ok(files::join(&project.path, folder))
}

/// Antigravity is reported not to follow links in projects, and on macOS not
/// in its global folder either.
pub fn needs_copy(agent_id: &str, project_id: Option<&str>) -> bool {
    agent_id == "antigravity" && (project_id.is_some() || cfg!(target_os = "macos"))
}

/// The mode asked for, or else the one in the settings.
pub fn chosen_mode(app: &App, mode: Option<Mode>) -> Result<Mode> {
    if let Some(mode) = mode {
        return Ok(mode);
    }
    Ok(if app.setting("mode")?.as_deref() == Some("copy") { Mode::Copy } else { Mode::Link })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Missing,
    /// What we put there, unchanged.
    Ours,
    /// The person edited it or put something else there.
    Changed,
}

/// Compares a place with what we put there. `library` is the library's folder
/// for the same skill.
pub fn state(row: &Deployment, library: &Path) -> State {
    if !files::occupied(&row.path) {
        return State::Missing;
    }
    let ours = if files::is_link(&row.path) {
        leads_to(&row.path, library)
    } else {
        // Equal to the library also counts: nothing would be lost.
        has_content(&row.path, &row.content_hash)
            || files::hash_folder(library).is_ok_and(|hash| has_content(&row.path, &hash))
    };
    if ours { State::Ours } else { State::Changed }
}

/// True when `path` is a link that ends at the folder `target`. When the target
/// is missing, the text of the link decides.
pub fn leads_to(path: &Path, target: &Path) -> bool {
    if !files::is_link(path) {
        return false;
    }
    match (files::canonicalize(path), files::canonicalize(target)) {
        (Ok(found), Ok(wanted)) => found == wanted,
        _ => files::link_target(path).is_ok_and(|found| found == target),
    }
}

/// Follows links as far as the folder exists.
pub fn real_folder(path: &Path) -> PathBuf {
    files::canonicalize(path).unwrap_or_else(|_| real_place(path))
}

/// Follows links in the parent folders, but not in the last part. Two paths
/// with the same real place are the same file, folder or link.
pub fn real_place(path: &Path) -> PathBuf {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };
    let parent = real_folder(parent);
    let place = parent.join(name);
    if !files::occupied(&place) {
        return place;
    }
    // On macOS and Windows, `pdf` also opens a folder called `PDF`.
    let entries = files::all_entries(&parent).unwrap_or_default();
    as_written(&entries, &place).cloned().unwrap_or(place)
}

/// The entry that `place` opens: the same name, or else the same name with
/// other upper and lower case.
fn as_written<'a>(entries: &'a [PathBuf], place: &Path) -> Option<&'a PathBuf> {
    let lower = |path: &Path| path.to_string_lossy().to_lowercase();
    entries
        .iter()
        .find(|entry| *entry == place)
        .or_else(|| entries.iter().find(|entry| lower(entry) == lower(place)))
}

/// Something we just made, with enough detail to take it back.
pub struct Made {
    path: PathBuf,
    /// Parent folders that did not exist before, deepest first.
    new_folders: Vec<PathBuf>,
    pub mode: Mode,
}

/// Puts a library skill at an empty place. Uses a copy when links fail, for
/// example on some network drives.
pub fn put(library: &Path, path: &Path, mode: Mode) -> Result<Made> {
    files::refuse_occupied(path)?;
    let new_folders = missing_parents(path);
    let mut made = Made { path: path.to_path_buf(), new_folders, mode };
    if mode == Mode::Link && files::link_folder(library, path).is_ok() {
        return Ok(made);
    }
    made.mode = Mode::Copy;
    match files::copy_folder(library, path) {
        Ok(()) => Ok(made),
        Err(error) => {
            remove_empty(&made.new_folders);
            Err(error)
        }
    }
}

/// Removes things `put` made a moment ago, the newest first.
pub fn take_back(made: &[Made]) {
    for made in made.iter().rev() {
        // This runs because something already failed. That first error is the
        // useful one, so errors here are not reported.
        let _ = match made.mode {
            Mode::Link => files::remove_link(&made.path),
            Mode::Copy => fs::remove_dir_all(&made.path).map_err(|e| Error::io(&made.path, e)),
        };
        remove_empty(&made.new_folders);
    }
}

fn missing_parents(path: &Path) -> Vec<PathBuf> {
    path.ancestors()
        .skip(1)
        .take_while(|folder| !files::occupied(folder))
        .map(Path::to_path_buf)
        .collect()
}

/// An empty agent folder left behind would make the agent look installed.
fn remove_empty(folders: &[PathBuf]) {
    for folder in folders {
        // Fails on a folder with something in it, which is what we want.
        let _ = fs::remove_dir(folder);
    }
}

/// A project folder the person added.
pub struct Project {
    pub id: String,
    pub path: PathBuf,
    /// The path is itself a skills folder.
    pub linked: bool,
}

/// The library's folder for a skill, with a clear message when it is gone.
pub fn library_folder(app: &App, slug: &str) -> Result<PathBuf> {
    let folder = rows::skill(app, slug)?.path;
    if folder.is_dir() {
        return Ok(folder);
    }
    Err(Error::not_found(format!("The library files of {slug} are missing."))
        .with_details([folder.display().to_string()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_other_letters_is_the_same_place_only_without_an_exact_one() {
        let entries = ["/s/PDF", "/s/word"].map(PathBuf::from);
        let found = |path: &str| as_written(&entries, Path::new(path));
        assert_eq!(found("/s/pdf"), Some(&entries[0]));
        assert_eq!(found("/s/other"), None);
        let entries = ["/s/PDF", "/s/pdf"].map(PathBuf::from);
        assert_eq!(as_written(&entries, Path::new("/s/pdf")), Some(&entries[1]));
    }
}
