//! Skills this tool manages, and the places they were put.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::error::Result;
use crate::parked::Parked;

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

#[derive(Debug, Clone, Serialize)]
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
}

/// What `replace` did to the copies and links agents use.
#[derive(Debug, Default, Serialize)]
pub struct Replaced {
    /// Copies the person edited. They stay on the old version.
    pub kept_copies: Vec<PathBuf>,
}

/// Copies the skill folder `from` into the library. Puts it in no agent.
/// Fails with `Conflict` when the name is taken.
pub fn install(app: &App, from: &Path, name: Option<&str>, source: Source) -> Result<LibrarySkill> {
    let _ = (app, from, name, source);
    todo!("library step")
}

/// Swaps a library skill's files for the ones in `from`, after saving the old
/// files as a version. `reason` is `update`, `edit` or `restore`.
pub fn replace(
    app: &App,
    slug: &str,
    from: &Path,
    source: Source,
    reason: &str,
) -> Result<Replaced> {
    let _ = (app, slug, from, source, reason);
    todo!("library step")
}

pub fn list(app: &App) -> Result<Vec<LibrarySkill>> {
    let _ = app;
    todo!("library step")
}

pub fn get(app: &App, slug: &str) -> Result<LibrarySkill> {
    let _ = (app, slug);
    todo!("library step")
}

/// Puts library skills into agents. All of it happens, or none of it.
pub fn deploy(app: &App, slugs: &[String], targets: &[Target], mode: Option<Mode>) -> Result<()> {
    let _ = (app, slugs, targets, mode);
    todo!("library step")
}

/// Takes library skills out of agents. The library keeps them.
pub fn undeploy(
    app: &App,
    slugs: &[String],
    targets: &[Target],
    confirm: Confirm,
) -> Result<Vec<Parked>> {
    let _ = (app, slugs, targets, confirm);
    todo!("library step")
}
