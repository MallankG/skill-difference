//! Careful file operations. Every feature that changes files uses these.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{Error, Result};

/// Files that systems add by themselves. They are not part of a skill.
const IGNORED: [&str; 3] = [".DS_Store", "Thumbs.db", ".git"];

/// The start of every hidden name we use next to a person's files.
pub const TEMPORARY: &str = ".skill-difference-";

/// A slug is a file name, and most disks allow 255 bytes for one. This leaves
/// room for the hidden names next to it. Japanese letters need 3 bytes each.
const MAX_SLUG_BYTES: usize = 200;

/// The real path, after following every link. Like `fs::canonicalize`, but
/// without the `\\?\` that Windows puts in front: other programs cannot read
/// such a path in a link, and it is not equal to the same path without it.
pub fn canonicalize(path: &Path) -> io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// Like `join`, but with the separators of this system. Our lists write folders
/// as `.claude/skills`. On Windows, `join` would keep that `/`, and then the
/// saved text of a path would not equal the text of the same path elsewhere.
pub fn join(folder: &Path, inside: impl AsRef<Path>) -> PathBuf {
    folder.join(inside).components().collect()
}

/// True when something is at `path`, including a broken link.
pub fn occupied(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Links and, on Windows, junctions.
pub fn is_link(path: &Path) -> bool {
    #[cfg(windows)]
    if junction::exists(path).unwrap_or(false) {
        return true;
    }
    path.is_symlink()
}

pub fn link_target(path: &Path) -> io::Result<PathBuf> {
    #[cfg(windows)]
    if junction::exists(path).unwrap_or(false) {
        return junction::get_target(path).map(|target| dunce::simplified(&target).to_path_buf());
    }
    fs::read_link(path).map(|target| dunce::simplified(&target).to_path_buf())
}

/// Makes `link` lead to the folder `target`.
pub fn link_folder(target: &Path, link: &Path) -> Result<()> {
    create_parent(link)?;
    #[cfg(unix)]
    let made = std::os::unix::fs::symlink(target, link);
    // Windows allows links only in developer mode, but junctions always work.
    #[cfg(windows)]
    let made =
        std::os::windows::fs::symlink_dir(target, link).or_else(|_| create_junction(target, link));
    made.map_err(|error| Error::io(link, error))
}

/// A junction starts as an empty folder. When the second step fails, as it does
/// for a target on another computer, that folder must not stay in the way.
#[cfg(windows)]
fn create_junction(target: &Path, link: &Path) -> io::Result<()> {
    let was_there = occupied(link);
    let made = junction::create(target, link);
    if made.is_err() && !was_there {
        let _ = fs::remove_dir(link);
    }
    made
}

/// Removes a link and never what it leads to. Fails on anything else.
pub fn remove_link(link: &Path) -> Result<()> {
    if !is_link(link) {
        return Err(Error::invalid(format!("{} is not a link.", link.display())));
    }
    // Windows treats a link to a folder as a folder.
    #[cfg(windows)]
    let removed = fs::remove_dir(link).or_else(|_| fs::remove_file(link));
    #[cfg(not(windows))]
    let removed = fs::remove_file(link);
    removed.map_err(|error| Error::io(link, error))
}

/// Copies a folder to a place where nothing exists yet. The copy appears all
/// at once: a half-finished copy is never left at `to`.
///
/// Links inside are copied as links when they stay inside the folder, and are
/// refused when they lead outside it.
pub fn copy_folder(from: &Path, to: &Path) -> Result<()> {
    copy_at_once(from, to, false)
}

/// `everything` also copies system files and `.git`, for when the original is
/// about to be deleted.
fn copy_at_once(from: &Path, to: &Path, everything: bool) -> Result<()> {
    refuse_occupied(to)?;
    let parent = create_parent(to)?;
    let real = |path: &Path| canonicalize(path).map_err(|error| Error::io(path, error));
    if real(parent)?.starts_with(real(from)?) {
        // The copy would contain itself, again and again, until the disk is full.
        return Err(Error::invalid("A folder cannot be copied into itself.")
            .with_details([from.display().to_string()]));
    }
    let temporary = tempfile::Builder::new()
        .prefix(TEMPORARY)
        .tempdir_in(parent)
        .map_err(|error| Error::io(parent, error))?;
    let staged = temporary.path().join("copy");
    copy_into(from, from, &staged, everything)?;
    refuse_occupied(to)?;
    fs::rename(&staged, to).map_err(|error| Error::io(to, error))
}

fn copy_into(root: &Path, from: &Path, to: &Path, everything: bool) -> Result<()> {
    fs::create_dir(to).map_err(|error| Error::io(to, error))?;
    for path in if everything { all_entries(from)? } else { entries(from)? } {
        let target = to.join(path.file_name().expect("entries have names"));
        if is_link(&path) {
            let leads_to = check_link(root, &path)?;
            copy_link(&leads_to, path.is_dir(), &target)?;
        } else if path.is_dir() {
            copy_into(root, &path, &target, everything)?;
        } else if path.is_file() {
            fs::copy(&path, &target).map_err(|error| Error::io(&path, error))?;
        }
        // Sockets, pipes and devices are not part of a skill.
    }
    // A private folder must not come back open to everyone.
    let old = fs::metadata(from).map_err(|error| Error::io(from, error))?.permissions();
    if everything && !old.readonly() {
        fs::set_permissions(to, old).map_err(|error| Error::io(to, error))?;
    }
    Ok(())
}

fn copy_link(leads_to: &Path, is_folder: bool, target: &Path) -> Result<()> {
    #[cfg(unix)]
    let made = {
        let _ = is_folder;
        std::os::unix::fs::symlink(leads_to, target)
    };
    #[cfg(windows)]
    let made = if is_folder {
        std::os::windows::fs::symlink_dir(leads_to, target)
    } else {
        std::os::windows::fs::symlink_file(leads_to, target)
    };
    made.map_err(|error| Error::io(target, error))
}

/// Fails when a link in the folder leads outside it. Such a link would break,
/// or lead somewhere new, if the folder moved.
pub fn refuse_outside_links(folder: &Path) -> Result<()> {
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(next) = waiting.pop() {
        for path in entries(&next)? {
            if is_link(&path) {
                check_link(folder, &path)?;
            } else if path.is_dir() {
                waiting.push(path);
            }
        }
    }
    Ok(())
}

/// Returns where a link leads, or an error when that is outside `root`.
fn check_link(root: &Path, link: &Path) -> Result<PathBuf> {
    let leads_to = link_target(link).map_err(|error| Error::io(link, error))?;
    if !stays_inside(root, link, &leads_to) {
        return Err(Error::invalid(format!(
            "{} is a link that leads outside the skill.",
            link.display()
        )));
    }
    Ok(leads_to)
}

/// Works on the text of the paths, so it is also right for broken links.
fn stays_inside(root: &Path, link: &Path, leads_to: &Path) -> bool {
    if leads_to.is_absolute() {
        return false;
    }
    let folder = link.parent().expect("a link has a parent");
    let mut depth = folder.strip_prefix(root).map_or(0, |inside| inside.components().count());
    for part in leads_to.components() {
        match part {
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
            Component::ParentDir if depth > 0 => depth -= 1,
            _ => return false,
        }
    }
    true
}

/// Moves a file, folder or link to a place where nothing exists yet.
pub fn move_path(from: &Path, to: &Path) -> Result<()> {
    refuse_occupied(to)?;
    create_parent(to)?;
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        // Another disk: copy first, and delete only after the copy worked.
        Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
            copy_at_once(from, to, true)?;
            let removed = remove_moved(from, to);
            if removed.is_err() {
                // The original is still whole, so our copy is not needed.
                fs::remove_dir_all(to).map_err(|error| Error::io(to, error))?;
            }
            removed
        }
        Err(error) => Err(Error::io(from, error)),
    }
}

/// Deletes the original after a move to another disk. The rename comes first:
/// it works completely or not at all, so a failure never leaves half a folder.
fn remove_moved(from: &Path, copy: &Path) -> Result<()> {
    if hash_folder(from)? != hash_folder(copy)? {
        return Err(Error::conflict(format!(
            "{} changed while it was being moved. Nothing was deleted.",
            from.display()
        )));
    }
    let parent = create_parent(from)?;
    let doomed = tempfile::Builder::new()
        .prefix(TEMPORARY)
        .tempdir_in(parent)
        .map_err(|error| Error::io(parent, error))?;
    // Dropping `doomed` at the end deletes it with everything inside.
    fs::rename(from, doomed.path().join("old")).map_err(|error| Error::io(from, error))
}

/// Replaces a file in one step, so a crash never leaves half a file. Keeps the
/// old permissions, and follows a link to the file it leads to.
pub fn write_file(path: &Path, content: &[u8]) -> Result<()> {
    let real = if occupied(path) {
        canonicalize(path).map_err(|error| Error::io(path, error))?
    } else {
        path.to_path_buf()
    };
    let parent = create_parent(&real)?;
    let mut temporary =
        tempfile::NamedTempFile::new_in(parent).map_err(|error| Error::io(parent, error))?;
    temporary
        .write_all(content)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| Error::io(&real, error))?;
    if let Ok(old) = fs::metadata(&real) {
        fs::set_permissions(temporary.path(), old.permissions())
            .map_err(|error| Error::io(&real, error))?;
    }
    temporary.persist(&real).map_err(|error| Error::io(&real, error.error))?;
    Ok(())
}

/// A fingerprint of a folder's names and contents. Two folders with the same
/// fingerprint hold the same skill.
pub fn hash_folder(folder: &Path) -> Result<String> {
    let mut hasher = Sha256::new();
    hash_into(folder, "", &mut hasher)?;
    Ok(hasher.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

fn hash_into(folder: &Path, prefix: &str, hasher: &mut Sha256) -> Result<()> {
    for path in entries(folder)? {
        let name = path.file_name().expect("entries have names").to_string_lossy();
        let name = format!("{prefix}{name}");
        // Lengths come before contents, so two different folders can never
        // produce the same stream of bytes.
        if is_link(&path) {
            let target = link_target(&path).map_err(|error| Error::io(&path, error))?;
            let target = target.to_string_lossy().replace('\\', "/");
            hasher.update(format!("link {} {name} {} {target}", name.len(), target.len()));
        } else if path.is_dir() {
            hash_into(&path, &format!("{name}/"), hasher)?;
        } else if path.is_file() {
            let mut file = fs::File::open(&path).map_err(|error| Error::io(&path, error))?;
            let size = file.metadata().map_err(|error| Error::io(&path, error))?.len();
            hasher.update(format!("file {} {name} {size} ", name.len()));
            let mut buffer = [0; 64 * 1024];
            loop {
                match file.read(&mut buffer).map_err(|error| Error::io(&path, error))? {
                    0 => break,
                    count => hasher.update(&buffer[..count]),
                }
            }
        }
    }
    Ok(())
}

/// The entries of a folder in a fixed order, without system files.
pub fn entries(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = all_entries(folder)?;
    paths.retain(|path| !is_ignored(path));
    Ok(paths)
}

/// Upper case does not count: macOS and Windows would open `.GIT` as `.git`,
/// and a strange `.git` folder can make Git run commands.
fn is_ignored(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    IGNORED.iter().any(|ignored| name.eq_ignore_ascii_case(ignored))
}

/// Every entry of a folder in a fixed order, also system files and `.git`.
pub fn all_entries(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| Error::io(folder, error))? {
        paths.push(entry.map_err(|error| Error::io(folder, error))?.path());
    }
    paths.sort();
    Ok(paths)
}

/// Turns any text into a safe folder name, or `None` when nothing is left.
pub fn slug(text: &str) -> Option<String> {
    let mut slug = String::new();
    for character in text.trim().chars() {
        if character.is_alphanumeric() || character == '_' || character == '.' {
            slug.extend(character.to_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let mut slug: String = slug.trim_matches(['-', '.']).chars().take(80).collect();
    slug.truncate(slug.floor_char_boundary(MAX_SLUG_BYTES));
    let slug = slug.trim_end_matches(['-', '.']).to_string();
    // Windows cannot use these names, whatever their ending.
    let stem = slug.split('.').next().unwrap_or_default();
    let reserved = matches!(stem, "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    match (slug.is_empty(), reserved) {
        (true, _) => None,
        (_, true) => Some(format!("skill-{slug}")),
        _ => Some(slug),
    }
}

pub fn refuse_occupied(path: &Path) -> Result<()> {
    if occupied(path) {
        return Err(Error::conflict("Something is already there.")
            .with_details([path.display().to_string()]));
    }
    Ok(())
}

fn create_parent(path: &Path) -> Result<&Path> {
    let parent = path
        .parent()
        .ok_or_else(|| Error::invalid(format!("{} has no parent folder.", path.display())))?;
    fs::create_dir_all(parent).map_err(|error| Error::io(parent, error))?;
    Ok(parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Code;

    fn sample(folder: &Path) -> PathBuf {
        let skill = folder.join("skill");
        fs::create_dir_all(skill.join("scripts")).unwrap();
        fs::write(skill.join("SKILL.md"), "hello").unwrap();
        fs::write(skill.join("scripts/run.sh"), "echo hi").unwrap();
        skill
    }

    #[test]
    fn a_copy_has_the_same_hash_and_an_edit_changes_it() {
        let folder = tempfile::tempdir().unwrap();
        let skill = sample(folder.path());
        let copy = folder.path().join("copy");
        copy_folder(&skill, &copy).unwrap();
        fs::write(copy.join(".DS_Store"), "x").unwrap();
        assert_eq!(hash_folder(&skill).unwrap(), hash_folder(&copy).unwrap());
        fs::write(copy.join("SKILL.md"), "changed").unwrap();
        assert_ne!(hash_folder(&skill).unwrap(), hash_folder(&copy).unwrap());
    }

    #[test]
    fn never_overwrites() {
        let folder = tempfile::tempdir().unwrap();
        let skill = sample(folder.path());
        let taken = folder.path().join("taken");
        fs::create_dir(&taken).unwrap();
        assert_eq!(copy_folder(&skill, &taken).unwrap_err().code, Code::Conflict);
        assert_eq!(move_path(&skill, &taken).unwrap_err().code, Code::Conflict);
        assert!(skill.join("SKILL.md").exists());
    }

    #[test]
    fn write_file_replaces_the_content() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/b.json");
        write_file(&path, b"one").unwrap();
        write_file(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn slugs_are_safe_folder_names() {
        assert_eq!(slug("PDF Tools!").as_deref(), Some("pdf-tools"));
        assert_eq!(slug("../../etc").as_deref(), Some("etc"));
        assert_eq!(slug("CON").as_deref(), Some("skill-con"));
        assert_eq!(slug("..."), None);
        assert_eq!(slug("日本語").as_deref(), Some("日本語"));
    }

    #[test]
    fn long_names_leave_room_for_our_own() {
        let long = slug(&"語".repeat(100)).unwrap();
        assert!(long.len() <= MAX_SLUG_BYTES && long.chars().count() > 60);
        assert_eq!(slug(&long), Some(long));
    }

    #[test]
    fn a_folder_is_never_copied_into_itself() {
        let folder = tempfile::tempdir().unwrap();
        let skill = sample(folder.path());
        let error = copy_folder(&skill, &skill.join("scripts/copy")).unwrap_err();
        assert_eq!(error.code, Code::Invalid);
        assert_eq!(fs::read_dir(skill.join("scripts")).unwrap().count(), 1);
    }

    #[test]
    fn a_hidden_git_folder_is_left_out_however_it_is_written() {
        let folder = tempfile::tempdir().unwrap();
        let skill = sample(folder.path());
        fs::create_dir(skill.join(".GIT")).unwrap();
        fs::write(skill.join(".GIT/config"), "[core]\nfsmonitor = evil").unwrap();
        copy_folder(&skill, &folder.path().join("copy")).unwrap();
        assert!(!folder.path().join("copy/.GIT").exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_that_leave_the_skill_are_refused() {
        use std::os::unix::fs::symlink;
        let folder = tempfile::tempdir().unwrap();
        let skill = sample(folder.path());
        symlink("../SKILL.md", skill.join("scripts/inside")).unwrap();
        copy_folder(&skill, &folder.path().join("ok")).unwrap();
        symlink("../../secret", skill.join("scripts/outside")).unwrap();
        assert!(copy_folder(&skill, &folder.path().join("bad")).is_err());
        assert!(!folder.path().join("bad").exists());
    }

    #[test]
    fn removing_a_link_keeps_its_target() {
        let folder = tempfile::tempdir().unwrap();
        let skill = sample(folder.path());
        let link = folder.path().join("deep/link");
        link_folder(&skill, &link).unwrap();
        assert!(is_link(&link) && link.join("SKILL.md").exists());
        remove_link(&link).unwrap();
        assert!(!occupied(&link) && skill.join("SKILL.md").exists());
        assert!(remove_link(&skill).is_err());
    }
}
