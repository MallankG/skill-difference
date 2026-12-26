//! Presets: named lists of library skills that are added to agents together.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::{clean_name, new_order, same_text};
use crate::app::{App, random_id};
use crate::error::{Error, Result};
use crate::library::{self, Confirm, Mode, Target};
use crate::parked::Parked;

const MAX_NAME: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: Option<String>,
    /// The library skills in it, in the person's order.
    pub slugs: Vec<String>,
}

/// A preset to save. Without an `id` it is a new one.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct PresetDraft {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    /// When missing, the old description stays. An empty text clears it.
    #[serde(default)]
    pub description: Option<String>,
    /// When missing, the old icon stays. An empty text clears it.
    #[serde(default)]
    pub icon: Option<String>,
    pub slugs: Vec<String>,
}

/// Every preset, in the person's order.
pub fn list(app: &App) -> Result<Vec<Preset>> {
    let db = app.db();
    let mut query =
        db.prepare("SELECT id, name, description, icon FROM presets ORDER BY position, name")?;
    let mut presets: Vec<Preset> = query
        .query_map([], |row| {
            Ok(Preset {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                icon: row.get(3)?,
                slugs: Vec::new(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    for preset in &mut presets {
        preset.slugs = read_slugs(&db, &preset.id)?;
    }
    Ok(presets)
}

/// Creates or changes a preset and returns its id. Touches no files: agents
/// that already have its skills keep them as they are.
pub fn save(app: &App, draft: &PresetDraft) -> Result<String> {
    let name = clean_name(&draft.name, MAX_NAME)?;
    let mut db = app.db();
    let saving = db.transaction()?;
    refuse_taken_name(&saving, &name, draft.id.as_deref())?;
    refuse_unknown_slugs(&saving, &draft.slugs)?;

    let id = match &draft.id {
        Some(id) => {
            find(&saving, id)?;
            id.clone()
        }
        None => create(&saving, &name)?,
    };
    // NULLIF turns an empty icon into "no icon".
    saving.execute(
        "UPDATE presets SET name = ?2, description = COALESCE(?3, description),
         icon = NULLIF(COALESCE(?4, icon), '') WHERE id = ?1",
        params![id, name, draft.description, draft.icon],
    )?;
    saving.execute("DELETE FROM preset_skills WHERE preset_id = ?1", [&id])?;
    for (position, slug) in (0_i64..).zip(&draft.slugs) {
        // `OR IGNORE` keeps only the first of a repeated skill.
        saving.execute(
            "INSERT OR IGNORE INTO preset_skills (preset_id, slug, position) VALUES (?1, ?2, ?3)",
            params![id, slug, position],
        )?;
    }
    saving.commit()?;
    Ok(id)
}

/// Deletes the list only. Skills stay in the library and in agents.
pub fn delete(app: &App, id: &str) -> Result<()> {
    let db = app.db();
    find(&db, id)?;
    db.execute("DELETE FROM presets WHERE id = ?1", [id])?;
    Ok(())
}

/// Puts presets in this order. Presets that are not named follow after them.
pub fn order(app: &App, ids: &[String]) -> Result<()> {
    let current: Vec<String> = list(app)?.into_iter().map(|preset| preset.id).collect();
    let ids = new_order(&current, ids)?;
    let mut db = app.db();
    let saving = db.transaction()?;
    for (position, id) in (0_i64..).zip(&ids) {
        saving.execute("UPDATE presets SET position = ?2 WHERE id = ?1", params![id, position])?;
    }
    saving.commit()?;
    Ok(())
}

/// Adds every skill of the preset to the targets.
pub fn add_to(app: &App, id: &str, targets: &[Target], mode: Option<Mode>) -> Result<()> {
    let slugs = slugs_of(app, id)?;
    if slugs.is_empty() {
        return Err(Error::invalid("This preset has no skills yet."));
    }
    library::deploy(app, &slugs, targets, mode)
}

/// Takes every skill of the preset out of the targets. The library keeps them.
pub fn remove_from(
    app: &App,
    id: &str,
    targets: &[Target],
    confirm: Confirm,
) -> Result<Vec<Parked>> {
    let slugs = slugs_of(app, id)?;
    if slugs.is_empty() {
        return Ok(Vec::new());
    }
    library::undeploy(app, &slugs, targets, confirm)
}

/// Reads the skills of one preset. The database is free again when it returns,
/// so the library can use it.
fn slugs_of(app: &App, id: &str) -> Result<Vec<String>> {
    let db = app.db();
    find(&db, id)?;
    read_slugs(&db, id)
}

fn read_slugs(db: &Connection, id: &str) -> Result<Vec<String>> {
    let mut query =
        db.prepare("SELECT slug FROM preset_skills WHERE preset_id = ?1 ORDER BY position")?;
    let slugs = query.query_map([id], |row| row.get(0))?;
    Ok(slugs.collect::<rusqlite::Result<_>>()?)
}

/// Fails when there is no such preset.
fn find(db: &Connection, id: &str) -> Result<()> {
    db.query_row("SELECT 1 FROM presets WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .ok_or_else(|| Error::not_found("That preset no longer exists."))
}

fn create(db: &Connection, name: &str) -> Result<String> {
    let id = random_id();
    db.execute(
        "INSERT INTO presets (id, name, position)
         VALUES (?1, ?2, (SELECT COALESCE(MAX(position) + 1, 0) FROM presets))",
        [&id, name],
    )?;
    Ok(id)
}

fn refuse_taken_name(db: &Connection, name: &str, own_id: Option<&str>) -> Result<()> {
    let mut query = db.prepare("SELECT id, name FROM presets")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let (id, other): (String, String) = (row.get(0)?, row.get(1)?);
        if own_id != Some(id.as_str()) && same_text(&other, name) {
            return Err(Error::conflict(format!("There is already a preset called {other}.")));
        }
    }
    Ok(())
}

fn refuse_unknown_slugs(db: &Connection, slugs: &[String]) -> Result<()> {
    let mut query = db.prepare("SELECT 1 FROM library WHERE slug = ?1")?;
    let mut unknown = Vec::new();
    for slug in slugs {
        if !query.exists([slug])? {
            unknown.push(slug.clone());
        }
    }
    if unknown.is_empty() {
        return Ok(());
    }
    Err(Error::not_found("These skills are not in the library.").with_details(unknown))
}
