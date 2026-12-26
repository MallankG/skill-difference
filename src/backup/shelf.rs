//! The few things a backup needs from the library.
//!
//! It is a trait so the tests can use a simple folder instead.

use std::path::{Path, PathBuf};

use crate::app::App;
use crate::error::{Code, Error, Result};
use crate::library::{self, Confirm, Source};

pub trait Shelf {
    /// The name and folder of every library skill.
    fn skills(&self) -> Result<Vec<(String, PathBuf)>>;
    fn add(&self, slug: &str, from: &Path, source: Source) -> Result<()>;
    fn replace(&self, slug: &str, from: &Path, source: Source) -> Result<()>;
    /// Moves a skill to the trash.
    fn remove(&self, slug: &str) -> Result<()>;
}

/// The real library. Its functions take the write lock themselves, so a backup
/// must not hold it when it calls them.
pub struct Library<'a>(pub &'a App);

impl Shelf for Library<'_> {
    fn skills(&self) -> Result<Vec<(String, PathBuf)>> {
        let skills = library::list(self.0)?;
        Ok(skills.into_iter().map(|skill| (skill.slug, skill.path)).collect())
    }

    fn add(&self, slug: &str, from: &Path, source: Source) -> Result<()> {
        library::install(self.0, from, Some(slug), source)?;
        // These files may hold edits from the other computer. Without a
        // fingerprint, the next update compares them with the source first,
        // instead of replacing them without a question.
        let sql = "UPDATE library SET content_hash = '' WHERE slug = ?1 AND source_url IS NOT NULL";
        self.0.db().execute(sql, [slug])?;
        Ok(())
    }

    fn replace(&self, slug: &str, from: &Path, source: Source) -> Result<()> {
        // The old files are saved as a version, so this can be undone. Not an
        // "update": the files may hold edits from the other computer.
        library::replace(self.0, slug, from, source, "restore").map(drop)
    }

    fn remove(&self, slug: &str) -> Result<()> {
        move_to_trash(self.0, slug)
    }
}

/// The person already deleted the skill on another computer, so agents that
/// share a folder are no surprise. Copies edited here are: then the backup
/// reports the skill as skipped.
fn move_to_trash(app: &App, slug: &str) -> Result<()> {
    let confirm = Confirm { shared: true, ..Confirm::default() };
    library::delete(app, &[library::library_id(slug)], confirm).map(drop).map_err(|error| {
        match error.code {
            Code::NeedsConfirmation => Error::conflict(
                "It was deleted on another computer, but copies here were edited. \
                 Delete it here too if you agree.",
            )
            .with_details(error.details),
            _ => error,
        }
    })
}
