//! The list of supported agents and the folders they read.

use std::path::{Path, PathBuf};

use crate::app::App;
use crate::error::Result;
use serde::{Deserialize, Serialize};

/// `include_str!` copies the file into the program while it compiles, so the
/// finished program does not need `agents.json` next to it.
const AGENTS_JSON: &str = include_str!("../data/agents.json");

/// One AI tool. All paths are relative to the home folder, except
/// `project_dir`, which is relative to a project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub name: String,
    /// The agent's own skills folder.
    pub skills_dir: String,
    /// `None` when the agent has no known project folder.
    pub project_dir: Option<String>,
    /// The agent counts as installed when any of these exist.
    pub detect: Vec<String>,
    /// Other folders the agent also reads, such as `.agents/skills`.
    #[serde(default)]
    pub also_reads: Vec<String>,
    /// The agent sorts skills into folders inside folders.
    #[serde(default)]
    pub nested: bool,
}

impl Agent {
    pub fn is_installed(&self, home: &Path) -> bool {
        self.detect.iter().flat_map(|relative| candidates(home, relative)).any(|path| path.exists())
    }

    /// Every folder this agent may read skills from, whether it exists or not.
    pub fn skill_roots(&self, home: &Path) -> Vec<PathBuf> {
        std::iter::once(&self.skills_dir)
            .chain(&self.also_reads)
            .flat_map(|relative| candidates(home, relative))
            .collect()
    }
}

/// The built-in agents.
pub fn built_in() -> Vec<Agent> {
    serde_json::from_str(AGENTS_JSON).expect("data/agents.json is checked by the tests")
}

/// The agents to use now: built-in ones with the person's changes applied, plus
/// custom ones, in the person's order.
pub fn active(app: &App) -> Result<Vec<Agent>> {
    let _ = app; // `agents.set` and custom agents are added by the organize step.
    Ok(built_in())
}

/// Turns a relative path into the real places to look.
///
/// Tools that keep settings in `~/.config` on Linux often use a different
/// folder on macOS and Windows, so both are possible there.
fn candidates(home: &Path, relative: &str) -> Vec<PathBuf> {
    let mut paths = vec![home.join(relative)];
    if let Some(rest) = relative.strip_prefix(".config/") {
        if cfg!(target_os = "macos") {
            paths.push(home.join("Library/Application Support").join(rest));
        } else if cfg!(windows) {
            paths.push(home.join("AppData/Roaming").join(rest));
        }
    }
    paths
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn has_59_agents_with_unique_ids() {
        let agents = built_in();
        let ids: HashSet<_> = agents.iter().map(|agent| &agent.id).collect();
        assert_eq!(agents.len(), 59);
        assert_eq!(ids.len(), 59);
    }

    #[test]
    fn every_path_stays_inside_its_base_folder() {
        for agent in built_in() {
            let paths = [&agent.skills_dir]
                .into_iter()
                .chain(&agent.project_dir)
                .chain(&agent.detect)
                .chain(&agent.also_reads);
            for path in paths {
                assert!(!path.is_empty(), "{} has an empty path", agent.id);
                assert!(!path.starts_with('/'), "{}: {path}", agent.id);
                assert!(!path.contains(".."), "{}: {path}", agent.id);
            }
        }
    }
}
