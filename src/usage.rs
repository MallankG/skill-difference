//! Counts how often each skill was used, from logs on this computer.
//!
//! Only four agents keep logs that show this. Each has its own reader below.
//! We save counts and nothing else: the skill's name, the project folder, the
//! day, the number of runs and the time of the last one. Text from a
//! conversation is never saved. Counts stay after an agent deletes its logs.

mod claude;
mod codex;
mod log_files;
mod opencode;
mod pi;
mod store;

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime, UtcOffset};

use crate::app::App;
use crate::error::{Error, Result};
use crate::metadata::Problem;
use crate::scan::{self, Skill};
use log_files::Collected;

/// Claude Code deletes logs after this many days, unless its settings differ.
const CLAUDE_KEEPS_DAYS: i64 = 30;

/// When all logs were last read, in the `settings` table.
const REFRESHED_AT: &str = "usage_refreshed";
const FRESH_SECONDS: i64 = 5 * 60;
/// `true`, `false`, or nothing while the person has not answered.
const READ_LOGS: &str = "read_logs";

/// How far an agent's counts can be trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Quality {
    /// The agent writes down every use of a skill.
    Exact,
    /// We count how often the agent opened the skill's file.
    Estimate,
    /// The agent has no log we can read.
    None,
}

#[derive(Debug, Serialize)]
pub struct Refreshed {
    /// Logs that had something new in them.
    pub logs_read: usize,
    pub agents: Vec<AgentLogs>,
}

#[derive(Debug, Serialize)]
pub struct AgentLogs {
    pub agent_id: String,
    pub quality: Quality,
    /// False when there are no logs on this computer.
    pub found: bool,
}

/// How often one skill was used.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SkillUsage {
    pub runs: i64,
    pub runs_30d: i64,
    pub last_at: Option<String>,
    pub agents: Vec<String>,
}

/// By the name the logs use for a skill: one entry for each agent.
pub type Summary = BTreeMap<String, Vec<SkillUsage>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    Skill,
    Agent,
    Project,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Point {
    pub day: String,
    pub key: String,
    pub runs: i64,
}

pub fn quality(agent_id: &str) -> Quality {
    match agent_id {
        "claude-code" | "opencode" => Quality::Exact,
        "codex" | "pi" => Quality::Estimate,
        _ => Quality::None,
    }
}

/// Logs hold whole conversations, so nobody reads them before the person said
/// yes. `None` means that they have not answered yet.
pub fn permission(app: &App) -> Result<Option<bool>> {
    Ok(app.setting(READ_LOGS)?.map(|answer| answer == "true"))
}

pub fn is_allowed(app: &App) -> Result<bool> {
    Ok(permission(app)? == Some(true))
}

pub fn allow(app: &App, yes: bool) -> Result<()> {
    app.set_setting(READ_LOGS, Some(if yes { "true" } else { "false" }))
}

/// Deletes every count, and what we remember about the logs.
pub fn forget(app: &App) -> Result<()> {
    let _lock = lock(app)?;
    store::clear(app)?;
    app.set_setting(REFRESHED_AT, None)
}

/// Like `refresh`, but only with permission.
pub fn refresh_if_allowed(app: &App) -> Result<Refreshed> {
    if is_allowed(app)? {
        return refresh(app);
    }
    Ok(Refreshed { logs_read: 0, agents: Vec::new() })
}

/// Reads what is new in every log and adds it to the saved counts. Ask
/// `is_allowed` first.
pub fn refresh(app: &App) -> Result<Refreshed> {
    // Two copies of the program must not count the same lines at the same time.
    // This does not use `app.write_lock`, because no skill changes and the first
    // reading can take a while.
    let _lock = lock(app)?;
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let mut saved = store::load_logs(app)?;
    let mut refreshed = Refreshed { logs_read: 0, agents: Vec::new() };

    type Reader = fn(&Path, &mut store::SavedLogs) -> Collected;
    let readers: [(&str, Reader); 4] = [
        ("claude-code", |home, saved| log_files::read(home, &claude::FORMAT, saved)),
        ("codex", |home, saved| log_files::read(home, &codex::FORMAT, saved)),
        ("pi", |home, saved| log_files::read(home, &pi::FORMAT, saved)),
        ("opencode", opencode::read),
    ];
    for (agent_id, read) in readers {
        let collected = read(&app.home, &mut saved);
        let known = known_names(app, &collected)?;
        store::save(app, agent_id, &collected, &known)?;
        if collected.found {
            note_tracking(app, agent_id, &collected, now)?;
        }
        refreshed.logs_read += collected.logs.len();
        refreshed.agents.push(AgentLogs {
            agent_id: agent_id.to_string(),
            quality: quality(agent_id),
            found: collected.found,
        });
    }
    app.set_setting(REFRESHED_AT, Some(&time_text(now)))?;
    Ok(refreshed)
}

/// Reads the logs again, unless that happened a few minutes ago or is not
/// allowed.
pub fn refresh_if_stale(app: &App) -> Result<()> {
    if !is_allowed(app)? {
        return Ok(());
    }
    let last = app.setting(REFRESHED_AT)?.and_then(|text| seconds(&text));
    let now = OffsetDateTime::now_utc().unix_timestamp();
    // A time in the future means that the clock was changed.
    if last.is_none_or(|last| last > now || now - last > FRESH_SECONDS) {
        refresh(app)?;
    }
    Ok(())
}

/// The saved counts, by the name the logs use for the skill.
/// Use `usage_of` to find the ones that belong to a skill on disk.
pub fn summary(app: &App) -> Result<Summary> {
    let db = app.db();
    let mut query = db.prepare(
        "SELECT skill, agent_id, SUM(runs), SUM(CASE WHEN day >= ?1 THEN runs ELSE 0 END),
                MAX(last_at)
         FROM usage_daily GROUP BY skill, agent_id ORDER BY skill, agent_id",
    )?;
    let mut rows = query.query([first_day(30)])?;
    let mut summary = Summary::new();
    while let Some(row) = rows.next()? {
        let usage = SkillUsage {
            runs: row.get(2)?,
            runs_30d: row.get(3)?,
            last_at: row.get(4)?,
            agents: vec![row.get(1)?],
        };
        summary.entry(row.get(0)?).or_default().push(usage);
    }
    Ok(summary)
}

/// Adds up the counts that belong to `skill`.
///
/// Several skills can have one name, each for another agent. A run belongs to
/// the ones its agent can use. A library skill moves between agents, so it
/// keeps the runs of agents it was in before.
pub fn usage_of(skill: &Skill, summary: &Summary) -> SkillUsage {
    let mut total = SkillUsage::default();
    // Nobody can run a link that leads nowhere.
    if skill.problems.contains(&Problem::BrokenLink) {
        return total;
    }
    let any_agent = skill.agents.is_empty() || skill.id.starts_with("lib:");
    for usage in log_names(skill).iter().filter_map(|name| summary.get(name)).flatten() {
        if any_agent || usage.agents.iter().any(|agent| skill.agents.contains(agent)) {
            total.add(usage);
        }
    }
    total
}

/// Runs for each day and skill, agent or project. Counts today as one of the
/// `days`. Days with no runs are left out.
pub fn chart(app: &App, days: u32, by: By) -> Result<Vec<Point>> {
    let column = match by {
        By::Skill => "skill",
        By::Agent => "agent_id",
        By::Project => "project",
    };
    let db = app.db();
    let mut query = db.prepare(&format!(
        "SELECT day, {column}, SUM(runs) FROM usage_daily
         WHERE day >= ?1 GROUP BY day, {column} ORDER BY day, {column}"
    ))?;
    let points = query.query_map([first_day(days)], |row| {
        Ok(Point { day: row.get(0)?, key: row.get(1)?, runs: row.get(2)? })
    })?;
    Ok(points.collect::<rusqlite::Result<_>>()?)
}

impl SkillUsage {
    fn add(&mut self, other: &SkillUsage) {
        self.runs += other.runs;
        self.runs_30d += other.runs_30d;
        // Times are written so that later ones sort last. `None` sorts first.
        self.last_at = self.last_at.take().max(other.last_at.clone());
        for agent in &other.agents {
            if !self.agents.contains(agent) {
                self.agents.push(agent.clone());
            }
        }
    }
}

/// Every name a log may use for this skill: its name, its folder's name, and
/// `plugin:skill` when it is part of a plugin.
fn log_names(skill: &Skill) -> HashSet<String> {
    let mut names = HashSet::from([skill.name.clone()]);
    // An agent sees the name of the link, which can differ from the real folder.
    let paths = skill.locations.iter().map(|location| &location.path).chain([&skill.path]);
    names.extend(paths.filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned())));

    let plugins = skill.locations.iter().filter_map(|location| location.plugin.as_ref());
    let full: Vec<String> = plugins
        .flat_map(|plugin| names.iter().map(move |name| format!("{plugin}:{name}")))
        .collect();
    names.extend(full);
    names
}

/// Names that are certainly skills. Typed commands are checked against these,
/// because built-in commands such as `/clear` look the same in the log.
fn known_names(app: &App, collected: &Collected) -> Result<HashSet<String>> {
    if !collected.uses.iter().any(|used| used.kind == Kind::Typed) {
        return Ok(HashSet::new());
    }
    let report = scan::scan_app(app)?;
    let mut known: HashSet<String> = report.skills.iter().flat_map(log_names).collect();
    known.extend(store::counted_names(app)?);
    // The agent itself started these as skills.
    let called = collected.uses.iter().filter(|used| used.kind != Kind::Typed);
    known.extend(called.map(|used| used.skill.clone()));
    Ok(known)
}

/// One use of a skill, as found in a log.
struct Use {
    skill: String,
    project: String,
    /// Seconds since 1970.
    at: i64,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// The agent used the skill.
    Called,
    /// The person typed `/name`. Counts only when `name` is a known skill.
    Typed,
    /// The agent's answer to a typed command. Shows that the name is a skill,
    /// but the use was already counted.
    AfterTyped,
}

/// The period an agent's counts cover without a gap.
pub(crate) struct Tracking {
    /// Seconds since 1970.
    pub since: i64,
    /// When the logs were last read.
    pub checked: i64,
}

pub(crate) fn tracking(app: &App, agent_id: &str) -> Result<Option<Tracking>> {
    let read = |name: &str| -> Result<Option<i64>> {
        Ok(app.setting(&format!("{name}:{agent_id}"))?.and_then(|text| seconds(&text)))
    };
    Ok(match (read("usage_since")?, read("usage_checked")?) {
        (Some(since), Some(checked)) => Some(Tracking { since, checked }),
        _ => None,
    })
}

/// Remembers since when we know everything that happened.
fn note_tracking(app: &App, agent_id: &str, collected: &Collected, now: i64) -> Result<()> {
    // Old logs prove nothing about a time from which others were deleted.
    let oldest_complete = match agent_id {
        // It deletes the oldest logs first. So when an older one is still here,
        // nothing newer was deleted either.
        "claude-code" => (now - claude_keeps_days(&app.home) * 24 * 60 * 60)
            .min(collected.oldest_log.unwrap_or(now)),
        _ if collected.incomplete => now,
        _ => i64::MIN,
    };
    let earlier = tracking(app, agent_id)?;
    // Lines we read before are not read again, but their days are saved.
    let earliest = collected.earliest.into_iter().chain(store::first_day(app, agent_id)?).min();
    let from_logs = earliest.unwrap_or(now).clamp(oldest_complete, now);
    // Codex compresses logs that are a few days old. After a longer break, some
    // may have become unreadable before we saw them.
    let still_readable = if collected.incomplete { now - 24 * 60 * 60 } else { oldest_complete };
    let since = match earlier {
        // Nothing can have been lost unseen since the last time.
        Some(earlier) if earlier.checked >= still_readable => earlier.since.min(from_logs),
        _ => from_logs,
    };
    app.set_setting(&format!("usage_since:{agent_id}"), Some(&time_text(since)))?;
    app.set_setting(&format!("usage_checked:{agent_id}"), Some(&time_text(now)))
}

fn claude_keeps_days(home: &Path) -> i64 {
    std::fs::read(home.join(".claude/settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|settings| settings.get("cleanupPeriodDays")?.as_i64())
        .unwrap_or(CLAUDE_KEEPS_DAYS)
        .clamp(0, 36_500)
}

fn lock(app: &App) -> Result<File> {
    let path: PathBuf = app.data.join("usage.lock");
    let file = File::create(&path).map_err(|error| Error::io(&path, error))?;
    file.lock().map_err(|error| Error::io(&path, error))?;
    Ok(file)
}

/// The first of the last `days` days, such as `2026-12-01`.
pub(crate) fn first_day(days: u32) -> String {
    let back = Duration::days(i64::from(days.saturating_sub(1)));
    let day = OffsetDateTime::now_utc().checked_sub(back).unwrap_or(OffsetDateTime::UNIX_EPOCH);
    day_text(day.unix_timestamp())
}

/// Seconds since 1970, from text such as `2026-12-26T04:00:00.123Z`.
fn seconds(text: &str) -> Option<i64> {
    OffsetDateTime::parse(text, &Rfc3339).ok().map(OffsetDateTime::unix_timestamp)
}

pub(crate) fn time_text(seconds: i64) -> String {
    OffsetDateTime::from_unix_timestamp(seconds)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
        .to_offset(UtcOffset::UTC)
        .format(&Rfc3339)
        .unwrap_or_default()
}

/// The day in UTC, such as `2026-12-26`.
fn day_text(seconds: i64) -> String {
    time_text(seconds).chars().take(10).collect()
}

/// Accepts text from a log as a skill name, or refuses it. Logs can hold
/// anything, and a sentence must never end up in our database.
fn clean_name(text: &str) -> Option<String> {
    let name = text.trim().trim_start_matches('/');
    let is_allowed =
        |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | ' ' | '+' | '&');
    let few_words = name.split_whitespace().count() <= 6;
    let fits = !name.is_empty() && name.chars().count() <= 80 && few_words;
    (fits && name.chars().all(is_allowed)).then(|| name.to_string())
}

/// Finds every `<skill>/SKILL.md` in the arguments of a tool call. Each skill
/// is returned once.
fn skills_in_paths(arguments: &Value) -> Vec<String> {
    let mut found = Vec::new();
    match arguments {
        Value::String(text) => {
            for (position, _) in text.match_indices("SKILL.md") {
                let Some(folder) = text[..position].strip_suffix(['/', '\\']) else { continue };
                let name = folder.trim_end_matches('\\');
                let name = name.rsplit(['/', '\\', '"', '\'', '`', ' ', '\n', '=']).next();
                let name = name.and_then(clean_name);
                // `skills/SKILL.md` and `./SKILL.md` do not name a skill.
                found.extend(name.filter(|name| name != "skills" && !name.starts_with('.')));
            }
        }
        Value::Array(items) => found.extend(items.iter().flat_map(skills_in_paths)),
        Value::Object(fields) => found.extend(fields.values().flat_map(skills_in_paths)),
        _ => {}
    }
    found.sort();
    found.dedup();
    found
}

/// The text inside `<name>...</name>`.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{name}>"))?;
    Some(rest.split_once(&format!("</{name}>"))?.0)
}

/// The text parts of a message. Agents write either plain text or a list.
fn texts(content: &Value) -> Vec<&str> {
    match content {
        Value::String(text) => vec![text],
        Value::Array(parts) => parts.iter().filter_map(|part| part.get("text")?.as_str()).collect(),
        _ => Vec::new(),
    }
}
