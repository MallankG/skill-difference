//! Saves the library to a Git repository and restores it.
//!
//! The repository holds `skills/<name>/` and `skill-difference.json`. A backup
//! compares three states of each skill: the last one both sides had, the one
//! here, and the one in the repository. See `merge.rs` for the decisions.

mod address;
mod git;
mod held;
mod labels;
mod merge;
mod shelf;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::{App, now};
use crate::error::{Code, Error, Result};
use crate::files;
use crate::library::{Source, SourceKind};
use git::{Entry, Git, Pushed};
use held::Allowed;
use labels::{Labels, is_slug};
use merge::{Action, Skills, plan};
use shelf::{Library, Shelf};

/// Bigger skills are left out and reported.
const MAX_SKILL_BYTES: u64 = 100 * 1024 * 1024;
const MAX_SKILL_FILES: usize = 10_000;
const MAX_LABELS_BYTES: usize = 10 * 1024 * 1024;
const LABELS_FILE: &str = "skill-difference.json";
const SKILLS_FOLDER: &str = "skills";
/// How often to merge again when other computers keep being faster.
const ATTEMPTS: usize = 3;

// Names in the `settings` table.
const URL: &str = "backup_url";
const BRANCH: &str = "backup_branch";
const ALLOW_PUBLIC: &str = "backup_allow_public";
const STATE: &str = "backup_state";
const ERROR: &str = "backup_error";
/// When the last backup worked.
pub const LAST_AT: &str = "backup_last_at";

#[derive(Debug, Serialize)]
pub struct Status {
    pub connected: bool,
    pub url: Option<String>,
    pub branch: Option<String>,
    pub device: String,
    pub auto: bool,
    pub last_at: Option<String>,
    /// How many skills changed here since the last backup.
    pub pending: usize,
    pub error: Option<String>,
    pub conflicts: Vec<Conflict>,
    /// Skills that wait because of a password inside.
    pub held: Vec<Skipped>,
}

#[derive(Debug, Serialize)]
pub struct Conflict {
    pub slug: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    /// Skills whose change here is now in the backup.
    pub pushed: Vec<String>,
    /// Skills that changed here because the backup was newer.
    pub pulled: Vec<String>,
    pub conflicts: Vec<String>,
    pub skipped: Vec<Skipped>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub slug: String,
    pub reason: String,
    /// It holds something that looks like a password. `allow` sends it anyway.
    pub secret: bool,
}

impl Skipped {
    fn new(slug: &str, reason: impl Into<String>) -> Self {
        Self { slug: slug.to_string(), reason: reason.into(), secret: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    Mine,
    Theirs,
    Both,
}

/// One saved state of the library.
#[derive(Debug, Serialize)]
pub struct Moment {
    pub id: String,
    pub at: String,
    pub device: String,
    pub message: String,
}

/// What we remember between backups.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    /// The content both sides had, for each skill.
    synced: BTreeMap<String, Synced>,
    labels: Labels,
    /// The repository's newest commit after the last backup.
    commit: Option<String>,
    /// Waiting for the person. The value is the tree id in the repository, or
    /// `None` when the skill was deleted there.
    conflicts: BTreeMap<String, Option<String>>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Synced {
    /// Git's fingerprint.
    tree: String,
    /// Our own fingerprint, which is quick to compute for `status`.
    hash: String,
}

struct Connection {
    url: String,
    branch: String,
    allow_public: bool,
}

/// The library at one moment, stored in our repository.
struct Mine {
    skills: Skills,
    hashes: BTreeMap<String, String>,
    skipped: Vec<Skipped>,
    labels: Labels,
}

/// What a commit in the repository holds.
#[derive(Default)]
struct Theirs {
    commit: Option<String>,
    tree: Option<String>,
    /// Everything at the top, so a README that somebody added survives.
    top: Vec<Entry>,
    /// Everything in `skills/`, also things we cannot use.
    entries: Vec<Entry>,
    skills: Skills,
    labels: Labels,
}

/// Starts using a repository. Nothing is copied until `run`.
///
/// `allow_public` accepts a repository that everyone can read.
pub fn connect(app: &App, url: &str, branch: Option<&str>, allow_public: bool) -> Result<()> {
    let url = url.trim();
    address::check_address(url)?;
    let _lock = lock(app)?;
    let git = Git::open(app)?;
    let main_branch = git.main_branch(url)?;
    let branch = match branch.map(str::trim).filter(|branch| !branch.is_empty()) {
        Some(branch) => branch.to_string(),
        None => main_branch.unwrap_or_else(|| "main".to_string()),
    };
    address::check_branch(&branch)?;
    if !allow_public {
        address::refuse_public(app, url)?;
    }

    let old = (app.setting(URL)?, app.setting(BRANCH)?);
    if old != (Some(url.to_string()), Some(branch.clone())) {
        forget_state(app)?;
        git.forget_tip()?;
    }
    app.set_setting(BRANCH, Some(&branch))?;
    app.set_setting(ALLOW_PUBLIC, allow_public.then_some("true"))?;
    app.set_setting(URL, Some(url))?;
    app.record("backup.connect", url)
}

/// Stops using the repository. Nothing is deleted there or here.
pub fn disconnect(app: &App) -> Result<()> {
    let _lock = lock(app)?;
    for key in [URL, BRANCH, ALLOW_PUBLIC] {
        app.set_setting(key, None)?;
    }
    forget_state(app)?;
    app.record("backup.disconnect", "")
}

fn forget_state(app: &App) -> Result<()> {
    [STATE, ERROR, LAST_AT].iter().try_for_each(|key| app.set_setting(key, None))
}

pub fn is_connected(app: &App) -> Result<bool> {
    Ok(app.setting(URL)?.is_some())
}

pub fn status(app: &App) -> Result<Status> {
    status_of(app, &Library(app))
}

fn status_of(app: &App, shelf: &dyn Shelf) -> Result<Status> {
    let connected = is_connected(app)?;
    let state = read_state(app)?;
    let held = if connected { held(app, shelf)? } else { Vec::new() };
    Ok(Status {
        connected,
        url: app.setting(URL)?,
        branch: app.setting(BRANCH)?,
        device: device(app)?,
        auto: app.setting("auto_backup")?.as_deref() == Some("true"),
        last_at: app.setting(LAST_AT)?,
        pending: if connected { pending(app, shelf, &state, &held)? } else { 0 },
        error: app.setting(ERROR)?,
        conflicts: state.conflicts.into_keys().map(|slug| Conflict { slug }).collect(),
        held,
    })
}

/// Skills with something like a password inside, that nobody allowed yet.
fn held(app: &App, shelf: &dyn Shelf) -> Result<Vec<Skipped>> {
    let allowed = Allowed::read(app)?;
    Ok(shelf.skills()?.iter().filter_map(|(slug, path)| allowed.hold(slug, path)).collect())
}

/// Sends a skill to the backup although it holds something like a password.
/// Something new inside it is asked about again.
pub fn allow(app: &App, slug: &str) -> Result<()> {
    let path = folder_of(&Library(app), slug)?
        .ok_or_else(|| Error::not_found(format!("The library has no skill called {slug}.")))?;
    let mut allowed = Allowed::read(app)?;
    allowed.add(slug, &path);
    allowed.save(app)?;
    app.record("backup.allow", slug)
}

/// Counts skills that are different from the last backup, plus one when only
/// labels are.
fn pending(app: &App, shelf: &dyn Shelf, state: &State, held: &[Skipped]) -> Result<usize> {
    let skills = shelf.skills()?;
    let here: BTreeSet<&String> = skills.iter().map(|(slug, _)| slug).collect();
    let changed = skills.iter().filter(|(slug, path)| {
        let synced = state.synced.get(slug).map(|synced| &synced.hash);
        // A folder that cannot be read will be reported by the backup itself.
        files::hash_folder(path).is_ok_and(|hash| Some(&hash) != synced)
    });
    let changed: BTreeSet<&String> = changed.map(|(slug, _)| slug).collect();
    let deleted = state.synced.keys().filter(|slug| !here.contains(slug));
    let waiting = |slug: &&String| {
        !state.conflicts.contains_key(*slug) && held.iter().all(|held| held.slug != **slug)
    };
    let count = changed.into_iter().chain(deleted).filter(waiting).count();
    let labels_changed = Labels::read(app)? != state.labels;
    Ok(if count == 0 && labels_changed { 1 } else { count })
}

/// Brings the library and the repository together.
pub fn run(app: &App) -> Result<Report> {
    run_with(app, &Library(app))
}

fn run_with(app: &App, shelf: &dyn Shelf) -> Result<Report> {
    let _lock = lock(app)?;
    let result = run_locked(app, shelf);
    match &result {
        Ok(report) => {
            app.set_setting(ERROR, None)?;
            app.set_setting(LAST_AT, Some(&now()))?;
            let counts = format!(
                "{} sent, {} received, {} to decide, {} skipped",
                report.pushed.len(),
                report.pulled.len(),
                report.conflicts.len(),
                report.skipped.len()
            );
            app.record("backup.run", &counts)?;
        }
        Err(error) => app.set_setting(ERROR, Some(&error.message))?,
    }
    result
}

fn run_locked(app: &App, shelf: &dyn Shelf) -> Result<Report> {
    let connection = connection(app)?;
    let git = Git::open(app)?;
    git.remove_leftovers()?;
    let mut state = read_state(app)?;
    let device = device(app)?;

    let mut theirs = read_backup(&git, git.fetch(&connection.url, &connection.branch)?)?;
    let mine = read_library(app, shelf, &git, &theirs)?;
    let mut attempt = 1;
    let (actions, merged) = loop {
        if !git.continues(state.commit.as_deref(), theirs.commit.as_deref())? {
            // The repository was emptied or made again. What is missing there
            // was not deleted by anyone, so we forget what we knew and join
            // both sides.
            state = State::default();
        }
        let base = state.synced.iter().map(|(slug, synced)| (slug.clone(), synced.tree.clone()));
        let skipped = mine.skipped.iter().map(|skipped| skipped.slug.clone()).collect();
        let actions = plan(&base.collect(), &mine.skills, &theirs.skills, &skipped);
        let merged = Labels::merge(&state.labels, &mine.labels, &theirs.labels);

        let Some(commit) = commit_merge(&git, &mine, &theirs, &actions, &merged, &device)? else {
            break (actions, merged); // The repository is already right.
        };
        if !connection.allow_public {
            // Checked each time, because a repository can become public later.
            address::refuse_public(app, &connection.url)?;
        }
        match git.push(&connection.url, &connection.branch, &commit)? {
            Pushed::Done => {
                theirs.commit = Some(commit);
                break (actions, merged);
            }
            Pushed::Rejected if attempt < ATTEMPTS => attempt += 1,
            Pushed::Rejected => {
                return Err(Error::new(
                    Code::Git,
                    "The repository did not accept the backup, or another computer kept \
                     changing it. Please try again.",
                ));
            }
        }
        theirs = read_backup(&git, git.fetch(&connection.url, &connection.branch)?)?;
    };
    bring_here(app, shelf, &git, state, &mine, &theirs, &actions, &merged)
}

/// Applies what the repository has to this computer, after the push worked.
#[expect(clippy::too_many_arguments, reason = "the last step needs all the earlier results")]
fn bring_here(
    app: &App,
    shelf: &dyn Shelf,
    git: &Git,
    mut state: State,
    mine: &Mine,
    theirs: &Theirs,
    actions: &BTreeMap<String, Action>,
    merged: &Labels,
) -> Result<Report> {
    let labels_untouched = Labels::read(app)? == mine.labels;
    let mut report = Report { skipped: mine.skipped.clone(), ..Report::default() };
    state.conflicts.clear();
    for (slug, action) in actions {
        let their_tree = theirs.skills.get(slug);
        let done = match action {
            Action::Same => Ok(()),
            Action::PushMine | Action::DeleteTheirs => {
                report.pushed.push(slug.clone());
                Ok(())
            }
            Action::Conflict => {
                state.conflicts.insert(slug.clone(), their_tree.cloned());
                report.conflicts.push(slug.clone());
                continue; // What both sides had stays the old one.
            }
            Action::TakeTheirs | Action::DeleteMine => {
                let taken = unchanged_since(shelf, slug, mine).and_then(|()| match their_tree {
                    Some(tree) => take(shelf, git, slug, slug, tree, merged),
                    None => shelf.remove(slug),
                });
                taken.map(|()| report.pulled.push(slug.clone()))
            }
        };
        if let Err(error) = done {
            // One bad skill must not stop the others. It is tried again next time.
            report.skipped.push(Skipped::new(slug, error.message));
            continue;
        }
        let new = match action {
            Action::TakeTheirs | Action::DeleteMine => their_tree,
            _ => mine.skills.get(slug),
        };
        remember(&mut state, shelf, mine, slug, new)?;
    }

    if labels_untouched {
        merged.apply(app)?;
        state.labels = Labels::read(app)?;
    }
    state.commit = theirs.commit.clone();
    write_state(app, &state)?;
    Ok(report)
}

/// Notes what both sides have now.
fn remember(
    state: &mut State,
    shelf: &dyn Shelf,
    mine: &Mine,
    slug: &str,
    tree: Option<&String>,
) -> Result<()> {
    let Some(tree) = tree else {
        state.synced.remove(slug);
        return Ok(());
    };
    let hash = match mine.hashes.get(slug) {
        Some(hash) if mine.skills.get(slug) == Some(tree) => hash.clone(),
        _ => folder_of(shelf, slug)?.map_or(Ok(String::new()), |path| files::hash_folder(&path))?,
    };
    state.synced.insert(slug.to_string(), Synced { tree: tree.clone(), hash });
    Ok(())
}

/// Refuses when the person changed the skill while the backup was running.
fn unchanged_since(shelf: &dyn Shelf, slug: &str, mine: &Mine) -> Result<()> {
    let hash = match folder_of(shelf, slug)? {
        Some(path) => Some(files::hash_folder(&path)?),
        None => None,
    };
    if hash.as_ref() == mine.hashes.get(slug) {
        return Ok(());
    }
    Err(Error::conflict("It changed while the backup was running. The next backup includes it."))
}

fn folder_of(shelf: &dyn Shelf, slug: &str) -> Result<Option<PathBuf>> {
    Ok(shelf.skills()?.into_iter().find(|(name, _)| name == slug).map(|(_, path)| path))
}

/// Copies the library into our repository.
fn read_library(app: &App, shelf: &dyn Shelf, git: &Git, theirs: &Theirs) -> Result<Mine> {
    let temporary = git.temporary_folder()?;
    let stage = temporary.path().join("skills");
    fs::create_dir(&stage).map_err(|error| Error::io(&stage, error))?;
    let mut skipped = Vec::new();
    let mut hashes = BTreeMap::new();
    let all = shelf.skills()?;
    let allowed = Allowed::read(app)?;
    let labels = {
        // Nobody may change a skill while we copy it. The lock ends here,
        // because the library takes it itself later.
        let _lock = app.write_lock()?;
        for (slug, path) in &all {
            if let Some(held) = allowed.hold(slug, path) {
                skipped.push(held);
                continue;
            }
            match copy_skill(slug, path, &stage.join(slug)) {
                Ok(hash) => {
                    hashes.insert(slug.clone(), hash);
                }
                Err(error) => {
                    skipped.push(Skipped::new(slug, error.message));
                }
            }
        }
        Labels::read(app)?
    };

    let their_skills = theirs.top.iter().find(|entry| entry.name == SKILLS_FOLDER);
    let like = their_skills.filter(|entry| entry.kind == "tree").map(|entry| entry.id.as_str());
    let tree = git.store_folder(&stage, like)?;
    let skills: Skills = git.list(&tree)?.into_iter().map(|entry| (entry.name, entry.id)).collect();
    // Git does not store empty folders. That must not look like a deletion.
    for slug in hashes.keys().filter(|slug| !skills.contains_key(*slug)) {
        skipped.push(Skipped::new(slug, "It has no files."));
    }
    Ok(Mine { skills, hashes, skipped, labels })
}

/// Copies one skill without any `.git` folder and returns its fingerprint.
/// Links that lead outside the skill are refused.
fn copy_skill(slug: &str, from: &Path, to: &Path) -> Result<String> {
    if !is_slug(slug) {
        return Err(Error::invalid("Its folder name cannot be used on every computer."));
    }
    if folder_size(from)? > MAX_SKILL_BYTES {
        return Err(too_big());
    }
    files::copy_folder(from, to)?;
    files::hash_folder(from)
}

fn too_big() -> Error {
    Error::invalid("It is bigger than 100 MB.")
}

fn folder_size(folder: &Path) -> Result<u64> {
    let mut size = 0;
    for path in files::entries(folder)? {
        let data = fs::symlink_metadata(&path).map_err(|error| Error::io(&path, error))?;
        size += if data.is_dir() { folder_size(&path)? } else { data.len() };
    }
    Ok(size)
}

/// Reads what a commit holds, without unpacking any skill.
fn read_backup(git: &Git, commit: Option<String>) -> Result<Theirs> {
    let Some(commit) = commit else { return Ok(Theirs::default()) };
    let top = git.list(&commit)?;
    let mut theirs = Theirs { tree: Some(git.make_tree(&top)?), ..Theirs::default() };
    for entry in &top {
        if entry.name == LABELS_FILE && entry.kind == "blob" {
            theirs.labels = Labels::from_backup(&git.read_file(&entry.id, MAX_LABELS_BYTES)?)?;
        }
        if entry.name == SKILLS_FOLDER && entry.kind == "tree" {
            theirs.entries = git.list(&entry.id)?;
        }
    }
    let usable = theirs.entries.iter().filter(|entry| entry.kind == "tree" && is_slug(&entry.name));
    theirs.skills = usable.map(|entry| (entry.name.clone(), entry.id.clone())).collect();
    theirs.top = top;
    theirs.commit = Some(commit);
    Ok(theirs)
}

/// Makes the commit that holds both sides' changes. `None` when the repository
/// already has all of it.
fn commit_merge(
    git: &Git,
    mine: &Mine,
    theirs: &Theirs,
    actions: &BTreeMap<String, Action>,
    labels: &Labels,
    device: &str,
) -> Result<Option<String>> {
    let mut skills = theirs.entries.clone();
    let (mut added, mut removed) = (0, 0);
    for (slug, action) in actions {
        match action {
            Action::PushMine => {
                skills.retain(|entry| entry.name != *slug);
                skills.push(Entry::folder(slug, &mine.skills[slug]));
                added += 1;
            }
            Action::DeleteTheirs => {
                skills.retain(|entry| entry.name != *slug);
                removed += 1;
            }
            // Conflicts keep the repository's side until the person decides.
            _ => {}
        }
    }
    let mut labels = labels.clone();
    labels.skills.retain(|slug, _| skills.iter().any(|entry| entry.name == *slug));

    let tree = make_backup_tree(git, &theirs.top, &skills, &labels)?;
    if theirs.tree.as_ref() == Some(&tree) {
        return Ok(None);
    }
    let message = match (added, removed) {
        (0, 0) => "Update tags, notes and presets".to_string(),
        (added, 0) => format!("Save {}", count(added)),
        (0, removed) => format!("Remove {}", count(removed)),
        (added, removed) => format!("Save {}, remove {}", count(added), count(removed)),
    };
    git.commit(&tree, theirs.commit.as_deref(), device, &message).map(Some)
}

fn count(skills: usize) -> String {
    if skills == 1 { "1 skill".to_string() } else { format!("{skills} skills") }
}

fn make_backup_tree(git: &Git, top: &[Entry], skills: &[Entry], labels: &Labels) -> Result<String> {
    let ours = [SKILLS_FOLDER, LABELS_FILE];
    let mut top: Vec<Entry> =
        top.iter().filter(|entry| !ours.contains(&entry.name.as_str())).cloned().collect();
    if !skills.is_empty() {
        top.push(Entry::folder(SKILLS_FOLDER, &git.make_tree(skills)?));
    }
    top.push(Entry::file(LABELS_FILE, &git.store_file(&labels.to_bytes()?)?));
    git.make_tree(&top)
}

/// Puts a skill from the repository into the library under the name `slug`.
/// `original` is its name in the repository.
fn take(
    shelf: &dyn Shelf,
    git: &Git,
    slug: &str,
    original: &str,
    tree: &str,
    labels: &Labels,
) -> Result<()> {
    let (_temporary, folder) = unpack_checked(git, tree)?;
    let source = labels.skills.get(original).and_then(|about| about.source.clone());
    let source = source.unwrap_or(Source {
        kind: SourceKind::Local,
        url: None,
        reference: None,
        subpath: None,
        revision: None,
    });
    match folder_of(shelf, slug)? {
        Some(_) => shelf.replace(slug, &folder, source),
        None => shelf.add(slug, &folder, source),
    }
}

/// Unpacks a skill from the repository into a temporary folder. Everything in
/// it is untrusted, so it is checked before and after.
fn unpack_checked(git: &Git, tree: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let list = git.list_files(tree)?;
    if list.len() > MAX_SKILL_FILES {
        return Err(Error::invalid("It has too many files."));
    }
    if list.iter().map(|(_, size)| size).sum::<u64>() > MAX_SKILL_BYTES {
        return Err(too_big());
    }
    if list.iter().any(|(entry, _)| entry.kind != "blob") {
        return Err(Error::invalid("It contains another repository."));
    }
    if !list.iter().any(|(entry, _)| entry.name == "SKILL.md") {
        return Err(Error::invalid("It has no SKILL.md file."));
    }
    let temporary = git.temporary_folder()?;
    let unpacked = temporary.path().join("unpacked");
    fs::create_dir(&unpacked).map_err(|error| Error::io(&unpacked, error))?;
    git.unpack(tree, &unpacked)?;
    // Copying refuses links that lead outside the skill.
    let checked = temporary.path().join("checked");
    files::copy_folder(&unpacked, &checked).map_err(|error| match error.code {
        Code::Invalid => Error::invalid("It has a link that leads outside the skill."),
        _ => error,
    })?;
    Ok((temporary, checked))
}

/// Settles a skill that changed on both sides. The next `run` sends the result.
pub fn resolve(app: &App, slug: &str, keep: Keep) -> Result<()> {
    resolve_with(app, &Library(app), slug, keep)
}

fn resolve_with(app: &App, shelf: &dyn Shelf, slug: &str, keep: Keep) -> Result<()> {
    let _lock = lock(app)?;
    let mut state = read_state(app)?;
    let theirs =
        state.conflicts.get(slug).cloned().ok_or_else(|| {
            Error::not_found(format!("\"{slug}\" is not waiting for a decision."))
        })?;
    let git = Git::open(app)?;
    let labels = read_backup(&git, git.tip()?)?.labels;
    let here = folder_of(shelf, slug)?;

    match (keep, &theirs) {
        // Nothing changes here. `mine` is now simply newer than `theirs`.
        (Keep::Mine, _) => {}
        (Keep::Theirs, Some(tree)) => take(shelf, &git, slug, slug, tree, &labels)?,
        (Keep::Theirs, None) if here.is_some() => shelf.remove(slug)?,
        (Keep::Theirs, None) => {}
        (Keep::Both, Some(tree)) if here.is_some() => {
            let copy = free_name(shelf, slug)?;
            take(shelf, &git, &copy, slug, tree, &labels)?;
        }
        (Keep::Both, _) => {
            return Err(Error::invalid(
                "One side deleted this skill, so there is only one version to keep.",
            ));
        }
    }
    // From now on both sides are known to have had `theirs`. Whatever is
    // different here is a newer change of ours.
    match theirs {
        Some(tree) => {
            let hash = match folder_of(shelf, slug)? {
                Some(path) if keep == Keep::Theirs => files::hash_folder(&path)?,
                _ => String::new(),
            };
            state.synced.insert(slug.to_string(), Synced { tree, hash });
        }
        None => {
            state.synced.remove(slug);
        }
    }
    state.conflicts.remove(slug);
    write_state(app, &state)?;
    app.record("backup.resolve", slug)
}

fn free_name(shelf: &dyn Shelf, slug: &str) -> Result<String> {
    let taken: BTreeSet<String> = shelf.skills()?.into_iter().map(|(slug, _)| slug).collect();
    // Names have at most 80 letters. Leave room for the ending.
    let start: String = slug.chars().take(60).collect();
    let start = start.trim_end_matches(['-', '.']);
    let first = format!("{start}-from-backup");
    let more = (2..1000).map(|number| format!("{first}-{number}"));
    std::iter::once(first.clone())
        .chain(more)
        .find(|name| !taken.contains(name))
        .ok_or_else(|| Error::conflict("There are too many copies of this skill."))
}

/// Saved states, newest first.
pub fn history(app: &App) -> Result<Vec<Moment>> {
    let commits = Git::open(app)?.history()?;
    let to_moment = |commit: git::Commit| Moment {
        id: commit.id,
        at: commit.at,
        device: commit.device,
        message: commit.message,
    };
    Ok(commits.into_iter().map(to_moment).collect())
}

/// Brings every skill back to how it was at that moment. Skills that were
/// added later stay. The state of now is saved first and appears in `history`.
pub fn restore(app: &App, id: &str) -> Result<()> {
    restore_with(app, &Library(app), id)
}

fn restore_with(app: &App, shelf: &dyn Shelf, id: &str) -> Result<()> {
    let _lock = lock(app)?;
    let git = Git::open(app)?;
    // Only an id from the list, so no other text can reach Git.
    if !git.history()?.iter().any(|commit| commit.id == id) {
        return Err(Error::not_found("That saved state is not in the history."));
    }
    let then = read_backup(&git, Some(id.to_string()))?;
    let mine = read_library(app, shelf, &git, &then)?;
    save_snapshot(app, &git, &mine, id)?;

    let changed: Vec<(&String, &String)> =
        then.skills.iter().filter(|(slug, tree)| mine.skills.get(*slug) != Some(*tree)).collect();
    // Check all of them before changing the first one.
    for (slug, tree) in &changed {
        unpack_checked(&git, tree).map_err(|error| {
            Error::new(error.code, format!("\"{slug}\" cannot be restored. {}", error.message))
        })?;
    }
    let mut failed = Vec::new();
    for (slug, tree) in changed {
        if let Err(error) = take(shelf, &git, slug, slug, tree, &then.labels) {
            failed.push(format!("{slug}: {}", error.message));
        }
    }
    let mut labels = Labels::read(app)?;
    labels.skills.extend(then.labels.skills);
    labels.presets.extend(then.labels.presets);
    labels.apply(app)?;
    app.record("backup.restore", id)?;
    if failed.is_empty() {
        return Ok(());
    }
    Err(Error::conflict("Some skills could not be restored. The others were.").with_details(failed))
}

fn save_snapshot(app: &App, git: &Git, mine: &Mine, id: &str) -> Result<()> {
    let skills: Vec<Entry> =
        mine.skills.iter().map(|(slug, tree)| Entry::folder(slug, tree)).collect();
    let tree = make_backup_tree(git, &[], &skills, &mine.labels)?;
    let message = format!("Before going back to {}", &id[..id.len().min(8)]);
    git.keep_snapshot(&git.commit(&tree, None, &device(app)?, &message)?)
}

/// Only one backup at a time. The library's own lock is not held during a
/// backup, because downloading can take minutes.
fn lock(app: &App) -> Result<File> {
    let path = app.data.join("backup.lock");
    let file = File::create(&path).map_err(|error| Error::io(&path, error))?;
    file.lock().map_err(|error| Error::io(&path, error))?;
    Ok(file)
}

fn connection(app: &App) -> Result<Connection> {
    let (Some(url), Some(branch)) = (app.setting(URL)?, app.setting(BRANCH)?) else {
        return Err(Error::invalid("Connect a repository first."));
    };
    address::check_address(&url)?;
    address::check_branch(&branch)?;
    let allow_public = app.setting(ALLOW_PUBLIC)?.is_some();
    Ok(Connection { url, branch, allow_public })
}

/// This computer's name in the history. We do not read the real computer name,
/// because people often put their own name in it.
pub fn device(app: &App) -> Result<String> {
    let name = app.setting("device")?.unwrap_or_default();
    // Git does not allow these characters in a name.
    let name: String = name.chars().filter(|c| !c.is_control() && !"<>".contains(*c)).collect();
    let name = name.trim_matches(|c: char| c.is_whitespace() || ".,:;\"'\\".contains(c));
    Ok(match name {
        "" => format!("{} computer", std::env::consts::OS),
        name => name.chars().take(60).collect(),
    })
}

fn read_state(app: &App) -> Result<State> {
    match app.setting(STATE)? {
        Some(text) => serde_json::from_str(&text)
            .map_err(|_| Error::new(Code::Database, "The saved backup state could not be read.")),
        None => Ok(State::default()),
    }
}

fn write_state(app: &App, state: &State) -> Result<()> {
    app.set_setting(STATE, Some(&serde_json::to_string(state)?))
}
