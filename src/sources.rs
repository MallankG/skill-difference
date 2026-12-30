//! Fetches skills from folders, archives and Git repositories.
//!
//! Installing has two steps. `preview` copies everything into our cache and
//! says what is there. `confirm` installs from that copy, so a person gets
//! exactly the files that were checked, even if the source changes meanwhile.

mod address;
mod archive;
pub(crate) mod git;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use address::{Address, GitRequest, Place, Request, allow_local_repositories_for_tests, parse};
pub(crate) use address::{check_reference, check_subpath, expand_home};

use crate::app::{App, random_id};
use crate::error::{Error, Result};
use crate::files;
use crate::library::{self, LibrarySkill, Source, SourceKind};
use crate::metadata;
use crate::parked::{self, Kind};
use crate::safety::{self, Finding};

/// Previews nobody answered are removed after this time.
const KEEP_PREVIEWS: Duration = Duration::from_secs(24 * 60 * 60);
/// Folders that hold downloaded code or history, never skills.
const SKIPPED_FOLDERS: [&str; 2] = [".git", "node_modules"];
const MAX_DEPTH: usize = 10;
/// Stops a search through a whole home folder or disk.
const MAX_FOLDERS: usize = 20_000;

/// What was found, for the person to choose from.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preview {
    pub preview_id: String,
    /// Where it all came from. Its `subpath` is empty: each skill has its own.
    pub source: Source,
    pub skills: Vec<PreviewSkill>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewSkill {
    /// The skill's folder inside the source. Empty when the source is a skill.
    pub subpath: String,
    pub name: String,
    pub description: Option<String>,
    /// The folder name it would get in the library.
    pub slug: String,
    /// The library already has a skill with this slug.
    pub installed: bool,
    pub files: u64,
    pub bytes: u64,
    pub findings: Vec<Finding>,
}

/// A skill the person picked, with a new name if they want one.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Choice {
    pub subpath: String,
    #[serde(default)]
    pub name: Option<String>,
}

/// Skills that were added to a repository since the person used it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RepoNews {
    pub url: String,
    pub new_skills: Vec<RepoSkill>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoSkill {
    pub subpath: String,
    pub name: String,
}

/// What we keep on disk between `preview` and `confirm`.
#[derive(Serialize, Deserialize)]
struct Stored {
    preview: Preview,
    /// Every skill in the source, also those the person did not ask for.
    all: Vec<RepoSkill>,
}

/// Copies everything into the cache and describes the skills. Installs nothing.
pub fn preview(app: &App, text: &str) -> Result<Preview> {
    let request = parse(text)?;
    remove_old_previews(app);

    let id = random_id();
    let folder = previews_folder(app).join(&id);
    fs::create_dir_all(&folder).map_err(|error| Error::io(&folder, error))?;
    let result = stage(app, &request, &folder.join("files"))
        .and_then(|staged| describe(app, id, staged, &folder));
    if result.is_err() {
        // Only our own copy. The first error matters more than this one.
        let _ = fs::remove_dir_all(&folder);
    }
    result
}

/// Installs the chosen skills. If one fails, the others are removed again.
pub fn confirm(app: &App, preview_id: &str, choices: &[Choice]) -> Result<Vec<LibrarySkill>> {
    confirm_and(app, preview_id, choices, |_| Ok(()))
}

/// Like `confirm`, and then does `next`, such as adding the skills to agents.
/// When `next` fails, nothing stays installed and the preview is kept, so the
/// person can choose something else and try again.
pub fn confirm_and(
    app: &App,
    preview_id: &str,
    choices: &[Choice],
    next: impl FnOnce(&[LibrarySkill]) -> Result<()>,
) -> Result<Vec<LibrarySkill>> {
    let install = |from: &Path, name: &str, source| library::install(app, from, Some(name), source);
    confirm_with(app, preview_id, choices, install, next)
}

/// Forgets a preview. Forgetting it twice is fine.
pub fn cancel(app: &App, preview_id: &str) -> Result<()> {
    let folder = preview_folder(app, preview_id)?;
    if !files::occupied(&folder) {
        return Ok(());
    }
    fs::remove_dir_all(&folder).map_err(|error| Error::io(&folder, error))
}

/// Repositories the library uses, with the skills that are new in them.
/// `updates::check` is what notices new skills.
pub fn repos(app: &App) -> Result<Vec<RepoNews>> {
    let db = app.db();
    let mut query = db.prepare(
        "SELECT DISTINCT source_url FROM library
         WHERE source_kind IN ('git', 'skills_sh') AND source_url IS NOT NULL
         ORDER BY source_url",
    )?;
    let urls: Vec<String> =
        query.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;

    let mut query = db.prepare(
        "SELECT subpath, name FROM repo_skills
         WHERE url = ?1 AND dismissed = 0 AND NOT EXISTS (
           SELECT 1 FROM library
           WHERE source_url = url AND COALESCE(source_subpath, '') = subpath)
         ORDER BY subpath",
    )?;
    let mut news = Vec::new();
    for url in urls {
        let new_skills = query
            .query_map([&url], |row| Ok(RepoSkill { subpath: row.get(0)?, name: row.get(1)? }))?
            .collect::<rusqlite::Result<_>>()?;
        news.push(RepoNews { url, new_skills });
    }
    Ok(news)
}

/// Stops showing one skill of a repository as new.
pub fn dismiss(app: &App, url: &str, subpath: &str) -> Result<()> {
    let changed = app.db().execute(
        "UPDATE repo_skills SET dismissed = 1 WHERE url = ?1 AND subpath = ?2",
        [url, subpath],
    )?;
    if changed == 0 {
        return Err(Error::not_found("That skill is not in the list of new skills."));
    }
    Ok(())
}

/// Remembers the skills of a repository. When `seen` is false, skills that were
/// not known yet show up as new.
pub(crate) fn remember_repo(app: &App, url: &str, skills: &[RepoSkill], seen: bool) -> Result<()> {
    let mut db = app.db();
    let change = db.transaction()?;
    for skill in skills {
        change.execute(
            "INSERT INTO repo_skills (url, subpath, name, dismissed) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (url, subpath) DO UPDATE
             SET name = excluded.name, dismissed = MAX(dismissed, excluded.dismissed)",
            params![url, skill.subpath, skill.name, seen],
        )?;
    }
    // Skills that left the repository should not be offered any more.
    let known: Vec<String> = change
        .prepare("SELECT subpath FROM repo_skills WHERE url = ?1")?
        .query_map([url], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for subpath in known {
        if !skills.iter().any(|skill| skill.subpath == subpath) {
            change.execute(
                "DELETE FROM repo_skills WHERE url = ?1 AND subpath = ?2",
                [url, &subpath],
            )?;
        }
    }
    change.commit()?;
    Ok(())
}

// ---- Step one: getting the files ----

/// The files are in the cache, and this is what we know about them.
struct Staged {
    source: Source,
    /// The folders of all skills.
    all: Vec<String>,
    /// The folders of the skills that were asked for.
    wanted: Place,
    /// A name for a skill at the top that does not name itself.
    top_name: String,
}

fn stage(app: &App, request: &Request, into: &Path) -> Result<Staged> {
    match request {
        Request::Folder(path) => stage_folder(&absolute(app, path)?, into),
        Request::Archive(path) => {
            let path = absolute(app, path)?;
            // A folder may have a name that ends in `.skill`.
            if path.is_dir() { stage_folder(&path, into) } else { stage_archive(&path, into) }
        }
        Request::Git(request) => stage_git(app, request, into),
    }
}

fn absolute(app: &App, path: &Path) -> Result<PathBuf> {
    let path = expand_home(path, &app.home);
    std::path::absolute(&path).map_err(|error| Error::io(&path, error))
}

fn stage_folder(folder: &Path, into: &Path) -> Result<Staged> {
    if !folder.is_dir() {
        return Err(Error::not_found(format!("There is no folder at {}.", folder.display())));
    }
    let all = find_skills(folder)?;
    // Copy only the skills. The folder may hold much more.
    for subpath in &all {
        copy_skill(&inside(folder, subpath), &inside(into, subpath))?;
    }
    Ok(Staged {
        source: local_source(SourceKind::Local, folder),
        all,
        wanted: Place::Everything,
        top_name: name_of(folder),
    })
}

/// Copies one skill from this computer, unless it is far too large to be one.
pub(crate) fn copy_skill(from: &Path, to: &Path) -> Result<()> {
    let (_, bytes) = measure(from)?;
    if bytes > archive::LIMITS.bytes {
        return Err(Error::invalid(format!("{} is too large to be a skill.", from.display())));
    }
    files::copy_folder(from, to)
}

fn stage_archive(file: &Path, into: &Path) -> Result<Staged> {
    if !file.is_file() {
        return Err(Error::not_found(format!("There is no file at {}.", file.display())));
    }
    archive::unpack(file, into, archive::LIMITS)?;
    Ok(Staged {
        source: local_source(SourceKind::Archive, file),
        all: find_skills(into)?,
        wanted: Place::Everything,
        top_name: file.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
    })
}

fn local_source(kind: SourceKind, path: &Path) -> Source {
    let url = Some(path.display().to_string());
    Source { kind, url, reference: None, subpath: None, revision: None }
}

fn stage_git(app: &App, request: &GitRequest, into: &Path) -> Result<Staged> {
    let address = &request.address;
    let (reference, wanted) = match &request.place {
        Place::Tree(tree) => {
            let (reference, folder) = git::split_tree(app, address, tree)?;
            check_subpath(&folder)?;
            (Some(reference), Place::Tree(folder))
        }
        other => (None, other.clone()),
    };
    let found = git::resolve(app, address, reference.as_deref())?
        .ok_or_else(|| Error::not_found("The repository is empty."))?;
    let commit = git::download(app, address, &found.name, into)?;
    Ok(Staged {
        source: Source {
            kind: request.kind.clone(),
            url: Some(address.url.clone()),
            reference,
            subpath: None,
            revision: Some(commit),
        },
        all: find_skills(into)?,
        wanted,
        top_name: repository_name(&address.url),
    })
}

fn repository_name(url: &str) -> String {
    let name = url.rsplit(['/', ':']).next().unwrap_or(url);
    name.strip_suffix(".git").unwrap_or(name).to_string()
}

// ---- Step two: describing them ----

fn describe(app: &App, id: String, staged: Staged, folder: &Path) -> Result<Preview> {
    let files_folder = folder.join("files");
    let mut skills = Vec::new();
    for subpath in &staged.all {
        skills.push(read_skill(&files_folder, subpath, &staged.top_name)?);
    }
    let all = skills
        .iter()
        .map(|skill| RepoSkill { subpath: skill.subpath.clone(), name: skill.name.clone() })
        .collect();

    let mut skills = only_wanted(skills, &staged.wanted)?;
    for skill in &mut skills {
        skill.installed = is_installed(app, &skill.slug)?;
        skill.findings = safety::brief(safety::check(&inside(&files_folder, &skill.subpath)));
    }

    let stored = Stored { preview: Preview { preview_id: id, source: staged.source, skills }, all };
    files::write_file(&folder.join("preview.json"), &serde_json::to_vec(&stored)?)?;
    Ok(stored.preview)
}

fn read_skill(root: &Path, subpath: &str, top_name: &str) -> Result<PreviewSkill> {
    let folder = inside(root, subpath);
    let text = skill_file(&folder)
        .map(|path| fs::read(&path).map_err(|error| Error::io(&path, error)))
        .transpose()?
        .unwrap_or_default();
    let header = metadata::parse(&String::from_utf8_lossy(&text));
    let folder_name = subpath.rsplit('/').next().filter(|name| !name.is_empty());
    let name = header.name.unwrap_or_else(|| folder_name.unwrap_or(top_name).to_string());
    let (files, bytes) = measure(&folder)?;
    Ok(PreviewSkill {
        subpath: subpath.to_string(),
        slug: files::slug(&name).unwrap_or_else(|| "skill".into()),
        name,
        description: header.description,
        installed: false,
        files,
        bytes,
        findings: Vec::new(),
    })
}

/// Keeps the skills that were asked for. Explains it when there are none.
fn only_wanted(skills: Vec<PreviewSkill>, wanted: &Place) -> Result<Vec<PreviewSkill>> {
    let names: BTreeSet<String> = skills.iter().map(|skill| skill.name.clone()).collect();
    let skills: Vec<_> = skills.into_iter().filter(|skill| is_wanted(skill, wanted)).collect();
    if !skills.is_empty() {
        return Ok(skills);
    }
    Err(if names.is_empty() {
        Error::not_found("There is no skill here. A skill is a folder with a SKILL.md file.")
    } else {
        Error::not_found("That skill is not here. These are:").with_details(names)
    })
}

fn is_wanted(skill: &PreviewSkill, wanted: &Place) -> bool {
    match wanted {
        Place::Everything => true,
        Place::Tree(folder) => {
            // `Path` compares whole folder names, so `pdf` does not match `pdf2`.
            Path::new(&skill.subpath).starts_with(folder)
        }
        Place::Skill(hint) => {
            let folder_name = skill.subpath.rsplit('/').next().unwrap_or_default();
            skill.subpath == *hint
                || folder_name == hint
                || files::slug(hint).is_some_and(|hint| hint == skill.slug)
        }
    }
}

fn is_installed(app: &App, slug: &str) -> Result<bool> {
    let found = app
        .db()
        .query_row("SELECT 1 FROM library WHERE slug = ?1", [slug], |_| Ok(()))
        .optional()?;
    Ok(found.is_some())
}

// ---- Step three: installing ----

/// A checked choice, ready to install.
struct Planned {
    folder: PathBuf,
    name: String,
    source: Source,
}

/// `install` is passed in so that tests can make it fail.
fn confirm_with(
    app: &App,
    preview_id: &str,
    choices: &[Choice],
    mut install: impl FnMut(&Path, &str, Source) -> Result<LibrarySkill>,
    next: impl FnOnce(&[LibrarySkill]) -> Result<()>,
) -> Result<Vec<LibrarySkill>> {
    let folder = preview_folder(app, preview_id)?;
    let Ok(bytes) = fs::read(folder.join("preview.json")) else {
        return Err(Error::not_found("This preview is no longer there. Please start again."));
    };
    let stored: Stored = serde_json::from_slice(&bytes)?;
    let planned = plan(app, &folder.join("files"), &stored.preview, choices)?;

    let mut done = Vec::new();
    for item in planned {
        match install(&item.folder, &item.name, item.source) {
            Ok(skill) => done.push(skill),
            Err(mut error) => {
                // Keep the preview, so the person can change something and retry.
                error.details.extend(undo(app, &done));
                return Err(error);
            }
        }
    }

    if let Err(mut error) = next(&done) {
        error.details.extend(undo(app, &done));
        return Err(error);
    }

    let source = &stored.preview.source;
    if let (SourceKind::Git | SourceKind::SkillsSh, Some(url)) = (&source.kind, &source.url) {
        remember_repo(app, url, &stored.all, true)?;
    }
    // The skills are installed. A leftover copy is removed after a day.
    let _ = fs::remove_dir_all(&folder);
    Ok(done)
}

/// Checks all choices before anything is installed.
fn plan(app: &App, root: &Path, preview: &Preview, choices: &[Choice]) -> Result<Vec<Planned>> {
    if choices.is_empty() {
        return Err(Error::invalid("Choose at least one skill."));
    }
    let mut slugs = BTreeSet::new();
    let mut taken = Vec::new();
    let mut planned = Vec::new();
    for choice in choices {
        // The path comes from outside. Only use it when we offered it.
        let skill =
            preview.skills.iter().find(|skill| skill.subpath == choice.subpath).ok_or_else(
                || Error::invalid("One of the chosen skills is not in this preview."),
            )?;
        let name = choice.name.as_deref().map(str::trim).unwrap_or(&skill.name);
        let slug = match choice.name {
            Some(_) => files::slug(name)
                .ok_or_else(|| Error::invalid("A name needs at least one letter or digit."))?,
            None => skill.slug.clone(),
        };
        if is_installed(app, &slug)? {
            taken.push(slug.clone());
        }
        if !slugs.insert(slug.clone()) {
            return Err(Error::conflict("Two chosen skills have the same name. Rename one.")
                .with_details([slug]));
        }
        let folder = inside(root, &skill.subpath);
        planned.push(Planned {
            source: skill_source(preview, skill, &folder)?,
            folder,
            name: slug,
        });
    }
    if !taken.is_empty() {
        return Err(
            Error::conflict("The library already has a skill with this name.").with_details(taken)
        );
    }
    Ok(planned)
}

fn skill_source(preview: &Preview, skill: &PreviewSkill, folder: &Path) -> Result<Source> {
    let mut source = preview.source.clone();
    source.subpath = (!skill.subpath.is_empty()).then(|| skill.subpath.clone());
    if source.kind == SourceKind::Local {
        // A folder has no commits. Its fingerprint tells us later if it changed.
        source.revision = Some(files::hash_folder(folder)?);
    }
    Ok(source)
}

/// Removes skills this call has just installed. Returns what could not be
/// removed, as sentences for the person.
fn undo(app: &App, done: &[LibrarySkill]) -> Vec<String> {
    let mut left = Vec::new();
    for skill in done {
        if let Err(error) = remove_new(app, skill) {
            left.push(format!("{} is still in the library: {error}", skill.slug));
        }
    }
    left
}

/// Safe to delete for good: it is a copy made a moment ago, in no agent yet.
fn remove_new(app: &App, skill: &LibrarySkill) -> Result<()> {
    let _lock = app.write_lock()?;
    let paths = [skill.path.clone()];
    let parked = parked::park(app, Kind::Trash, &skill.slug, &paths, Value::Null)?;
    app.db().execute("DELETE FROM library WHERE slug = ?1", [&skill.slug])?;
    parked::delete_forever(app, &parked.id)
}

// ---- Finding skills ----

/// The folders that hold a `SKILL.md`, as paths with `/`, sorted. Does not
/// look inside a skill for more skills and never follows a link.
pub(crate) fn find_skills(root: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut waiting = vec![(root.to_path_buf(), String::new(), 0)];
    let mut looked_at = 0;
    while let Some((folder, subpath, depth)) = waiting.pop() {
        looked_at += 1;
        if looked_at > MAX_FOLDERS {
            return Err(Error::invalid("There are too many folders here. Choose a smaller one."));
        }
        if skill_file(&folder).is_some() {
            found.push(subpath);
            continue;
        }
        let entries = match files::entries(&folder) {
            Ok(entries) => entries,
            // The chosen folder must be readable. Others may be private.
            Err(error) if depth == 0 => return Err(error),
            Err(_) => continue,
        };
        for path in entries {
            let name = name_of(&path);
            let skip = SKIPPED_FOLDERS.contains(&name.as_str()) || files::is_link(&path);
            if depth < MAX_DEPTH && !skip && path.is_dir() {
                let subpath = if subpath.is_empty() { name } else { format!("{subpath}/{name}") };
                waiting.push((path, subpath, depth + 1));
            }
        }
    }
    found.sort();
    Ok(found)
}

/// Does the same as `find_skills` for a list of file names from Git.
pub(crate) fn find_skills_in_names(names: &[String]) -> Vec<RepoSkill> {
    let mut folders: Vec<&str> = names
        .iter()
        .filter_map(|name| match name.rsplit_once('/') {
            Some((folder, "SKILL.md" | "skill.md")) => Some(folder),
            None if matches!(name.as_str(), "SKILL.md" | "skill.md") => Some(""),
            _ => None,
        })
        .filter(|folder| !folder.split('/').any(|part| SKIPPED_FOLDERS.contains(&part)))
        .collect();
    folders.sort();
    folders.dedup();
    let all = folders.clone();
    folders.retain(|folder| {
        !all.iter().any(|other| other != folder && Path::new(folder).starts_with(other))
    });
    folders
        .into_iter()
        .map(|folder| RepoSkill {
            subpath: folder.to_string(),
            name: folder.rsplit('/').next().unwrap_or(folder).to_string(),
        })
        .collect()
}

/// `SKILL.md` or `skill.md`. A link is accepted only when it stays inside, or
/// else a skill could make us read and show a private file.
pub(crate) fn skill_file(folder: &Path) -> Option<PathBuf> {
    let real_folder = files::canonicalize(folder).ok()?;
    ["SKILL.md", "skill.md"].into_iter().map(|name| folder.join(name)).find(|path| {
        files::canonicalize(path).is_ok_and(|real| real.is_file() && real.starts_with(&real_folder))
    })
}

/// Counts files and bytes, without following links.
fn measure(folder: &Path) -> Result<(u64, u64)> {
    let (mut files, mut bytes) = (0, 0);
    for path in files::entries(folder)? {
        let info = fs::symlink_metadata(&path).map_err(|error| Error::io(&path, error))?;
        if files::is_link(&path) {
            continue;
        } else if info.is_dir() {
            let (more_files, more_bytes) = measure(&path)?;
            files += more_files;
            bytes += more_bytes;
        } else {
            files += 1;
            bytes += info.len();
        }
    }
    Ok((files, bytes))
}

/// Joins a checked subpath. Joining an empty one would add a `/` at the end.
pub(crate) fn inside(root: &Path, subpath: &str) -> PathBuf {
    if subpath.is_empty() { root.to_path_buf() } else { root.join(subpath) }
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

// ---- The previews folder ----

fn previews_folder(app: &App) -> PathBuf {
    app.data.join("cache").join("previews")
}

/// The id comes from outside, so it must look exactly like one of ours. An id
/// such as `../..` would lead to another folder.
fn preview_folder(app: &App, id: &str) -> Result<PathBuf> {
    if id.len() != 16 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(Error::invalid("That is not a valid preview."));
    }
    Ok(previews_folder(app).join(id))
}

/// Only tidies our own cache, so problems here must not stop a preview.
fn remove_old_previews(app: &App) {
    for entry in fs::read_dir(previews_folder(app)).into_iter().flatten().flatten() {
        let changed = entry.metadata().and_then(|info| info.modified());
        if changed.is_ok_and(|changed| is_old(changed, SystemTime::now())) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn is_old(changed: SystemTime, now: SystemTime) -> bool {
    now.duration_since(changed).is_ok_and(|age| age > KEEP_PREVIEWS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::now;
    use crate::error::Code;

    fn setup(names: &[&str]) -> (tempfile::TempDir, App, Preview) {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        for name in names {
            let folder = app.home.join("source").join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("SKILL.md"), format!("---\nname: {name}\n---\n")).unwrap();
        }
        let preview = preview(&app, "~/source").unwrap();
        (home, app, preview)
    }

    /// Does what the library does, in the simplest way.
    fn install(app: &App, from: &Path, slug: &str, source: Source) -> Result<LibrarySkill> {
        let path = app.library()?.join(slug);
        files::copy_folder(from, &path)?;
        app.db().execute(
            "INSERT INTO library (slug, content_hash, source_kind, created_at, updated_at)
             VALUES (?1, '', 'local', '', '')",
            [slug],
        )?;
        Ok(LibrarySkill {
            slug: slug.into(),
            path,
            content_hash: String::new(),
            source,
            update_status: "unknown".into(),
            update_detail: None,
            checked_at: None,
            created_at: now(),
            updated_at: now(),
        })
    }

    fn choose(names: &[&str]) -> Vec<Choice> {
        names.iter().map(|name| Choice { subpath: name.to_string(), name: None }).collect()
    }

    #[test]
    fn when_the_third_fails_the_first_two_are_removed() {
        let (_home, app, preview) = setup(&["a", "b", "c"]);
        let mut count = 0;
        let error = confirm_with(
            &app,
            &preview.preview_id,
            &choose(&["a", "b", "c"]),
            |from, name, source| {
                count += 1;
                if count == 3 {
                    Err(Error::invalid("no"))
                } else {
                    install(&app, from, name, source)
                }
            },
            |_| Ok(()),
        )
        .unwrap_err();
        assert_eq!((error.message.as_str(), error.details.len()), ("no", 0));
        assert_eq!(fs::read_dir(app.library().unwrap()).unwrap().count(), 0);
        assert!(!is_installed(&app, "a").unwrap());
        assert!(parked::list(&app, Kind::Trash).unwrap().is_empty());

        // The preview is still there for another try.
        let again = confirm(&app, &preview.preview_id, &choose(&["a"]));
        assert_eq!(again.unwrap()[0].source.subpath.as_deref(), Some("a"));
        assert!(!preview_folder(&app, &preview.preview_id).unwrap().exists());
    }

    #[test]
    fn choices_are_checked_before_anything_is_installed() {
        let (_home, app, preview) = setup(&["a", "b"]);
        install(&app, &app.home.join("source/a"), "a", preview.source.clone()).unwrap();
        let rename =
            |subpath: &str, name: &str| Choice { subpath: subpath.into(), name: Some(name.into()) };
        for (choices, code) in [
            (vec![], Code::Invalid),
            (choose(&["../a"]), Code::Invalid),
            (choose(&["b", "a"]), Code::Conflict),
            (vec![rename("a", "x"), rename("b", "X")], Code::Conflict),
            (vec![rename("b", "...")], Code::Invalid),
        ] {
            let never = |_: &Path, _: &str, _| panic!("nothing may be installed");
            let result = confirm_with(&app, &preview.preview_id, &choices, never, |_| Ok(()));
            assert_eq!(result.unwrap_err().code, code);
        }
    }

    #[test]
    fn when_the_next_step_fails_nothing_stays_installed() {
        let (_home, app, preview) = setup(&["a", "b"]);
        let choices = choose(&["a", "b"]);
        let no = |_: &[LibrarySkill]| Err(Error::conflict("taken"));
        let error = confirm_and(&app, &preview.preview_id, &choices, no).unwrap_err();
        assert_eq!((error.code, error.details.len()), (Code::Conflict, 0));
        assert!(library::list(&app).unwrap().is_empty());
        assert_eq!(confirm(&app, &preview.preview_id, &choices).unwrap().len(), 2);
    }

    #[test]
    fn preview_ids_cannot_be_paths() {
        let (_home, app, _preview) = setup(&["a"]);
        for id in ["", "..", "../../library", "0123456789abcde/", "0123456789abcdeg"] {
            assert_eq!(cancel(&app, id).unwrap_err().code, Code::Invalid, "{id}");
        }
        assert!(cancel(&app, "0123456789abcdef").is_ok());
    }

    #[test]
    fn previews_get_old_after_a_day() {
        let now = SystemTime::now();
        assert!(!is_old(now - Duration::from_secs(3600), now));
        assert!(is_old(now - Duration::from_secs(25 * 3600), now));
    }

    #[test]
    fn names_from_git_follow_the_same_rules() {
        let names = [
            "skills/pdf/SKILL.md",
            "skills/pdf/examples/x/SKILL.md",
            "node_modules/a/SKILL.md",
            "docs/skill.md",
            "README.md",
        ];
        let names: Vec<String> = names.iter().map(|name| name.to_string()).collect();
        let found: Vec<String> =
            find_skills_in_names(&names).into_iter().map(|skill| skill.subpath).collect();
        assert_eq!(found, ["docs", "skills/pdf"]);
        assert_eq!(find_skills_in_names(&["SKILL.md".into(), "a/SKILL.md".into()]).len(), 1);
    }

    #[test]
    fn new_skills_are_noticed_once() {
        let (_home, app, _preview) = setup(&["a"]);
        let url = "https://github.com/a/b";
        app.db()
            .execute(
                "INSERT INTO library (slug, content_hash, source_kind, source_url, source_subpath,
                   created_at, updated_at) VALUES ('one', '', 'git', ?1, 'one', '', '')",
                [url],
            )
            .unwrap();
        let skill = |name: &str| RepoSkill { subpath: name.into(), name: name.into() };
        remember_repo(&app, url, &[skill("one"), skill("two")], true).unwrap();
        assert!(repos(&app).unwrap()[0].new_skills.is_empty());
        remember_repo(&app, url, &[skill("one"), skill("two"), skill("three")], false).unwrap();
        assert_eq!(repos(&app).unwrap()[0].new_skills, [skill("three")]);
        dismiss(&app, url, "three").unwrap();
        assert!(repos(&app).unwrap()[0].new_skills.is_empty());
        assert_eq!(dismiss(&app, url, "nope").unwrap_err().code, Code::NotFound);
    }
}
