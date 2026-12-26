//! Everything the library reads from and writes to the database.
//!
//! No function here keeps the database guard after it returns.

use std::path::PathBuf;

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize};

use super::places::Project;
use super::{Deployment, LibrarySkill, Mode, Source, SourceKind, Version, library_id};
use crate::app::App;
use crate::error::{Error, Result};

const SKILL_COLUMNS: &str = "slug, content_hash, source_kind, source_url, source_ref,
    source_subpath, source_revision, update_status, update_detail, checked_at,
    created_at, updated_at";
const DEPLOYMENT_COLUMNS: &str = "slug, agent_id, project_id, path, mode, content_hash";

/// The rows about one skill that an action removes. They are stored with the
/// parked files, so that undo can put them back.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct SavedSkill {
    pub id: String,
    pub library: Option<LibrarySkill>,
    pub deployments: Vec<Deployment>,
    pub presets: Vec<PresetSpot>,
    pub label: Option<Label>,
    pub tags: Vec<String>,
    /// Oldest first.
    pub versions: Vec<Version>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PresetSpot {
    pub preset_id: String,
    pub position: i64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Label {
    pub note: String,
    pub starred: bool,
}

// Library skills

pub fn skills(app: &App) -> Result<Vec<LibrarySkill>> {
    let library = app.library()?;
    let db = app.db();
    let mut query = db.prepare(&format!("SELECT {SKILL_COLUMNS} FROM library ORDER BY slug"))?;
    let mut skills = query.query_map([], read_skill)?.collect::<rusqlite::Result<Vec<_>>>()?;
    for skill in &mut skills {
        skill.path = library.join(&skill.slug);
    }
    Ok(skills)
}

pub fn skill(app: &App, slug: &str) -> Result<LibrarySkill> {
    let library = app.library()?;
    let mut skill = find_skill(&app.db(), slug)?
        .ok_or_else(|| Error::not_found(format!("The library has no skill called {slug}.")))?;
    skill.path = library.join(&skill.slug);
    Ok(skill)
}

pub fn has_skill(app: &App, slug: &str) -> Result<bool> {
    Ok(find_skill(&app.db(), slug)?.is_some())
}

/// The path is left empty: the caller knows where the library is.
fn find_skill(db: &Connection, slug: &str) -> Result<Option<LibrarySkill>> {
    let sql = format!("SELECT {SKILL_COLUMNS} FROM library WHERE slug = ?1");
    Ok(db.query_row(&sql, [slug], read_skill).optional()?)
}

fn read_skill(row: &Row) -> rusqlite::Result<LibrarySkill> {
    let kind: String = row.get(2)?;
    Ok(LibrarySkill {
        slug: row.get(0)?,
        path: PathBuf::new(),
        content_hash: row.get(1)?,
        source: Source {
            kind: match kind.as_str() {
                "archive" => SourceKind::Archive,
                "git" => SourceKind::Git,
                "skills_sh" => SourceKind::SkillsSh,
                _ => SourceKind::Local,
            },
            url: row.get(3)?,
            reference: row.get(4)?,
            subpath: row.get(5)?,
            revision: row.get(6)?,
        },
        update_status: row.get(7)?,
        update_detail: row.get(8)?,
        checked_at: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
    })
}

fn kind_text(kind: &SourceKind) -> &'static str {
    match kind {
        SourceKind::Local => "local",
        SourceKind::Archive => "archive",
        SourceKind::Git => "git",
        SourceKind::SkillsSh => "skills_sh",
    }
}

pub fn add_skill(app: &App, skill: &LibrarySkill) -> Result<()> {
    insert_skill(&app.db(), skill)
}

fn insert_skill(db: &Connection, skill: &LibrarySkill) -> Result<()> {
    db.execute(
        &format!(
            "INSERT OR IGNORE INTO library ({SKILL_COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"
        ),
        params![
            skill.slug,
            skill.content_hash,
            kind_text(&skill.source.kind),
            skill.source.url,
            skill.source.reference,
            skill.source.subpath,
            skill.source.revision,
            skill.update_status,
            skill.update_detail,
            skill.checked_at,
            skill.created_at,
            skill.updated_at
        ],
    )?;
    Ok(())
}

/// Saves a changed skill. The slug and the creation time never change.
pub fn save_skill(app: &App, skill: &LibrarySkill) -> Result<()> {
    app.db().execute(
        "UPDATE library SET content_hash = ?2, source_kind = ?3, source_url = ?4,
             source_ref = ?5, source_subpath = ?6, source_revision = ?7,
             update_status = ?8, update_detail = ?9, checked_at = ?10, updated_at = ?11
         WHERE slug = ?1",
        params![
            skill.slug,
            skill.content_hash,
            kind_text(&skill.source.kind),
            skill.source.url,
            skill.source.reference,
            skill.source.subpath,
            skill.source.revision,
            skill.update_status,
            skill.update_detail,
            skill.checked_at,
            skill.updated_at
        ],
    )?;
    Ok(())
}

// Deployments

pub fn deployments(app: &App) -> Result<Vec<Deployment>> {
    read_deployments(&app.db())
}

pub fn deployments_of(app: &App, slug: &str) -> Result<Vec<Deployment>> {
    let mut rows = deployments(app)?;
    rows.retain(|row| row.slug == slug);
    Ok(rows)
}

fn read_deployments(db: &Connection) -> Result<Vec<Deployment>> {
    let mut query = db.prepare(&format!(
        "SELECT {DEPLOYMENT_COLUMNS} FROM deployments ORDER BY slug, agent_id, project_id"
    ))?;
    let rows = query.query_map([], |row| {
        let project_id: String = row.get(2)?;
        let path: String = row.get(3)?;
        let mode: String = row.get(4)?;
        Ok(Deployment {
            slug: row.get(0)?,
            agent_id: row.get(1)?,
            project_id: Some(project_id).filter(|id| !id.is_empty()),
            path: PathBuf::from(path),
            mode: if mode == "copy" { Mode::Copy } else { Mode::Link },
            content_hash: row.get(5)?,
            present: false,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Adds or corrects rows. All of them, or none.
pub fn save_deployments(app: &App, rows: &[Deployment]) -> Result<()> {
    in_transaction(app, |db| rows.iter().try_for_each(|row| save_deployment(db, row)))
}

fn save_deployment(db: &Connection, row: &Deployment) -> Result<()> {
    db.execute(
        &format!(
            "INSERT INTO deployments ({DEPLOYMENT_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (slug, agent_id, project_id) DO UPDATE SET
                 path = excluded.path, mode = excluded.mode, content_hash = excluded.content_hash"
        ),
        params![
            row.slug,
            row.agent_id,
            row.project_id.as_deref().unwrap_or_default(),
            row.path.to_string_lossy(),
            mode_text(row.mode),
            row.content_hash
        ],
    )?;
    Ok(())
}

fn mode_text(mode: Mode) -> &'static str {
    match mode {
        Mode::Link => "link",
        Mode::Copy => "copy",
    }
}

// Adopting

/// Turns a disk skill into a library skill. Its labels, tags and versions get
/// the new id.
pub fn adopt(app: &App, old_id: &str, skill: &LibrarySkill, rows: &[Deployment]) -> Result<()> {
    in_transaction(app, |db| {
        insert_skill(db, skill)?;
        for row in rows {
            save_deployment(db, row)?;
        }
        let new_id = library_id(&skill.slug);
        db.execute(
            "UPDATE OR REPLACE skill_labels SET skill_id = ?2 WHERE skill_id = ?1",
            [old_id, &new_id],
        )?;
        db.execute(
            "UPDATE OR REPLACE skill_tags SET skill_id = ?2 WHERE skill_id = ?1",
            [old_id, &new_id],
        )?;
        db.execute("UPDATE versions SET slug = ?2 WHERE slug = ?1", [old_id, &skill.slug])?;
        Ok(())
    })
}

// Versions. `key` is the slug, or the whole id for a skill outside the library.

/// Newest first.
pub fn versions(app: &App, key: &str) -> Result<Vec<Version>> {
    read_versions(&app.db(), key)
}

fn read_versions(db: &Connection, key: &str) -> Result<Vec<Version>> {
    let mut query = db.prepare(
        "SELECT id, at, reason, content_hash FROM versions WHERE slug = ?1
         ORDER BY at DESC, rowid DESC",
    )?;
    let rows = query.query_map([key], |row| {
        Ok(Version {
            id: row.get(0)?,
            at: row.get(1)?,
            reason: row.get(2)?,
            content_hash: row.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn add_version(app: &App, key: &str, version: &Version) -> Result<()> {
    insert_version(&app.db(), key, version)
}

fn insert_version(db: &Connection, key: &str, version: &Version) -> Result<()> {
    db.execute(
        "INSERT OR IGNORE INTO versions (id, slug, at, reason, content_hash)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![version.id, key, version.at, version.reason, version.content_hash],
    )?;
    Ok(())
}

pub fn remove_version(app: &App, id: &str) -> Result<()> {
    app.db().execute("DELETE FROM versions WHERE id = ?1", [id])?;
    Ok(())
}

// Removing and restoring

/// The name a skill has in the `versions` table.
pub fn version_key(id: &str) -> &str {
    id.strip_prefix("lib:").unwrap_or(id)
}

/// Every row about a skill. For a skill outside the library, the caller adds
/// the deployments, because those belong to a path.
pub fn snapshot(app: &App, id: &str) -> Result<SavedSkill> {
    let db = app.db();
    let mut saved = SavedSkill { id: id.to_string(), ..Default::default() };
    if let Some(slug) = id.strip_prefix("lib:") {
        saved.library = find_skill(&db, slug)?;
        saved.deployments = read_deployments(&db)?;
        saved.deployments.retain(|row| row.slug == slug);
        let mut query = db.prepare(
            "SELECT preset_id, position FROM preset_skills WHERE slug = ?1 ORDER BY preset_id",
        )?;
        saved.presets = query
            .query_map([slug], |row| {
                Ok(PresetSpot { preset_id: row.get(0)?, position: row.get(1)? })
            })?
            .collect::<rusqlite::Result<_>>()?;
    }
    saved.label = db
        .query_row("SELECT note, starred FROM skill_labels WHERE skill_id = ?1", [id], |row| {
            Ok(Label { note: row.get(0)?, starred: row.get(1)? })
        })
        .optional()?;
    let mut query = db.prepare("SELECT tag FROM skill_tags WHERE skill_id = ?1 ORDER BY tag")?;
    saved.tags = query.query_map([id], |row| row.get(0))?.collect::<rusqlite::Result<_>>()?;
    saved.versions = read_versions(&db, version_key(id))?;
    saved.versions.reverse();
    Ok(saved)
}

/// Removes exactly the rows in `saved`.
pub fn remove(app: &App, saved: &[SavedSkill]) -> Result<()> {
    in_transaction(app, |db| saved.iter().try_for_each(|skill| remove_one(db, skill)))
}

/// Puts the rows in `saved` back. Rows that exist already are kept as they are.
pub fn restore(app: &App, saved: &[SavedSkill]) -> Result<()> {
    in_transaction(app, |db| saved.iter().try_for_each(|skill| restore_one(db, skill)))
}

/// Takes back a `restore`: `before` holds the rows from just before it.
pub fn unrestore(app: &App, saved: &[SavedSkill], before: &[SavedSkill]) -> Result<()> {
    in_transaction(app, |db| {
        saved.iter().try_for_each(|skill| remove_one(db, skill))?;
        before.iter().try_for_each(|skill| restore_one(db, skill))
    })
}

fn remove_one(db: &Connection, saved: &SavedSkill) -> Result<()> {
    for row in &saved.deployments {
        db.execute(
            "DELETE FROM deployments WHERE slug = ?1 AND agent_id = ?2 AND project_id = ?3",
            params![row.slug, row.agent_id, row.project_id.as_deref().unwrap_or_default()],
        )?;
    }
    if let Some(skill) = &saved.library {
        // Its rows in `deployments` and `preset_skills` go with it.
        db.execute("DELETE FROM library WHERE slug = ?1", [&skill.slug])?;
    }
    if saved.label.is_some() {
        db.execute("DELETE FROM skill_labels WHERE skill_id = ?1", [&saved.id])?;
    }
    for tag in &saved.tags {
        db.execute("DELETE FROM skill_tags WHERE skill_id = ?1 AND tag = ?2", [&saved.id, tag])?;
    }
    for version in &saved.versions {
        db.execute("DELETE FROM versions WHERE id = ?1", [&version.id])?;
    }
    Ok(())
}

fn restore_one(db: &Connection, saved: &SavedSkill) -> Result<()> {
    if let Some(skill) = &saved.library {
        insert_skill(db, skill)?;
        for spot in &saved.presets {
            // The preset may have been deleted in the meantime.
            db.execute(
                "INSERT OR IGNORE INTO preset_skills (preset_id, slug, position)
                 SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM presets WHERE id = ?1)",
                params![spot.preset_id, skill.slug, spot.position],
            )?;
        }
    }
    for row in &saved.deployments {
        let known = find_skill(db, &row.slug)?.is_some();
        let taken: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM deployments
                 WHERE slug = ?1 AND agent_id = ?2 AND project_id = ?3)",
            params![row.slug, row.agent_id, row.project_id.as_deref().unwrap_or_default()],
            |found| found.get(0),
        )?;
        // Without its library skill, a copy is an ordinary skill on disk.
        if known && !taken {
            save_deployment(db, row)?;
        }
    }
    if let Some(label) = &saved.label {
        db.execute(
            "INSERT OR IGNORE INTO skill_labels (skill_id, note, starred) VALUES (?1, ?2, ?3)",
            params![saved.id, label.note, label.starred],
        )?;
    }
    for tag in &saved.tags {
        db.execute(
            "INSERT OR IGNORE INTO skill_tags (skill_id, tag) VALUES (?1, ?2)",
            [&saved.id, tag],
        )?;
    }
    for version in &saved.versions {
        insert_version(db, version_key(&saved.id), version)?;
    }
    Ok(())
}

pub fn projects(app: &App) -> Result<Vec<Project>> {
    let db = app.db();
    let mut query = db.prepare("SELECT id, path, kind FROM projects ORDER BY position, id")?;
    let rows = query.query_map([], |row| {
        let path: String = row.get(1)?;
        let kind: String = row.get(2)?;
        Ok(Project { id: row.get(0)?, path: PathBuf::from(path), linked: kind == "linked" })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Runs several changes as one: all of them are saved, or none.
fn in_transaction(app: &App, work: impl FnOnce(&Transaction) -> Result<()>) -> Result<()> {
    let mut db = app.db();
    // Dropping the transaction without a commit undoes everything in it.
    let transaction = db.transaction()?;
    work(&transaction)?;
    transaction.commit()?;
    Ok(())
}
