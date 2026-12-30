//! Finds duplicates, unused skills and what skills cost in context.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;
use time::OffsetDateTime;

use crate::app::App;
use crate::error::Result;
use crate::files;
use crate::metadata::{self, Problem};
use crate::scan::Skill;
use crate::usage::{self, Quality};

const DAY: i64 = 24 * 60 * 60;

/// Roughly how many tokens a skill takes. An estimate: every model splits text
/// in its own way.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Cost {
    /// In every conversation: the name and the description.
    pub always: u64,
    /// Only when the skill is used: the text of its `SKILL.md`.
    pub on_use: u64,
}

pub fn cost(description: Option<&str>, skill_file_text: &str) -> Cost {
    let name = metadata::parse(skill_file_text).name.unwrap_or_default();
    Cost {
        always: tokens(&format!("{name}{}", description.unwrap_or_default())),
        on_use: tokens(metadata::body(skill_file_text)),
    }
}

/// About 4 characters make a token, but only 1.5 in Chinese, Japanese and
/// Korean. Counts in twelfths of a token, to stay with whole numbers.
fn tokens(text: &str) -> u64 {
    let twelfths: u64 = text.chars().map(|c| if is_cjk(c) { 8 } else { 3 }).sum();
    twelfths.div_ceil(12)
}

fn is_cjk(character: char) -> bool {
    matches!(character,
        '\u{1100}'..='\u{11FF}'      // Korean letters
        | '\u{3000}'..='\u{9FFF}'    // Japanese, Chinese
        | '\u{AC00}'..='\u{D7AF}'    // Korean syllables
        | '\u{F900}'..='\u{FAFF}'    // more Chinese
        | '\u{FF00}'..='\u{FFEF}'    // wide letters and signs
        | '\u{20000}'..='\u{3FFFF}') // rare Chinese
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateKind {
    /// The same files.
    Identical,
    /// The same name, but not the same files.
    SameName,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Duplicates {
    pub kind: DuplicateKind,
    pub name: String,
    pub ids: Vec<String>,
}

/// Groups of skills that may not all be needed.
pub fn duplicates(skills: &[Skill]) -> Vec<Duplicates> {
    let hashes = hash_look_alikes(skills);
    let mut identical: BTreeMap<&str, Vec<&Skill>> = BTreeMap::new();
    let mut same_name: BTreeMap<String, Vec<&Skill>> = BTreeMap::new();
    for skill in skills {
        // A broken link has no content to compare.
        if skill.files == 0 {
            continue;
        }
        if let Some(hash) = hashes.get(skill.id.as_str()) {
            identical.entry(hash).or_default().push(skill);
        }
        same_name.entry(skill.name.to_lowercase()).or_default().push(skill);
    }

    let mut groups = Vec::new();
    for group in identical.values().filter(|group| group.len() > 1) {
        groups.push(new_group(DuplicateKind::Identical, group));
    }
    for group in same_name.values() {
        // A skill without a hash is like no other, so its id stands for its content.
        let contents: HashSet<&str> = group
            .iter()
            .map(|skill| hashes.get(skill.id.as_str()).map_or(skill.id.as_str(), String::as_str))
            .collect();
        if contents.len() > 1 {
            groups.push(new_group(DuplicateKind::SameName, group));
        }
    }
    groups.sort_by_cached_key(|group| group.name.to_lowercase());
    groups
}

/// Reading every file of every skill is slow. Only folders with equal file
/// counts and sizes can be identical, so only those are read.
fn hash_look_alikes(skills: &[Skill]) -> HashMap<&str, String> {
    let mut by_size: HashMap<(u64, u64), Vec<&Skill>> = HashMap::new();
    for skill in skills.iter().filter(|skill| skill.files > 0) {
        by_size.entry((skill.files, skill.bytes)).or_default().push(skill);
    }
    by_size
        .into_values()
        .filter(|group| group.len() > 1)
        .flatten()
        // A folder that cannot be read is not called a duplicate.
        .filter_map(|skill| Some((skill.id.as_str(), files::hash_folder(&skill.path).ok()?)))
        .collect()
}

fn new_group(kind: DuplicateKind, skills: &[&Skill]) -> Duplicates {
    Duplicates {
        kind,
        name: skills[0].name.clone(),
        ids: skills.iter().map(|skill| skill.id.clone()).collect(),
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Unused {
    /// Not used in the period, as far as readable logs show.
    pub ids: Vec<String>,
    /// We cannot tell.
    pub unknown_ids: Vec<String>,
    /// Since when we have been counting, for the agent we know longest.
    pub tracked_since: Option<String>,
}

/// Finds skills nobody used in the last `days` days. Call `usage::refresh`
/// first: without fresh counts every unused skill is reported as unknown.
///
/// A skill counts as unused only when an agent that can use it keeps logs, and
/// those logs cover the whole period.
pub fn unused(app: &App, skills: &[Skill], days: u32) -> Result<Unused> {
    let now = OffsetDateTime::now_utc().unix_timestamp();
    let start = now - i64::from(days) * DAY;
    let is_allowed = usage::is_allowed(app)?;
    let summary = usage::summary(app)?;
    let mut since = None::<i64>;
    let mut covered = HashSet::new();

    let agents: HashSet<&String> = skills.iter().flat_map(|skill| &skill.agents).collect();
    for agent in agents {
        if !is_allowed || usage::quality(agent) == Quality::None {
            continue;
        }
        if let Some(tracking) = usage::tracking(app, agent)? {
            since = Some(since.map_or(tracking.since, |since| since.min(tracking.since)));
            if tracking.since <= start && tracking.checked >= now - DAY {
                covered.insert(agent);
            }
        }
    }

    let start = usage::time_text(start);
    let mut result = Unused {
        ids: Vec::new(),
        unknown_ids: Vec::new(),
        tracked_since: since.map(usage::time_text),
    };
    for skill in skills {
        // A broken link is a problem of its own.
        if skill.problems.contains(&Problem::BrokenLink) {
            continue;
        }
        if usage::usage_of(skill, &summary).last_at.is_some_and(|last| last >= start) {
            continue;
        }
        let list = if skill.agents.iter().any(|agent| covered.contains(agent)) {
            &mut result.ids
        } else {
            &mut result.unknown_ids
        };
        list.push(skill.id.clone());
    }
    Ok(result)
}
