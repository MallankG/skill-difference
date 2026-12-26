//! Changing a skill's files: updates, edits and older versions.

use std::fs;
use std::path::{Component, Path, PathBuf};

use super::places::{State, state};
use super::unfinished::{self, Work, beside};
use super::{
    Located, Mode, Replaced, Source, Version, locate, note, refuse_library_inside, remove,
    require_skill_file, rows,
};
use crate::app::{App, now, random_id};
use crate::error::{Error, Result};
use crate::files;

/// How many old versions to keep of each skill.
const KEPT_VERSIONS: usize = 20;

/// Swaps a library skill's files for the ones in `from`, after saving the old
/// files as a version. `reason` is `update`, `edit` or `restore`.
pub fn replace(
    app: &App,
    slug: &str,
    from: &Path,
    source: Source,
    reason: &str,
) -> Result<Replaced> {
    let _lock = unfinished::begin(app)?;
    let replaced = replace_files(app, slug, from, source, reason)?;
    note(app, reason, slug);
    Ok(replaced)
}

/// The saved versions of a skill, newest first. Takes a slug or an id.
pub fn versions(app: &App, slug: &str) -> Result<Vec<Version>> {
    rows::versions(app, rows::version_key(slug))
}

/// Brings an older version back. The present files become a version too, so
/// this can be undone in the same way. Takes a slug or an id.
pub fn restore_version(app: &App, slug: &str, version_id: &str) -> Result<Replaced> {
    let _lock = unfinished::begin(app)?;
    let key = rows::version_key(slug);
    // Looking the version up also stops ids such as `../..`.
    let version = rows::versions(app, key)?
        .into_iter()
        .find(|version| version.id == version_id)
        .ok_or_else(|| Error::not_found("That version is no longer stored."))?;
    let from = versions_folder(app, key).join(&version.id);

    if key.starts_with("disk:") {
        let skill = locate(app, key)?;
        remove::refuse_plugin(&skill.path)?;
        save_version(app, key, &skill.path, "restore")?;
        swap_in(app, &from, &skill.path)?;
        forget_old_versions(app, key);
        note(app, "restore", &skill.name);
        return Ok(Replaced::default());
    }
    let mut source = rows::skill(app, key)?.source;
    // These files are not the ones from the installed commit any more.
    source.revision = None;
    let replaced = replace_files(app, key, &from, source, "restore")?;
    note(app, "restore", key);
    Ok(replaced)
}

/// Changes or adds one text file in a skill. `expected_hash` is the content
/// hash of the whole skill when the person opened it. Returns the new hash and
/// the copies that were left alone.
pub fn edit_file(
    app: &App,
    id: &str,
    relative_path: &str,
    text: &str,
    expected_hash: &str,
) -> Result<(String, Vec<PathBuf>)> {
    let _lock = unfinished::begin(app)?;
    let skill = locate(app, id)?;
    remove::refuse_plugin(&skill.path)?;
    let file = path_inside(&skill.path, relative_path)?;
    if files::hash_folder(&skill.path)? != expected_hash {
        return Err(Error::conflict(
            "This skill changed since you opened it. Open it again, then repeat your edit.",
        ));
    }

    let kept_copies = match &skill.slug {
        Some(slug) => edit_library_skill(app, slug, &skill, relative_path, text)?,
        None => {
            save_version(app, id, &skill.path, "edit")?;
            files::write_file(&file, text.as_bytes())?;
            forget_old_versions(app, id);
            Vec::new()
        }
    };
    note(app, "edit", &skill.name);
    Ok((files::hash_folder(&skill.path)?, kept_copies))
}

fn edit_library_skill(
    app: &App,
    slug: &str,
    skill: &Located,
    relative_path: &str,
    text: &str,
) -> Result<Vec<PathBuf>> {
    let temporary = tempfile::Builder::new()
        .prefix("edit-")
        .tempdir_in(&app.data)
        .map_err(|error| Error::io(&app.data, error))?;
    let edited = temporary.path().join(slug);
    files::copy_folder(&skill.path, &edited)?;
    files::write_file(&path_inside(&edited, relative_path)?, text.as_bytes())?;
    let source = rows::skill(app, slug)?.source;
    Ok(replace_files(app, slug, &edited, source, "edit")?.kept_copies)
}

/// Turns a path from the page into a real one. Refuses everything that could
/// lead out of the skill.
pub fn path_inside(skill: &Path, relative_path: &str) -> Result<PathBuf> {
    let refused = || Error::invalid(format!("{relative_path} is not a file inside this skill."));
    let relative = Path::new(relative_path);
    let is_plain = relative.components().all(|part| match part {
        // A changed `.git` folder could make Git run commands.
        // Windows ignores dots and spaces at the end of a name.
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            !name.trim_end_matches(['.', ' ']).eq_ignore_ascii_case(".git")
        }
        _ => false,
    });
    if relative_path.is_empty() || !is_plain {
        return Err(refused());
    }

    let path = skill.join(relative);
    let real_skill = files::canonicalize(skill).map_err(|error| Error::io(skill, error))?;
    // The file may be new. Then its nearest existing parent decides.
    let existing = path.ancestors().find(|part| files::occupied(part)).unwrap_or(skill);
    // This also fails for a broken link, which could lead anywhere.
    let real = files::canonicalize(existing).map_err(|_| refused())?;
    if !real.starts_with(&real_skill) || path.is_dir() {
        return Err(refused());
    }
    Ok(path)
}

/// The work behind `replace`. The caller holds the write lock.
fn replace_files(
    app: &App,
    slug: &str,
    from: &Path,
    source: Source,
    reason: &str,
) -> Result<Replaced> {
    let mut skill = rows::skill(app, slug)?;
    require_skill_file(from)?;
    refuse_library_inside(app, from)?;
    let folder = skill.path.clone();
    let new_hash = files::hash_folder(from)?;
    let old_hash = if folder.is_dir() { Some(files::hash_folder(&folder)?) } else { None };

    // Decide which copies are edited while the old library files still exist.
    let copies = Copies::find(app, slug, &folder)?;

    let changed = old_hash.as_ref() != Some(&new_hash);
    let mut saved = None;
    if changed {
        if old_hash.is_some() {
            saved = Some(save_version(app, slug, &folder, reason)?);
        }
        if let Err(error) = swap_in(app, from, &folder) {
            if let Some(version) = &saved {
                forget_version(app, slug, &version.id);
            }
            return Err(error);
        }
    }

    skill.content_hash = new_hash.clone();
    skill.source = source;
    skill.updated_at = now();
    match reason {
        "update" => {
            skill.update_status = "current".to_string();
            skill.update_detail = None;
        }
        "restore" => {
            skill.update_status = "unknown".to_string();
            skill.update_detail = None;
        }
        _ => {}
    }
    if let Err(error) = rows::save_skill(app, &skill) {
        if let Some(version) = saved {
            swap_in(app, &versions_folder(app, slug).join(&version.id), &folder)?;
        }
        return Err(error);
    }

    let replaced = copies.refresh(app, &folder, &new_hash)?;
    forget_old_versions(app, slug);
    Ok(replaced)
}

/// The copies of one library skill, sorted by whether the person edited them.
pub struct Copies {
    slug: String,
    unedited: Vec<PathBuf>,
    edited: Vec<PathBuf>,
}

impl Copies {
    pub fn find(app: &App, slug: &str, library: &Path) -> Result<Self> {
        let mut copies = Self { slug: slug.to_string(), unedited: Vec::new(), edited: Vec::new() };
        for row in rows::deployments_of(app, slug)? {
            // Links always show the library's files, so they need nothing.
            if row.mode == Mode::Link || files::is_link(&row.path) {
                continue;
            }
            let list = match state(&row, library) {
                State::Missing => continue,
                State::Ours => &mut copies.unedited,
                State::Changed => &mut copies.edited,
            };
            if !list.contains(&row.path) {
                list.push(row.path);
            }
        }
        Ok(copies)
    }

    /// Gives the unedited copies the library's present files.
    pub fn refresh(self, app: &App, library: &Path, new_hash: &str) -> Result<Replaced> {
        let mut kept_copies = self.edited;
        for path in self.unedited {
            let is_new = files::hash_folder(&path).is_ok_and(|hash| hash == new_hash);
            // The library itself is already changed. One copy that cannot be
            // written must not undo that, so it is reported instead.
            if !is_new && swap_in(app, library, &path).is_err() {
                kept_copies.push(path);
                continue;
            }
            let mut rows = rows::deployments_of(app, &self.slug)?;
            rows.retain(|row| row.path == path);
            for row in &mut rows {
                row.content_hash = new_hash.to_string();
            }
            rows::save_deployments(app, &rows)?;
        }
        Ok(Replaced { kept_copies })
    }
}

/// Exchanges the folder at `place` for a copy of `from`.
///
/// The new files are prepared next to it. Then two renames do the exchange, so
/// `place` never holds half of each. After a crash between the renames,
/// `settle` brings the old folder back.
fn swap_in(app: &App, from: &Path, place: &Path) -> Result<()> {
    unfinished::write_down(app, &Work::Swap(place.to_path_buf()))?;
    let swapped = exchange(from, place);
    // Also right after a failure: it puts the old folder back.
    settle(place)?;
    unfinished::finished(app)?;
    swapped
}

fn exchange(from: &Path, place: &Path) -> Result<()> {
    settle(place)?;
    let (new, old) = (beside(place, "new"), beside(place, "old"));
    files::copy_folder(from, &new)?;
    if files::occupied(place) {
        fs::rename(place, &old).map_err(|error| Error::io(place, error))?;
    }
    fs::rename(&new, place).map_err(|error| Error::io(place, error))
}

/// Cleans up after `exchange`, wherever it stopped.
pub fn settle(place: &Path) -> Result<()> {
    let (new, old) = (beside(place, "new"), beside(place, "old"));
    if files::occupied(&old) {
        if files::occupied(place) {
            keep_git_history(&old, place)?;
            // A leftover that cannot be deleted now is only in the way later.
            let _ = fs::remove_dir_all(&old);
        } else {
            fs::rename(&old, place).map_err(|error| Error::io(&old, error))?;
        }
    }
    if files::occupied(&new) {
        let _ = fs::remove_dir_all(&new);
    }
    Ok(())
}

/// The old files are saved as a version. Only Git histories are not part of a
/// version, so they move to the same place in the new folder. A skill can also
/// hold other repositories in its subfolders.
fn keep_git_history(old: &Path, new: &Path) -> Result<()> {
    if files::is_link(old) {
        return Ok(()); // What a link leads to is not ours to change.
    }
    for path in files::all_entries(old)? {
        let target = new.join(path.file_name().unwrap_or_default());
        if path.file_name() == Some(".git".as_ref()) {
            if !files::occupied(&target) {
                fs::create_dir_all(new).map_err(|error| Error::io(new, error))?;
                fs::rename(&path, &target).map_err(|error| Error::io(&path, error))?;
            }
        } else if path.is_dir() {
            keep_git_history(&path, &target)?;
        }
    }
    Ok(())
}

/// Where the versions of a skill are. A `:` is not allowed in Windows names.
pub fn versions_folder(app: &App, key: &str) -> PathBuf {
    app.data.join("versions").join(key.replace(':', "-"))
}

/// Copies the present files to the versions.
fn save_version(app: &App, key: &str, folder: &Path, reason: &str) -> Result<Version> {
    let version = Version {
        id: random_id(),
        at: now(),
        reason: reason.to_string(),
        content_hash: files::hash_folder(folder)?,
    };
    let copy = versions_folder(app, key).join(&version.id);
    files::copy_folder(folder, &copy)?;
    if let Err(error) = rows::add_version(app, key, &version) {
        let _ = fs::remove_dir_all(&copy);
        return Err(error);
    }
    Ok(version)
}

/// Runs last, because one of the old versions may be the one being restored.
/// A failure only means that an old version stays a little longer.
fn forget_old_versions(app: &App, key: &str) {
    let versions = rows::versions(app, key).unwrap_or_default();
    for version in versions.iter().skip(KEPT_VERSIONS) {
        forget_version(app, key, &version.id);
    }
}

fn forget_version(app: &App, key: &str, id: &str) {
    if rows::remove_version(app, id).is_ok() {
        let _ = fs::remove_dir_all(versions_folder(app, key).join(id));
    }
}

/// Brings copies up to date after a switched-off skill is switched on again:
/// the library may have changed in the meantime.
pub fn refresh_after_switch_on(app: &App, slug: &str) -> Result<()> {
    if !rows::has_skill(app, slug)? {
        return Ok(());
    }
    let folder = super::places::library_folder(app, slug)?;
    let hash = files::hash_folder(&folder)?;
    Copies::find(app, slug, &folder)?.refresh(app, &folder, &hash)?;
    Ok(())
}
