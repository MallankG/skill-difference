//! OpenCode: the SQLite database `~/.local/share/opencode/opencode.db`.
//!
//! OpenCode has its own `skill` tool, so these counts are exact. Its tables have
//! changed over time, and one database can hold old and new ones:
//!
//! - `part` (version 1): `{"type":"tool","tool":"skill","callID":"..",
//!   "state":{"status":"completed","input":{"name":"pdf"}}}`
//! - `session_part` (version 2): `{"type":"tool","id":"..","name":"skill",
//!   "state":{"status":"completed","input":{"id":"pdf"}}}`
//! - `session_message` (version 2): an answer with a list of such parts in
//!   `content`, or a skill the person chose: type `skill` with `{"skill":"pdf"}`,
//!   or `{"skills":[{"id":"pdf"}]}` in the person's message.
//!
//! All have `time_created` and `time_updated` in milliseconds.

use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use super::log_files::{Collected, Found, LogState, SavedLog};
use super::store::SavedLogs;
use super::{Kind, clean_name};

const DATABASE: &str = ".local/share/opencode/opencode.db";
/// Rows this close to the stopping point are read again, in case one was saved
/// a little later than its time says. Their ids stop us counting them twice.
const OVERLAP: i64 = 60 * 1000;

/// Each asks for: kind of row, data, created, updated, folder.
const QUERIES: [&str; 3] = [
    "SELECT 'part', p.data, p.time_created, p.time_updated, s.directory
     FROM part p LEFT JOIN session s ON s.id = p.session_id
     WHERE p.time_updated >= ?1 AND p.data LIKE '%\"skill\"%'",
    "SELECT 'part', p.data, p.time_created, p.time_updated, s.directory
     FROM session_part p LEFT JOIN session_v2 s ON s.id = p.session_id
     WHERE p.time_updated >= ?1 AND p.data LIKE '%\"skill\"%'",
    "SELECT m.type, m.data, m.time_created, m.time_updated, s.directory
     FROM session_message m LEFT JOIN session_v2 s ON s.id = m.session_id
     WHERE m.time_updated >= ?1 AND m.type IN ('assistant', 'skill', 'user')
       AND m.data LIKE '%\"skill%'",
];

struct Row {
    kind: String,
    data: Value,
    created: i64,
    updated: i64,
    folder: Option<String>,
}

pub fn read(home: &Path, saved: &mut SavedLogs) -> Collected {
    let mut collected = Collected::default();
    let path = home.join(DATABASE);
    let Some(db) = open(&path) else { return collected };
    collected.found = true;
    if let Some(earliest) = first_session(&db) {
        collected.note_time(earliest / 1000);
    }

    let key = path.to_string_lossy().into_owned();
    let (read_to, mut state) = saved.logs.remove(&key).unwrap_or_default();
    let read_to = i64::try_from(read_to).unwrap_or(0);
    let mut newest = read_to;
    for query in QUERIES {
        // A table that this version of OpenCode does not have is no problem.
        for row in rows(&db, query, read_to - OVERLAP).unwrap_or_default() {
            newest = newest.max(row.updated);
            state.project = row.folder.clone();
            for found in uses(&row) {
                collected.add(found, row.created / 1000, &mut state, &mut saved.seen);
            }
        }
    }
    if newest > read_to {
        let state = LogState { seen: state.seen, ..LogState::default() };
        collected.logs.push(SavedLog { path: key, read_to: newest.unsigned_abs(), state });
    }
    collected
}

/// Opens the database for reading only, so we can never damage it.
fn open(path: &Path) -> Option<Connection> {
    if !path.is_file() {
        return None;
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    db.busy_timeout(Duration::from_secs(5)).ok()?;
    // Opening does not look at the file yet. This does.
    db.query_row("SELECT COUNT(*) FROM sqlite_master", [], |_| Ok(())).ok()?;
    Some(db)
}

fn first_session(db: &Connection) -> Option<i64> {
    ["session", "session_v2"]
        .into_iter()
        .filter_map(|table| {
            let query = format!("SELECT MIN(time_created) FROM {table}");
            db.query_row(&query, [], |row| row.get::<_, Option<i64>>(0)).ok().flatten()
        })
        .min()
}

fn rows(db: &Connection, query: &str, from: i64) -> rusqlite::Result<Vec<Row>> {
    let mut query = db.prepare(query)?;
    let rows = query.query_map([from], |row| {
        Ok(Row {
            kind: row.get(0)?,
            data: serde_json::from_str(&row.get::<_, String>(1)?).unwrap_or_default(),
            created: row.get(2)?,
            updated: row.get(3)?,
            folder: row.get(4)?,
        })
    })?;
    // `flatten` skips a damaged row and keeps the rest.
    Ok(rows.flatten().collect())
}

fn uses(row: &Row) -> Vec<Found> {
    let chosen = |name: &Value| {
        let skill = clean_name(name.as_str()?)?;
        // A copied session gives messages new ids, but keeps their times.
        Some(Found { id: format!("{}:{skill}", row.created), skill, kind: Kind::Called })
    };
    let list = |field: &str| row.data[field].as_array().into_iter().flatten();
    match row.kind.as_str() {
        "part" => tool_call(&row.data).into_iter().collect(),
        "assistant" => list("content").filter_map(tool_call).collect(),
        "skill" => chosen(&row.data["skill"]).into_iter().collect(),
        _ => list("skills").filter_map(|skill| chosen(&skill["id"])).collect(),
    }
}

fn tool_call(part: &Value) -> Option<Found> {
    let tool = part["tool"].as_str().or(part["name"].as_str())?;
    let state = &part["state"];
    // A failed call did not load the skill.
    if part["type"] != "tool" || tool != "skill" || state["status"] == "error" {
        return None;
    }
    let input = &state["input"];
    let skill = clean_name(input["id"].as_str().or(input["name"].as_str())?)?;
    let id = part["callID"].as_str().or(part["id"].as_str())?;
    Some(Found { id: id.to_string(), skill, kind: Kind::Called })
}
