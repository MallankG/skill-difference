//! Moves things out of the way instead of deleting them.
//!
//! Both "delete" and "switch off" use this. Each parked item keeps a
//! `manifest.json` next to its files, so it can be put back exactly.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::{App, now, random_id};
use crate::error::{Error, Result};
use crate::files;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Trash,
    Off,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Trash => "trash",
            Kind::Off => "off",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Parked {
    pub id: String,
    pub kind: Kind,
    /// Usually the skill's name.
    pub label: String,
    pub at: String,
    pub items: Vec<Item>,
    /// Whatever the caller needs to restore its own database rows.
    pub extra: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub original: PathBuf,
    /// Set when the item was a link. Only the link was removed.
    pub link_target: Option<PathBuf>,
}

/// Moves every path away together. If one fails, the others are put back.
pub fn park(app: &App, kind: Kind, label: &str, paths: &[PathBuf], extra: Value) -> Result<Parked> {
    let mut items = Vec::new();
    for path in paths {
        if !files::occupied(path) {
            return Err(Error::not_found(format!("{} is not there.", path.display())));
        }
        let link_target = if files::is_link(path) {
            Some(files::link_target(path).map_err(|error| Error::io(path, error))?)
        } else {
            None
        };
        items.push(Item { original: path.clone(), link_target });
    }
    let parked =
        Parked { id: random_id(), kind, label: label.to_string(), at: now(), items, extra };

    // The manifest comes first. If the computer stops halfway, it says what
    // was going on.
    let folder = folder(app, &parked.id);
    let manifest = serde_json::to_vec_pretty(&parked)?;
    files::write_file(&folder.join("manifest.json"), &manifest)?;
    app.db().execute(
        "INSERT INTO parked (id, kind, label, at, extra) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![parked.id, kind.as_str(), label, parked.at, parked.extra.to_string()],
    )?;

    for (index, item) in parked.items.iter().enumerate() {
        let moved = match item.link_target {
            Some(_) => files::remove_link(&item.original),
            None => files::move_path(&item.original, &folder.join(index.to_string())),
        };
        if let Err(error) = moved {
            put_back(&folder, &parked.items[..index])?;
            forget(app, &parked.id)?;
            return Err(error);
        }
    }
    Ok(parked)
}

/// Puts everything back where it was. Changes nothing if a place is taken.
pub fn restore(app: &App, id: &str) -> Result<Parked> {
    let parked = get(app, id)?;
    check_free(app, &parked)?;
    let folder = folder(app, id);
    // Items that never left, or are back since an earlier try, are not ours to
    // take away again when something fails.
    let was_there: Vec<bool> = parked
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| match item.link_target {
            Some(_) => already_back(item),
            None => !folder.join(index.to_string()).exists(),
        })
        .collect();
    let restored = put_back(&folder, &parked.items).and_then(|()| forget_row(app, id));
    if let Err(error) = restored {
        take_away_again(&folder, &parked.items, &was_there)?;
        return Err(error);
    }
    // Only the manifest is left in there, so a failure does not matter.
    let _ = fs::remove_dir_all(&folder);
    Ok(parked)
}

/// Fails with `Conflict` when something else is in one of the old places.
pub fn check_free(app: &App, parked: &Parked) -> Result<()> {
    let folder = folder(app, &parked.id);
    let taken: Vec<String> = parked
        .items
        .iter()
        .enumerate()
        // An item that never left is already in place.
        .filter(|(index, item)| {
            item.link_target.is_some() || folder.join(index.to_string()).exists()
        })
        .filter(|(_, item)| files::occupied(&item.original) && !already_back(item))
        .map(|(_, item)| item.original.display().to_string())
        .collect();
    if !taken.is_empty() {
        return Err(Error::conflict("Something else is now in the old place.").with_details(taken));
    }
    Ok(())
}

/// Corrects stored paths after the library folder moved from `old` to `new`.
pub fn library_moved(app: &App, old: &Path, new: &Path) -> Result<()> {
    let moved = |path: &Path| path.strip_prefix(old).ok().map(|rest| new.join(rest));
    for mut parked in list(app, Kind::Trash)?.into_iter().chain(list(app, Kind::Off)?) {
        let mut changed = false;
        for item in &mut parked.items {
            if let Some(path) = moved(&item.original) {
                item.original = path;
                changed = true;
            }
            if let Some(path) = item.link_target.as_deref().and_then(moved) {
                item.link_target = Some(path);
                changed = true;
            }
        }
        if changed {
            let manifest = serde_json::to_vec_pretty(&parked)?;
            files::write_file(&folder(app, &parked.id).join("manifest.json"), &manifest)?;
        }
    }
    Ok(())
}

/// Deletes for good. Only for things in the trash.
pub fn delete_forever(app: &App, id: &str) -> Result<()> {
    if get(app, id)?.kind != Kind::Trash {
        return Err(Error::invalid("Only items in the trash can be deleted for good."));
    }
    forget(app, id)
}

pub fn list(app: &App, kind: Kind) -> Result<Vec<Parked>> {
    let ids: Vec<String> = {
        let db = app.db();
        let mut query =
            db.prepare("SELECT id FROM parked WHERE kind = ?1 ORDER BY at DESC, rowid DESC")?;
        query.query_map([kind.as_str()], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    // Someone may have emptied the folder by hand. Then there is nothing left to
    // bring back, and one missing item must not stop everything else.
    let is_there = |id: &&String| folder(app, id).join("manifest.json").exists();
    ids.iter().filter(is_there).map(|id| get(app, id)).collect()
}

pub fn get(app: &App, id: &str) -> Result<Parked> {
    // Asking the database first also stops ids such as `../..`.
    let known: Option<String> = app
        .db()
        .query_row("SELECT id FROM parked WHERE id = ?1", [id], |row| row.get(0))
        .optional()?;
    let id = known.ok_or_else(|| Error::not_found("That item is no longer stored."))?;
    let path = folder(app, &id).join("manifest.json");
    let manifest = fs::read(&path).map_err(|error| Error::io(&path, error))?;
    Ok(serde_json::from_slice(&manifest)?)
}

/// Where the files of item number `index` are kept.
pub fn stored_path(app: &App, id: &str, index: usize) -> PathBuf {
    folder(app, id).join(index.to_string())
}

fn put_back(folder: &Path, items: &[Item]) -> Result<()> {
    for (index, item) in items.iter().enumerate() {
        let stored = folder.join(index.to_string());
        match &item.link_target {
            Some(_) if already_back(item) => {}
            Some(target) => files::link_folder(target, &item.original)?,
            None if stored.exists() => files::move_path(&stored, &item.original)?,
            None => {}
        }
    }
    Ok(())
}

/// Undoes a `put_back` that stopped halfway.
fn take_away_again(folder: &Path, items: &[Item], was_there: &[bool]) -> Result<()> {
    for (index, item) in items.iter().enumerate() {
        let stored = folder.join(index.to_string());
        if was_there[index] {
            continue;
        }
        match item.link_target {
            Some(_) if already_back(item) => {
                files::remove_link(&item.original)?;
            }
            // `check_free` made sure that what is there now came from us.
            None if !stored.exists() && files::occupied(&item.original) => {
                files::move_path(&item.original, &stored)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn already_back(item: &Item) -> bool {
    item.link_target.is_some() && files::link_target(&item.original).ok() == item.link_target
}

fn forget(app: &App, id: &str) -> Result<()> {
    // The row goes first: a row without files would break the whole list.
    forget_row(app, id)?;
    let folder = folder(app, id);
    fs::remove_dir_all(&folder).map_err(|error| Error::io(&folder, error))
}

fn forget_row(app: &App, id: &str) -> Result<()> {
    app.db().execute("DELETE FROM parked WHERE id = ?1", [id])?;
    Ok(())
}

fn folder(app: &App, id: &str) -> PathBuf {
    app.data.join("parked").join(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::Code;

    fn setup() -> (tempfile::TempDir, App, PathBuf, PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        let skill = app.home.join("skills/pdf");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "hello").unwrap();
        let link = app.home.join("other/pdf");
        files::link_folder(&skill, &link).unwrap();
        (home, app, skill, link)
    }

    #[test]
    fn parked_things_come_back_exactly() {
        let (_home, app, skill, link) = setup();
        let before = files::hash_folder(&skill).unwrap();
        let paths = [link.clone(), skill.clone()];
        let parked = park(&app, Kind::Trash, "pdf", &paths, Value::Null).unwrap();
        assert!(!files::occupied(&skill) && !files::occupied(&link));
        assert_eq!(list(&app, Kind::Trash).unwrap().len(), 1);

        restore(&app, &parked.id).unwrap();
        assert_eq!(files::hash_folder(&skill).unwrap(), before);
        assert!(files::is_link(&link) && link.join("SKILL.md").exists());
        assert!(list(&app, Kind::Trash).unwrap().is_empty());
    }

    #[test]
    fn restoring_never_overwrites() {
        let (_home, app, skill, _link) = setup();
        let parked =
            park(&app, Kind::Off, "pdf", std::slice::from_ref(&skill), Value::Null).unwrap();
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "new").unwrap();
        assert_eq!(restore(&app, &parked.id).unwrap_err().code, Code::Conflict);
        assert_eq!(fs::read(skill.join("SKILL.md")).unwrap(), b"new");
        assert_eq!(list(&app, Kind::Off).unwrap().len(), 1);
    }

    #[test]
    fn a_missing_path_stops_everything() {
        let (_home, app, skill, _link) = setup();
        let paths = [skill.clone(), app.home.join("nope")];
        assert!(park(&app, Kind::Trash, "pdf", &paths, Value::Null).is_err());
        assert!(skill.join("SKILL.md").exists());
        assert!(list(&app, Kind::Trash).unwrap().is_empty());
    }

    #[test]
    fn an_item_that_was_deleted_by_hand_does_not_hide_the_others() {
        let (_home, app, skill, link) = setup();
        let gone = park(&app, Kind::Trash, "link", &[link], Value::Null).unwrap();
        let kept = park(&app, Kind::Trash, "pdf", &[skill], Value::Null).unwrap();
        fs::remove_dir_all(folder(&app, &gone.id)).unwrap();
        let found = list(&app, Kind::Trash).unwrap();
        assert_eq!(found.iter().map(|item| &item.id).collect::<Vec<_>>(), [&kept.id]);
    }

    #[test]
    fn switched_off_skills_cannot_be_deleted_for_good() {
        let (_home, app, skill, _link) = setup();
        let parked = park(&app, Kind::Off, "pdf", &[skill], Value::Null).unwrap();
        assert!(delete_forever(&app, &parked.id).is_err());
        assert!(get(&app, "../..").is_err());
    }
}
