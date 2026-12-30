//! Fingerprints, costs and forgotten passwords of skills, remembered while the program runs.
//!
//! All need the content of files, which is slow for thousands of skills. So
//! they are worked out again only when a name, size or time in the folder
//! changed.

use std::collections::HashMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use super::Entry;
use crate::files;
use crate::insights::{self, Cost};
use crate::scan::{self, Skill};
use crate::secrets;

/// A few are enough to make somebody look.
const MAX_SECRETS: usize = 3;

#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `None` when a file could not be read.
    pub hash: Option<String>,
    pub cost: Cost,
    /// Where something looks like a password, in words.
    pub secrets: Vec<String>,
}

/// By folder: the state it was in, and what we found out then.
#[derive(Default)]
pub struct FactCache {
    known: Mutex<HashMap<PathBuf, (u64, Facts)>>,
}

impl FactCache {
    pub(super) fn get(&self, folder: &Path, skill: &Skill) -> Facts {
        // A broken link has no content.
        if skill.files == 0 {
            return Facts::default();
        }
        let state = state_of(folder);
        if let Some((known, facts)) = self.lock().get(folder)
            && *known == state
        {
            return facts.clone();
        }
        // The lock is free while we read, so several threads can work at once.
        let facts = Facts {
            hash: files::hash_folder(folder).ok(),
            cost: insights::cost(skill.description.as_deref(), &skill_text(folder)),
            secrets: secrets::check(folder).iter().take(MAX_SECRETS).map(secrets::place).collect(),
        };
        self.lock().insert(folder.to_path_buf(), (state, facts.clone()));
        facts
    }

    /// Works out what is missing, on several processors.
    pub(super) fn prepare(&self, entries: &[Entry]) {
        let threads = std::thread::available_parallelism().map_or(1, usize::from).min(8);
        let share = entries.len().div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for part in entries.chunks(share) {
                scope.spawn(move || {
                    for entry in part {
                        self.get(&entry.folder, &entry.skill);
                    }
                });
            }
        });
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, (u64, Facts)>> {
        self.known.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// A number that changes when any name, size or time in the folder changes.
fn state_of(folder: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for path in files::entries(&folder).unwrap_or_default() {
            path.hash(&mut hasher);
            let Ok(info) = fs::symlink_metadata(&path) else { continue };
            info.len().hash(&mut hasher);
            info.modified().ok().hash(&mut hasher);
            if info.is_dir() {
                waiting.push(path);
            }
        }
    }
    hasher.finish()
}

/// The text of `SKILL.md`, or nothing when it cannot be read.
pub fn skill_text(folder: &Path) -> String {
    let bytes = scan::find_skill_file(folder).and_then(|path| fs::read(path).ok());
    String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned()
}
