//! Where things live, and the database shared by every feature.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::catalog::FactCache;
use crate::error::{Code, Error, Result};
use crate::files;

/// The folder inside home that holds our own data.
pub const DATA_FOLDER: &str = ".skill-difference";
const SCHEMA_VERSION: i64 = 1;

/// Every feature takes `&App`. Tests make one inside a temporary folder, so
/// they never touch real files.
pub struct App {
    pub home: PathBuf,
    pub data: PathBuf,
    db: Mutex<Connection>,
    /// What the catalog worked out about folders that did not change since.
    pub(crate) facts: FactCache,
}

/// Held while files change. Dropping it lets other copies of the program in.
pub struct WriteLock {
    _file: File,
}

impl App {
    pub fn open(home: &Path) -> Result<Self> {
        let home = files::canonicalize(home).map_err(|error| Error::io(home, error))?;
        let data = home.join(DATA_FOLDER);
        fs::create_dir_all(&data).map_err(|error| Error::io(&data, error))?;
        make_private(&data)?;

        let db = Connection::open(data.join("data.sqlite"))?;
        db.busy_timeout(Duration::from_secs(10))?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "foreign_keys", true)?;
        create_tables(&db)?;

        Ok(Self { home, data, db: Mutex::new(db), facts: FactCache::default() })
    }

    /// The database. Drop the guard before calling another function that also
    /// needs it, or the program waits for itself forever.
    pub fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Waits until no other copy of the program is changing files. Take it once,
    /// in the outermost function that changes something.
    pub fn write_lock(&self) -> Result<WriteLock> {
        let path = self.data.join("write.lock");
        let file = File::create(&path).map_err(|error| Error::io(&path, error))?;
        file.lock().map_err(|error| Error::io(&path, error))?;
        Ok(WriteLock { _file: file })
    }

    /// Like `write_lock`, but gives `None` at once when someone else holds it.
    pub fn try_write_lock(&self) -> Result<Option<WriteLock>> {
        let path = self.data.join("write.lock");
        let file = File::create(&path).map_err(|error| Error::io(&path, error))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(WriteLock { _file: file })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(Error::io(&path, error)),
        }
    }

    /// The folder that holds skills this tool manages.
    pub fn library(&self) -> Result<PathBuf> {
        Ok(match self.setting("library_path")? {
            Some(path) => PathBuf::from(path),
            None => self.data.join("library"),
        })
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .db()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0))
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        match value {
            Some(value) => self.db().execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?,
            None => self.db().execute("DELETE FROM settings WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    /// Adds a line to the activity log.
    pub fn record(&self, action: &str, detail: &str) -> Result<()> {
        self.db().execute(
            "INSERT INTO activity (at, action, detail) VALUES (?1, ?2, ?3)",
            params![now(), action, detail],
        )?;
        Ok(())
    }

    /// The newest lines of the activity log, newest first.
    pub fn activity(&self, limit: u32) -> Result<Vec<Activity>> {
        let db = self.db();
        let mut query =
            db.prepare("SELECT at, action, detail FROM activity ORDER BY id DESC LIMIT ?1")?;
        let lines = query.query_map([limit], |row| {
            Ok(Activity { at: row.get(0)?, action: row.get(1)?, detail: row.get(2)? })
        })?;
        Ok(lines.collect::<rusqlite::Result<_>>()?)
    }
}

/// One line of the activity log.
#[derive(Debug, Serialize)]
pub struct Activity {
    pub at: String,
    pub action: String,
    pub detail: String,
}

/// The current time as text, such as `2026-12-26T04:00:00Z`. Sorts correctly.
pub fn now() -> String {
    let now = time::OffsetDateTime::now_utc().replace_nanosecond(0).expect("0 is valid");
    now.format(&time::format_description::well_known::Rfc3339)
        .expect("the current time can always be written")
}

/// A random name of 16 letters and digits.
pub fn random_id() -> String {
    let mut bytes = [0u8; 8];
    getrandom::fill(&mut bytes).expect("the system can make random numbers");
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Only this user may open the folder.
fn make_private(folder: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))
            .map_err(|error| Error::io(folder, error))?;
    }
    #[cfg(not(unix))]
    let _ = folder;
    Ok(())
}

fn create_tables(db: &Connection) -> Result<()> {
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(Error::new(
            Code::Unsupported,
            "Your data was saved by a newer version of Skill Difference. Please update.",
        ));
    }
    if version == SCHEMA_VERSION {
        return Ok(());
    }
    db.execute_batch(&format!(
        "BEGIN IMMEDIATE;\n{}\nPRAGMA user_version = {SCHEMA_VERSION};\nCOMMIT;",
        include_str!("schema.sql")
    ))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_reopening() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        app.set_setting("theme", Some("dark")).unwrap();
        drop(app);
        let app = App::open(home.path()).unwrap();
        assert_eq!(app.setting("theme").unwrap().as_deref(), Some("dark"));
        app.set_setting("theme", None).unwrap();
        assert_eq!(app.setting("theme").unwrap(), None);
    }

    #[test]
    fn refuses_data_from_a_newer_version() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        app.db().pragma_update(None, "user_version", 99).unwrap();
        drop(app);
        assert_eq!(App::open(home.path()).err().unwrap().code, Code::Unsupported);
    }
}
