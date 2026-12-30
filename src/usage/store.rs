//! Saves counts, and how far each log was read.

use std::collections::{HashMap, HashSet};

use rusqlite::{TransactionBehavior, params};

use super::log_files::{Collected, LogState};
use super::{Kind, day_text, time_text};
use crate::app::App;
use crate::error::Result;

pub struct SavedLogs {
    /// Path of the log -> how far it was read, and its state.
    pub logs: HashMap<String, (u64, LogState)>,
    /// Ids counted in any log. Continuing an old session can copy its lines
    /// into a new file, so one list covers all files, also deleted ones.
    pub seen: HashSet<String>,
}

pub fn load_logs(app: &App) -> Result<SavedLogs> {
    let db = app.db();
    let mut query = db.prepare("SELECT path, read_to, state FROM usage_logs")?;
    let mut rows = query.query([])?;
    let mut saved = SavedLogs { logs: HashMap::new(), seen: HashSet::new() };
    while let Some(row) = rows.next()? {
        let state: LogState = serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default();
        saved.seen.extend(state.seen.iter().cloned());
        // SQLite has only signed numbers, and file sizes are unsigned.
        let read_to = u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0);
        saved.logs.insert(row.get(0)?, (read_to, state));
    }
    Ok(saved)
}

/// Adds the new uses to the counts. Counts and stopping points are saved
/// together, so a crash can neither lose a run nor count it twice.
pub fn save(
    app: &App,
    agent_id: &str,
    collected: &Collected,
    known: &HashSet<String>,
) -> Result<()> {
    let mut db = app.db();
    let change = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for used in &collected.uses {
        let counts = match used.kind {
            Kind::Called => true,
            Kind::Typed => known.contains(&used.skill),
            Kind::AfterTyped => false,
        };
        if !counts {
            continue;
        }
        change.execute(
            "INSERT INTO usage_daily (agent_id, skill, project, day, runs, last_at)
             VALUES (?1, ?2, ?3, ?4, 1, ?5)
             ON CONFLICT (agent_id, skill, project, day) DO UPDATE
             SET runs = runs + 1, last_at = MAX(last_at, excluded.last_at)",
            params![agent_id, used.skill, used.project, day_text(used.at), time_text(used.at)],
        )?;
    }
    for log in &collected.logs {
        let read_to = i64::try_from(log.read_to).unwrap_or(0);
        let state = serde_json::to_string(&log.state)?;
        change.execute(
            "INSERT INTO usage_logs (path, agent_id, read_to, state) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (path) DO UPDATE SET read_to = excluded.read_to, state = excluded.state",
            params![log.path, agent_id, read_to, state],
        )?;
    }
    change.commit()?;
    Ok(())
}

/// Forgets every count and every log.
pub fn clear(app: &App) -> Result<()> {
    let mut db = app.db();
    let change = db.transaction()?;
    change.execute("DELETE FROM usage_daily", [])?;
    change.execute("DELETE FROM usage_logs", [])?;
    change.execute(
        "DELETE FROM settings WHERE key GLOB 'usage_since:*' OR key GLOB 'usage_checked:*'",
        [],
    )?;
    change.commit()?;
    Ok(())
}

/// The first day with a use of a skill, in seconds since 1970.
pub fn first_day(app: &App, agent_id: &str) -> Result<Option<i64>> {
    let sql = "SELECT MIN(day) FROM usage_daily WHERE agent_id = ?1";
    let day: Option<String> = app.db().query_row(sql, [agent_id], |row| row.get(0))?;
    Ok(day.and_then(|day| super::seconds(&format!("{day}T00:00:00Z"))))
}

/// Skills that were counted before, even if they are gone now.
pub fn counted_names(app: &App) -> Result<HashSet<String>> {
    let db = app.db();
    let mut query = db.prepare("SELECT DISTINCT skill FROM usage_daily")?;
    let names = query.query_map([], |row| row.get(0))?;
    Ok(names.collect::<rusqlite::Result<_>>()?)
}
