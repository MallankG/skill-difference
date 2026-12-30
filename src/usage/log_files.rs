//! Reads logs that are text files with one JSON value on each line. Each time,
//! it starts where it stopped before.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;

use super::store::SavedLogs;
use super::{Kind, Use, seconds};

/// How many bytes before the stopping point we compare, to notice that a file
/// was replaced.
const CHECKED_BYTES: u64 = 256;

/// What makes one agent's logs different from another's.
pub struct Format {
    /// Folders inside home. Folders inside them are read too.
    pub folders: &'static [&'static str],
    /// A quick look at the text of a line. Reading JSON is slow, and most lines
    /// have nothing to do with skills.
    pub is_interesting: fn(&str, &LogState) -> bool,
    pub read_line: fn(&Value, &mut LogState) -> Vec<Found>,
}

/// A use of a skill, before we know if it was counted already.
pub struct Found {
    /// The log's own id for this use. The same in every copy of the line.
    pub id: String,
    pub skill: String,
    pub kind: Kind,
}

/// What we need to remember about a log to continue later. Holds no text from
/// the conversation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LogState {
    /// The folder the session started in.
    pub project: Option<String>,
    /// The skill name of the command the person typed last.
    pub typed: Option<String>,
    /// Fingerprint of the bytes just before the stopping point.
    pub before_stop: String,
    /// Fingerprints of the ids already counted.
    pub seen: Vec<String>,
}

pub struct SavedLog {
    pub path: String,
    pub read_to: u64,
    pub state: LogState,
}

/// Everything new in one agent's logs.
#[derive(Default)]
pub struct Collected {
    pub found: bool,
    /// Some old logs exist in a form we cannot read.
    pub incomplete: bool,
    pub uses: Vec<Use>,
    /// Logs that had something new, and how far they are read now.
    pub logs: Vec<SavedLog>,
    /// The oldest time we came across.
    pub earliest: Option<i64>,
    /// When the log that waited longest was last written to.
    pub oldest_log: Option<i64>,
}

impl Collected {
    pub fn note_time(&mut self, at: i64) {
        self.earliest = Some(self.earliest.map_or(at, |earliest| earliest.min(at)));
    }

    /// Keeps a use, unless a copy of it was counted before.
    pub fn add(&mut self, found: Found, at: i64, state: &mut LogState, seen: &mut HashSet<String>) {
        let id = fingerprint(found.id.as_bytes());
        if seen.insert(id.clone()) {
            state.seen.push(id);
            let project = state.project.clone().unwrap_or_default();
            self.uses.push(Use { skill: found.skill, project, at, kind: found.kind });
        }
    }
}

pub fn read(home: &Path, format: &Format, saved: &mut SavedLogs) -> Collected {
    let mut collected = Collected::default();
    let mut paths = Vec::new();
    for folder in format.folders {
        find_logs(&home.join(folder), &mut paths, &mut collected.incomplete);
    }
    paths.sort();
    for path in paths {
        if let Some(at) = written_at(&path) {
            collected.oldest_log = Some(collected.oldest_log.map_or(at, |oldest| oldest.min(at)));
        }
        // One damaged or locked log must not stop the others.
        if let Ok(log) = read_log(&path, format, saved, &mut collected) {
            collected.found = true;
            collected.logs.extend(log);
        }
    }
    collected
}

fn written_at(path: &Path) -> Option<i64> {
    let at = fs::metadata(path).ok()?.modified().ok()?;
    Some(OffsetDateTime::from(at).unix_timestamp())
}

fn find_logs(folder: &Path, logs: &mut Vec<PathBuf>, incomplete: &mut bool) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        // `file_type` does not follow links, so a link cannot lead us in circles.
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() {
            find_logs(&path, logs, incomplete);
        } else if kind.is_file() {
            match path.extension().and_then(|extension| extension.to_str()) {
                Some("jsonl") => logs.push(path),
                // Codex compresses old logs. We have no reader for that.
                Some("zst") => *incomplete = true,
                _ => {}
            }
        }
    }
}

/// Reads the new lines of one log. Returns `None` when there are none.
fn read_log(
    path: &Path,
    format: &Format,
    saved: &mut SavedLogs,
    collected: &mut Collected,
) -> io::Result<Option<SavedLog>> {
    let mut file = File::open(path)?;
    let key = path.to_string_lossy().into_owned();
    let (mut read_to, mut state) = saved.logs.remove(&key).unwrap_or_default();

    if file.metadata()?.len() < read_to
        || fingerprint_before(&mut file, read_to)? != state.before_stop
    {
        // Not the file we know. Start again. The ids we have seen stay, so
        // lines that are still there are not counted twice.
        read_to = 0;
        state = LogState { seen: state.seen, ..LogState::default() };
    }
    let start = read_to;

    file.seek(SeekFrom::Start(start))?;
    let mut reader = BufReader::with_capacity(256 * 1024, &file);
    let mut line = Vec::new();
    loop {
        line.clear();
        // After a reading error, keep what we have and continue here next time.
        let length = reader.read_until(b'\n', &mut line).unwrap_or(0);
        // The agent is still writing the last line. Read it next time.
        if length == 0 || !line.ends_with(b"\n") {
            break;
        }
        read_to += length as u64;
        read_line(&String::from_utf8_lossy(&line), format, &mut state, saved, collected);
    }

    if read_to == start {
        return Ok(None);
    }
    // Without a fingerprint, the next reading starts again. That is slow but right.
    state.before_stop = fingerprint_before(&mut file, read_to).unwrap_or_default();
    Ok(Some(SavedLog { path: key, read_to, state }))
}

fn read_line(
    line: &str,
    format: &Format,
    state: &mut LogState,
    saved: &mut SavedLogs,
    collected: &mut Collected,
) {
    let needs_project = state.project.is_none() && line.contains("\"cwd\"");
    if !needs_project && !(format.is_interesting)(line, state) {
        return;
    }
    // Agents change their logs without notice. Skip what we do not understand.
    let Ok(value) = serde_json::from_str::<Value>(line) else { return };
    let Some(at) = value.get("timestamp").and_then(Value::as_str).and_then(seconds) else {
        return;
    };
    collected.note_time(at);
    for found in (format.read_line)(&value, state) {
        collected.add(found, at, state, &mut saved.seen);
    }
}

fn fingerprint_before(file: &mut File, position: u64) -> io::Result<String> {
    if position == 0 {
        return Ok(String::new());
    }
    let start = position.saturating_sub(CHECKED_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut bytes = Vec::new();
    file.take(position - start).read_to_end(&mut bytes)?;
    Ok(fingerprint(&bytes))
}

/// 16 letters and digits that cannot be turned back into the original.
fn fingerprint(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().take(8).map(|byte| format!("{byte:02x}")).collect()
}
