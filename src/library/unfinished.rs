//! Repairs work that a crash or a power cut interrupted.
//!
//! A few actions pass through a moment when a skill is not in its usual place.
//! They write down what they are doing first, and clear the note at the end. A
//! note that is still there next time means the action never finished.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::adopt::{self, Adoption};
use super::change;
use super::move_library::{self, LibraryLink};
use crate::app::{App, WriteLock};
use crate::error::Result;
use crate::files;

const SETTING: &str = "unfinished";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Work {
    /// The folder at this path is being exchanged for a new version.
    Swap(PathBuf),
    Adopt(Adoption),
    MoveLibrary {
        old: PathBuf,
        new: PathBuf,
        links: Vec<LibraryLink>,
    },
}

/// Takes the write lock and repairs first, so every action starts from a
/// healthy state.
pub fn begin(app: &App) -> Result<WriteLock> {
    let lock = app.write_lock()?;
    recover(app)?;
    Ok(lock)
}

/// For functions that only read. When the lock is taken, the unfinished work
/// is simply still going on.
pub fn recover_if_free(app: &App) {
    // Reading must still work when a repair fails. The next change reports it.
    if let Ok(Some(_)) = app.setting(SETTING)
        && let Ok(Some(_lock)) = app.try_write_lock()
    {
        let _ = recover(app);
    }
}

pub fn write_down(app: &App, work: &Work) -> Result<()> {
    app.set_setting(SETTING, Some(&serde_json::to_string(work)?))
}

pub fn finished(app: &App) -> Result<()> {
    app.set_setting(SETTING, None)
}

fn recover(app: &App) -> Result<()> {
    let Some(text) = app.setting(SETTING)? else { return Ok(()) };
    match serde_json::from_str(&text)? {
        Work::Swap(path) => change::settle(&path)?,
        Work::Adopt(adoption) => adopt::recover(app, &adoption)?,
        Work::MoveLibrary { old, new, links } => {
            move_library::recover(app, &old, &new, &links)?;
        }
    }
    finished(app)
}

/// A hidden name next to `path`. A rename to it stays on the same disk, so it
/// happens in one step.
pub fn beside(path: &Path, what: &str) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!("{}{what}-{name}", files::TEMPORARY))
}
