//! Checks for and applies new versions of library skills.
//!
//! A check only looks. It never changes or deletes a skill, also when the skill
//! is gone from its source. An update is made only after the person has seen
//! which of their own changes it would replace.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use similar::TextDiff;
use tempfile::TempDir;

use crate::app::{App, now};
use crate::error::{Code, Error, Need, Result};
use crate::files;
use crate::library::{self, Confirm, LibrarySkill, Source, SourceKind};
use crate::safety::{self, Finding, Level};
use crate::sources::{self, Address, Place, Request, git, inside};

/// Differences are shown for this many files. Others are only named.
const MAX_DIFFS: usize = 200;
const MAX_DIFF_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Has no source that can be checked.
    Unknown,
    Current,
    Available,
    /// No longer in its source. The library keeps it.
    Gone,
    Error,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Unknown => "unknown",
            Status::Current => "current",
            Status::Available => "available",
            Status::Gone => "gone",
            Status::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Checked {
    pub slug: String,
    pub status: Status,
    pub detail: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UpdatePreview {
    pub changes: Vec<FileChange>,
    /// Files the person changed or added that the update would replace.
    pub loses: Vec<String>,
    /// What the safety check says about the new version.
    pub findings: Vec<Finding>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileChange {
    pub path: String,
    pub kind: ChangeKind,
    /// Missing for files that are not text, or when there is too much to show.
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Updated,
    Current,
    NeedsConfirmation,
    Error,
}

#[derive(Debug, Serialize)]
pub struct Applied {
    pub slug: String,
    pub status: Outcome,
    pub detail: Option<String>,
    /// With `NeedsConfirmation`: what the person has to agree to.
    pub needs: Vec<Need>,
    /// Copies in agents that the person edited. They stay on the old version.
    pub kept_copies: Vec<PathBuf>,
}

// ---- Checking ----

/// What a check learned about one skill.
#[derive(Debug)]
struct State {
    status: Status,
    detail: Option<String>,
}

impl State {
    fn new(status: Status) -> Self {
        Self { status, detail: None }
    }

    fn with(status: Status, detail: impl Into<String>) -> Self {
        Self { status, detail: Some(detail.into()) }
    }
}

/// Looks for new versions of these skills, or of all skills.
pub fn check(app: &App, slugs: Option<&[String]>) -> Result<Vec<Checked>> {
    let skills = match slugs {
        Some(slugs) => {
            slugs.iter().map(|slug| library::get(app, slug)).collect::<Result<Vec<_>>>()?
        }
        None => library::list(app)?,
    };
    check_skills(app, &skills)
}

#[doc(hidden)]
pub fn check_skills(app: &App, skills: &[LibrarySkill]) -> Result<Vec<Checked>> {
    // Skills from the same repository are checked together, with one question.
    let mut repositories: BTreeMap<(&str, Option<&str>), Vec<&LibrarySkill>> = BTreeMap::new();
    let mut results: HashMap<&str, Result<State>> = HashMap::new();
    for skill in skills {
        match (&skill.source.kind, &skill.source.url) {
            (SourceKind::Git | SourceKind::SkillsSh, Some(url)) => {
                let key = (url.as_str(), skill.source.reference.as_deref());
                repositories.entry(key).or_default().push(skill);
            }
            (SourceKind::Local, Some(_)) => {
                results.insert(&skill.slug, check_local(app, skill));
            }
            _ => {
                let why = "Its source cannot be checked for updates.";
                results.insert(&skill.slug, Ok(State::with(Status::Unknown, why)));
            }
        }
    }
    for ((url, reference), group) in repositories {
        results.extend(check_repository(app, url, reference, &group));
    }

    let mut checked = Vec::new();
    for skill in skills {
        let Some(result) = results.remove(skill.slug.as_str()) else { continue };
        let state = match result {
            Ok(state) => {
                save(app, &skill.slug, &state)?;
                state
            }
            Err(error) => {
                save_failure(app, &skill.slug, &error.message)?;
                State::with(Status::Error, error.message)
            }
        };
        checked.push(Checked {
            slug: skill.slug.clone(),
            status: state.status,
            detail: state.detail,
        });
    }
    Ok(checked)
}

fn save(app: &App, slug: &str, state: &State) -> Result<()> {
    app.db().execute(
        "UPDATE library SET update_status = ?2, update_detail = ?3, checked_at = ?4
         WHERE slug = ?1",
        params![slug, state.status.as_str(), state.detail, now()],
    )?;
    Ok(())
}

/// A failed check says nothing new about the skill, so what we knew before
/// stays: an update found yesterday is still there without a network today.
fn save_failure(app: &App, slug: &str, message: &str) -> Result<()> {
    app.db().execute(
        "UPDATE library SET
           update_status = CASE update_status WHEN 'unknown' THEN 'error' ELSE update_status END,
           update_detail = ?2, checked_at = ?3
         WHERE slug = ?1",
        params![slug, message, now()],
    )?;
    Ok(())
}

fn check_local(app: &App, skill: &LibrarySkill) -> Result<State> {
    let folder = local_folder(app, &skill.source)?;
    // An adopted skill can have the library itself as its old place.
    if is_same_folder(&folder, &skill.path) {
        return Ok(State::new(Status::Current));
    }
    if sources::skill_file(&folder).is_none() {
        return Ok(State::with(Status::Gone, "Its folder is no longer there."));
    }
    let changed = is_new_content(skill, &files::hash_folder(&folder)?);
    Ok(if changed {
        State::with(Status::Available, "Its folder has changed.")
    } else {
        State::new(Status::Current)
    })
}

/// For a skill from a folder, `revision` is the fingerprint the folder had. It
/// stays the same when the library copy is edited. The library can also have the
/// new files already, for example after copying them to or from a project.
fn is_new_content(skill: &LibrarySkill, hash: &str) -> bool {
    skill.source.revision.as_deref() != Some(hash) && skill.content_hash != hash
}

fn is_same_folder(one: &Path, other: &Path) -> bool {
    matches!((files::canonicalize(one), files::canonicalize(other)), (Ok(one), Ok(other)) if one == other)
}

fn local_folder(app: &App, source: &Source) -> Result<PathBuf> {
    let url = source.url.as_deref().ok_or_else(no_source)?;
    let subpath = checked_subpath(source)?;
    Ok(inside(&sources::expand_home(Path::new(url), &app.home), subpath))
}

fn no_source() -> Error {
    Error::new(Code::Unsupported, "This skill has no source that can be updated from.")
}

fn checked_subpath(source: &Source) -> Result<&str> {
    let subpath = source.subpath.as_deref().unwrap_or_default();
    sources::check_subpath(subpath)?;
    Ok(subpath)
}

/// Reads the saved address again, with the same checks as something typed. The
/// saved data may have been changed, or come from a backup.
fn address_of(url: &str) -> Result<Address> {
    match sources::parse(url)? {
        Request::Git(git) if git.place == Place::Everything => Ok(git.address),
        _ => Err(Error::invalid(
            "Use the address of the repository. The branch and folder have their own fields.",
        )),
    }
}

fn check_repository<'a>(
    app: &App,
    url: &str,
    reference: Option<&str>,
    skills: &[&'a LibrarySkill],
) -> Vec<(&'a str, Result<State>)> {
    match Repository::open(app, url, reference, skills) {
        Ok(Some(mut repository)) => {
            skills.iter().map(|skill| (skill.slug.as_str(), repository.check(skill))).collect()
        }
        Ok(None) => {
            let state = || State::with(Status::Gone, "Its branch is no longer in the repository.");
            skills.iter().map(|skill| (skill.slug.as_str(), Ok(state()))).collect()
        }
        Err(error) => skills
            .iter()
            .map(|skill| (skill.slug.as_str(), Err(Error::new(error.code, &error.message))))
            .collect(),
    }
}

/// A repository during a check. Holds lists of files, not the files.
struct Repository<'a> {
    app: &'a App,
    address: Address,
    remote: git::RemoteRef,
    /// `None` when every skill is already at the newest commit.
    trees: Option<Trees>,
}

struct Trees {
    folder: TempDir,
    names: HashSet<String>,
    /// Older commits we asked for, and whether the server still had them.
    older: HashMap<String, bool>,
}

impl<'a> Repository<'a> {
    fn open(
        app: &'a App,
        url: &str,
        reference: Option<&str>,
        skills: &[&LibrarySkill],
    ) -> Result<Option<Self>> {
        let address = address_of(url)?;
        let Some(remote) = git::resolve(app, &address, reference)? else { return Ok(None) };
        let is_new = |skill: &&LibrarySkill| skill.source.revision.as_ref() != Some(&remote.commit);
        let trees = if skills.iter().any(is_new) {
            let folder = work_folder(app)?;
            git::download_trees(app, &address, &remote.name, folder.path())?;
            let names = git::file_names(app, folder.path(), &remote.commit)?;
            notice_new_skills(app, url, &names)?;
            Some(Trees { folder, names: names.into_iter().collect(), older: HashMap::new() })
        } else {
            None
        };
        Ok(Some(Self { app, address, remote, trees }))
    }

    fn check(&mut self, skill: &LibrarySkill) -> Result<State> {
        let Some(trees) = &mut self.trees else { return Ok(State::new(Status::Current)) };
        let subpath = checked_subpath(&skill.source)?;
        if !["SKILL.md", "skill.md"].iter().any(|name| trees.names.contains(&join(subpath, name))) {
            return Ok(State::with(Status::Gone, "It is no longer in the repository."));
        }
        let old_tree = match &skill.source.revision {
            Some(old) if trees.has(self.app, &self.address, old) => {
                git::tree_id(self.app, trees.folder.path(), old, subpath)?
            }
            _ => None,
        };
        let changed = match old_tree {
            // Other parts of the repository can change without this skill.
            Some(old) => {
                git::tree_id(self.app, trees.folder.path(), &self.remote.commit, subpath)?
                    != Some(old)
            }
            None => self.compare_files(skill, subpath)?,
        };
        Ok(if changed {
            let short = self.remote.commit.get(..7).unwrap_or(&self.remote.commit);
            State::with(Status::Available, format!("Version {short} is available."))
        } else {
            State::new(Status::Current)
        })
    }

    /// The slow way, for when the installed commit is not known any more.
    fn compare_files(&self, skill: &LibrarySkill, subpath: &str) -> Result<bool> {
        let folder = work_folder(self.app)?;
        git::download(self.app, &self.address, &self.remote.name, folder.path())?;
        Ok(files::hash_folder(&inside(folder.path(), subpath))? != installed_hash(skill)?)
    }
}

impl Trees {
    fn has(&mut self, app: &App, address: &Address, commit: &str) -> bool {
        if let Some(known) = self.older.get(commit) {
            return *known;
        }
        let found = git::download_trees(app, address, commit, self.folder.path()).is_ok();
        self.older.insert(commit.to_string(), found);
        found
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") }
}

fn notice_new_skills(app: &App, url: &str, names: &[String]) -> Result<()> {
    // The first time, every skill would look new.
    let is_first = app
        .db()
        .query_row("SELECT 1 FROM repo_skills WHERE url = ?1", [url], |_| Ok(()))
        .optional()?
        .is_none();
    sources::remember_repo(app, url, &sources::find_skills_in_names(names), is_first)
}

/// A folder in our cache that disappears when it is dropped.
fn work_folder(app: &App) -> Result<TempDir> {
    let cache = app.data.join("cache");
    fs::create_dir_all(&cache).map_err(|error| Error::io(&cache, error))?;
    tempfile::Builder::new()
        .prefix("update-")
        .tempdir_in(&cache)
        .map_err(|error| Error::io(&cache, error))
}

// ---- Getting a new version ----

struct NewVersion {
    /// Kept so that the files stay until we are done with them.
    _work: TempDir,
    folder: PathBuf,
    source: Source,
    /// False when the source is still what was installed.
    changed: bool,
    /// The files as they were installed, when they are needed and available.
    base: Option<PathBuf>,
    /// The person did not edit the library copy.
    untouched: bool,
}

fn fetch_new(app: &App, skill: &LibrarySkill) -> Result<NewVersion> {
    let work = work_folder(app)?;
    let untouched = is_untouched(app, skill)?;
    match (&skill.source.kind, &skill.source.url) {
        (SourceKind::Local, Some(_)) => fetch_local(app, skill, work, untouched),
        (SourceKind::Git | SourceKind::SkillsSh, Some(url)) => {
            fetch_git(app, skill, url, work, untouched)
        }
        _ => Err(no_source()),
    }
}

fn fetch_local(
    app: &App,
    skill: &LibrarySkill,
    work: TempDir,
    untouched: bool,
) -> Result<NewVersion> {
    let from = local_folder(app, &skill.source)?;
    if sources::skill_file(&from).is_none() {
        return Err(gone());
    }
    // Copy first, so that what is checked is also what is installed.
    let folder = work.path().join("new");
    sources::copy_skill(&from, &folder)?;
    let hash = files::hash_folder(&folder)?;
    let changed = !is_same_folder(&from, &skill.path) && is_new_content(skill, &hash);
    let source = Source { revision: Some(hash), ..skill.source.clone() };
    Ok(NewVersion { _work: work, folder, source, changed, base: None, untouched })
}

fn fetch_git(
    app: &App,
    skill: &LibrarySkill,
    url: &str,
    work: TempDir,
    untouched: bool,
) -> Result<NewVersion> {
    let address = address_of(url)?;
    let subpath = checked_subpath(&skill.source)?;
    let remote =
        git::resolve(app, &address, skill.source.reference.as_deref())?.ok_or_else(gone)?;
    let new = work.path().join("new");
    let commit = git::download(app, &address, &remote.name, &new)?;
    let folder = inside(&new, subpath);
    if !stays_in(&folder, &new) || sources::skill_file(&folder).is_none() {
        return Err(gone());
    }

    // The installed files are only needed to see what the person edited.
    let mut base = None;
    if let (false, Some(revision)) = (untouched, &skill.source.revision) {
        let old = work.path().join("old");
        if git::download(app, &address, revision, &old).is_ok() {
            base = Some(inside(&old, subpath)).filter(|folder| stays_in(folder, &old));
        }
    }
    let installed = match &base {
        Some(base) => files::hash_folder(base)?,
        None => installed_hash(skill)?,
    };
    let changed = skill.source.revision.as_ref() != Some(&commit)
        && files::hash_folder(&folder)? != installed;
    let source = Source { revision: Some(commit), ..skill.source.clone() };
    Ok(NewVersion { _work: work, folder, source, changed, base, untouched })
}

/// A repository can hold a link where the skill's folder was. It must not lead
/// us to other folders on this computer.
fn stays_in(folder: &Path, root: &Path) -> bool {
    matches!(
        (files::canonicalize(folder), files::canonicalize(root)),
        (Ok(folder), Ok(root)) if folder.starts_with(&root)
    )
}

fn gone() -> Error {
    Error::not_found("This skill is no longer in its source. Your copy stays as it is.")
}

/// A skill that came from a backup has no saved fingerprint.
fn installed_hash(skill: &LibrarySkill) -> Result<String> {
    if skill.content_hash.is_empty() {
        return files::hash_folder(&skill.path);
    }
    Ok(skill.content_hash.clone())
}

/// Edits made outside this tool change the files. Edits made in this tool also
/// change the saved fingerprint, but leave an old version behind.
fn is_untouched(app: &App, skill: &LibrarySkill) -> Result<bool> {
    let last_reason: Option<String> = app
        .db()
        .query_row(
            "SELECT reason FROM versions WHERE slug = ?1 ORDER BY at DESC, rowid DESC LIMIT 1",
            [&skill.slug],
            |row| row.get(0),
        )
        .optional()?;
    let edited_here = last_reason.is_some_and(|reason| reason != "update");
    Ok(!edited_here && files::hash_folder(&skill.path)? == skill.content_hash)
}

// ---- Showing and applying ----

/// Shows what an update would do. Changes nothing.
pub fn preview(app: &App, slug: &str) -> Result<UpdatePreview> {
    preview_skill(app, &library::get(app, slug)?)
}

#[doc(hidden)]
pub fn preview_skill(app: &App, skill: &LibrarySkill) -> Result<UpdatePreview> {
    let new = fetch_new(app, skill)?;
    let findings = safety::brief(safety::check(&new.folder));
    if !new.changed {
        return Ok(UpdatePreview { changes: Vec::new(), loses: Vec::new(), findings });
    }
    Ok(UpdatePreview {
        changes: compare(&skill.path, &new.folder)?,
        loses: loses(&skill.path, &new)?,
        findings,
    })
}

/// Updates each skill. A problem with one does not stop the others.
pub fn apply(app: &App, slugs: &[String], confirm: Confirm) -> Result<Vec<Applied>> {
    Ok(slugs
        .iter()
        .map(|slug| {
            apply_one(app, slug, confirm).unwrap_or_else(|error| Applied {
                slug: slug.clone(),
                status: Outcome::Error,
                detail: Some(error.message),
                needs: Vec::new(),
                kept_copies: Vec::new(),
            })
        })
        .collect())
}

fn apply_one(app: &App, slug: &str, confirm: Confirm) -> Result<Applied> {
    let skill = library::get(app, slug)?;
    let new = fetch_new(app, &skill)?;
    let answer = |status, detail, kept_copies| Applied {
        slug: slug.to_string(),
        status,
        detail,
        needs: Vec::new(),
        kept_copies,
    };
    if !new.changed {
        save(app, slug, &State::new(Status::Current))?;
        return Ok(answer(Outcome::Current, None, Vec::new()));
    }
    let loses = if confirm.edited { Vec::new() } else { loses(&skill.path, &new)? };
    let dangers = if confirm.danger {
        Vec::new()
    } else {
        new_dangers(&safety::check(&skill.path), safety::check(&new.folder))
    };
    if let Some((reason, needs)) = question(&loses, &dangers) {
        return Ok(Applied {
            needs,
            ..answer(Outcome::NeedsConfirmation, Some(reason), Vec::new())
        });
    }
    let replaced = library::replace(app, slug, &new.folder, new.source.clone(), "update")?;
    save(app, slug, &State::new(Status::Current))?;
    Ok(answer(Outcome::Updated, None, replaced.kept_copies))
}

/// What to ask before an update, or `None` when there is nothing to ask.
fn question(loses: &[String], dangers: &[Finding]) -> Option<(String, Vec<Need>)> {
    let mut parts = Vec::new();
    let mut needs = Vec::new();
    if !loses.is_empty() {
        parts.push(format!("This replaces files you changed: {}.", short_list(loses)));
        needs.push(Need::Edited);
    }
    if !dangers.is_empty() {
        let titles: Vec<String> =
            dangers.iter().map(|found| format!("{} ({})", found.title, found.file)).collect();
        parts.push(format!("The new version has new risks: {}.", short_list(&titles)));
        needs.push(Need::Danger);
    }
    (!parts.is_empty()).then(|| (parts.join(" "), needs))
}

fn short_list(names: &[String]) -> String {
    let shown = names.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
    match names.len().saturating_sub(5) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

/// Dangers in the new version that the person has not accepted before.
fn new_dangers(old: &[Finding], new: Vec<Finding>) -> Vec<Finding> {
    let is_known = |found: &Finding| {
        // Line numbers move, so they do not count.
        old.iter().any(|known| {
            (&known.title, &known.file, &known.excerpt)
                == (&found.title, &found.file, &found.excerpt)
        })
    };
    new.into_iter().filter(|found| found.level == Level::Danger && !is_known(found)).collect()
}

/// Files the person changed or added that the new version would replace.
fn loses(current: &Path, new: &NewVersion) -> Result<Vec<String>> {
    if new.untouched {
        return Ok(Vec::new());
    }
    lost_files(current, &new.folder, new.base.as_deref())
}

/// Without `base` we cannot tell who changed a file, so every difference
/// counts. Asking once too often is better than losing work.
fn lost_files(current: &Path, new: &Path, base: Option<&Path>) -> Result<Vec<String>> {
    let current = list_files(current)?;
    let new = list_files(new)?;
    let base = base.map(list_files).transpose()?.unwrap_or_default();
    let mut lost = Vec::new();
    for (name, path) in current {
        if !is_same(&path, new.get(&name))? && !is_same(&path, base.get(&name))? {
            lost.push(name);
        }
    }
    Ok(lost)
}

fn is_same(path: &Path, other: Option<&PathBuf>) -> Result<bool> {
    let Some(other) = other else { return Ok(false) };
    Ok(content(path)? == content(other)?)
}

/// A file's bytes. For a link, where it leads: links are never followed.
fn content(path: &Path) -> Result<Vec<u8>> {
    if files::is_link(path) {
        let target = files::link_target(path).map_err(|error| Error::io(path, error))?;
        return Ok(format!("link to {}\n", target.display()).into_bytes());
    }
    fs::read(path).map_err(|error| Error::io(path, error))
}

/// All files and links in a folder, by their path inside it, with `/`.
fn list_files(folder: &Path) -> Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let mut waiting = vec![(folder.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = waiting.pop() {
        for path in files::entries(&folder)? {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = format!("{prefix}{name}");
            if files::is_link(&path) || path.is_file() {
                found.insert(name, path);
            } else if path.is_dir() {
                waiting.push((path, format!("{name}/")));
            }
        }
    }
    Ok(found)
}

/// Lists the files that differ between two folders.
fn compare(old: &Path, new: &Path) -> Result<Vec<FileChange>> {
    let old = list_files(old)?;
    let mut new = list_files(new)?;
    let mut pairs: BTreeMap<String, (Option<PathBuf>, Option<PathBuf>)> = BTreeMap::new();
    for (name, path) in old {
        let other = new.remove(&name);
        pairs.insert(name, (Some(path), other));
    }
    pairs.extend(new.into_iter().map(|(name, path)| (name, (None, Some(path)))));

    let mut changes = Vec::new();
    let mut bytes_left = MAX_DIFF_BYTES;
    for (path, (old, new)) in pairs {
        let before = old.as_deref().map(content).transpose()?;
        let after = new.as_deref().map(content).transpose()?;
        if before == after {
            continue;
        }
        let kind = match (&before, &after) {
            (None, _) => ChangeKind::Added,
            (_, None) => ChangeKind::Removed,
            _ => ChangeKind::Changed,
        };
        let diff = (changes.len() < MAX_DIFFS)
            .then(|| diff(&before.unwrap_or_default(), &after.unwrap_or_default(), bytes_left))
            .flatten();
        bytes_left -= diff.as_ref().map_or(0, String::len);
        changes.push(FileChange { path, kind, diff });
    }
    Ok(changes)
}

/// The changed lines, with `-` and `+` in front. `None` when a file is not
/// text or the result does not fit in `limit` bytes.
fn diff(old: &[u8], new: &[u8], limit: usize) -> Option<String> {
    if old.len().max(new.len()) > limit {
        return None;
    }
    let (old, new) = (std::str::from_utf8(old).ok()?, std::str::from_utf8(new).ok()?);
    if old.contains('\0') || new.contains('\0') {
        return None;
    }
    // Two very different large files could take minutes. After the time is up,
    // the result is still right but longer than needed.
    let lines = TextDiff::configure().timeout(Duration::from_millis(500)).diff_lines(old, new);
    let text = lines.unified_diff().context_radius(3).to_string();
    (text.len() <= limit).then_some(text)
}

// ---- Choosing a source ----

/// Sets where a skill gets its updates from. `None` means nowhere.
pub fn set_source(app: &App, slug: &str, source: Option<Source>) -> Result<()> {
    let source = match source {
        Some(source) => checked_source(app, source)?,
        None => Source {
            kind: SourceKind::Local,
            url: None,
            reference: None,
            subpath: None,
            revision: None,
        },
    };
    let kind = match source.kind {
        SourceKind::Local => "local",
        SourceKind::Archive => "archive",
        SourceKind::Git => "git",
        SourceKind::SkillsSh => "skills_sh",
    };
    let changed = app.db().execute(
        "UPDATE library SET source_kind = ?2, source_url = ?3, source_ref = ?4,
           source_subpath = ?5, source_revision = NULL,
           update_status = 'unknown', update_detail = NULL, checked_at = NULL
         WHERE slug = ?1",
        params![slug, kind, source.url, source.reference, source.subpath],
    )?;
    if changed == 0 {
        return Err(Error::not_found(format!("The library has no skill called {slug}.")));
    }
    Ok(())
}

/// Forgets the revision: only an install knows which one is really there.
fn checked_source(app: &App, source: Source) -> Result<Source> {
    let subpath = Some(checked_subpath(&source)?.to_string()).filter(|path| !path.is_empty());
    let url = source.url.as_deref().unwrap_or_default();
    match source.kind {
        SourceKind::Git | SourceKind::SkillsSh => {
            let reference = source.reference.filter(|name| !name.is_empty());
            if let Some(reference) = &reference {
                sources::check_reference(reference)?;
            }
            // Saves the cleaned address, without a password.
            let url = Some(address_of(url)?.url);
            Ok(Source { kind: source.kind, url, reference, subpath, revision: None })
        }
        SourceKind::Local => {
            let folder = sources::expand_home(Path::new(url), &app.home);
            if !folder.is_absolute() || !folder.is_dir() {
                return Err(Error::not_found("Choose a folder that exists, with its full path."));
            }
            let url = Some(folder.display().to_string());
            Ok(Source { kind: source.kind, url, reference: None, subpath, revision: None })
        }
        SourceKind::Archive => Err(Error::invalid(
            "An archive cannot be checked for updates. Choose a folder or repository.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, &str)]) -> TempDir {
        let folder = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = folder.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        folder
    }

    #[test]
    fn only_the_persons_own_changes_are_lost() {
        let base = folder(&[("same", "1"), ("theirs", "1"), ("mine", "1"), ("both", "1")]);
        let new = folder(&[("same", "1"), ("theirs", "2"), ("mine", "1"), ("both", "2")]);
        let current = folder(&[
            ("same", "1"),
            ("theirs", "1"),
            ("mine", "edited"),
            ("both", "2"),
            ("a/added", "x"),
        ]);
        let lost = |base| lost_files(current.path(), new.path(), base).unwrap();
        assert_eq!(lost(Some(base.path())), ["a/added", "mine"]);
        assert_eq!(lost(None), ["a/added", "mine", "theirs"]);
    }

    #[test]
    fn shows_changed_lines() {
        let old = folder(&[("a.md", "one\ntwo\n"), ("gone", "x\n"), ("same", "1")]);
        let new = folder(&[("a.md", "one\n2\n"), ("b/new", "y\n"), ("same", "1"), ("pic", "\0")]);
        let changes = compare(old.path(), new.path()).unwrap();
        let kinds: Vec<_> =
            changes.iter().map(|change| (change.path.as_str(), change.kind)).collect();
        assert_eq!(
            kinds,
            [
                ("a.md", ChangeKind::Changed),
                ("b/new", ChangeKind::Added),
                ("gone", ChangeKind::Removed),
                ("pic", ChangeKind::Added),
            ]
        );
        let diff = changes[0].diff.as_deref().unwrap();
        assert!(diff.contains("-two\n") && diff.contains("+2\n") && diff.contains(" one\n"));
        assert_eq!(changes[3].diff, None);
    }

    #[test]
    fn long_differences_are_left_out() {
        assert!(diff(b"a\n", b"b\n", 100).is_some());
        assert!(diff(b"a\n", "b\n".repeat(100).as_bytes(), 100).is_none());
        let names: Vec<(String, String)> =
            (0..MAX_DIFFS + 5).map(|number| (format!("f{number:04}"), "x\n".into())).collect();
        let names: Vec<(&str, &str)> =
            names.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let changes = compare(folder(&[]).path(), folder(&names).path()).unwrap();
        assert_eq!(changes.len(), MAX_DIFFS + 5);
        assert_eq!(changes.iter().filter(|change| change.diff.is_some()).count(), MAX_DIFFS);
    }

    #[test]
    fn asks_only_when_there_is_a_reason() {
        let danger = |line, excerpt: &str| Finding {
            level: Level::Danger,
            title: "Bad".into(),
            file: "a.sh".into(),
            line: Some(line),
            excerpt: excerpt.into(),
        };
        assert_eq!(question(&[], &[]), None);
        let (text, needs) = question(&["x".into()], &[]).unwrap();
        assert!(text.contains('x') && needs == [Need::Edited]);
        // The same danger on another line was already accepted.
        assert!(new_dangers(&[danger(1, "x")], vec![danger(9, "x")]).is_empty());
        let new = new_dangers(&[danger(1, "x")], vec![danger(1, "x"), danger(2, "y")]);
        let (text, needs) = question(&[], &new).unwrap();
        assert!(text.contains("Bad (a.sh)") && needs == [Need::Danger]);
    }
}
