//! Looks through agent folders and lists the skills inside.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::agents::Agent;
use crate::metadata::{self, Problem};

/// How many folders deep to look for skills sorted into categories.
const MAX_DEPTH: usize = 6;
/// Folders that hold downloaded code or history, never skills.
const SKIPPED_FOLDERS: [&str; 3] = [".git", "node_modules", ".venv"];

/// Everything one scan found.
#[derive(Debug, Serialize)]
pub struct Report {
    pub installed_agents: Vec<String>,
    pub skills: Vec<Skill>,
    /// Folders that exist but could not be read.
    pub unreadable_folders: Vec<UnreadableFolder>,
}

/// One skill folder on disk. It appears once, however many agents link to it.
#[derive(Debug, Serialize)]
pub struct Skill {
    pub name: String,
    pub description: Option<String>,
    /// Where the files really are, after following links.
    pub path: PathBuf,
    /// Every place an agent finds this skill.
    pub locations: Vec<Location>,
    /// Installed agents that read at least one of the locations.
    pub agents: Vec<String>,
    pub files: u64,
    pub bytes: u64,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Location {
    pub path: PathBuf,
    pub is_link: bool,
}

#[derive(Debug, Serialize)]
pub struct UnreadableFolder {
    pub path: PathBuf,
    pub reason: String,
}

/// A skills folder, and who reads it.
#[derive(Default)]
struct Root {
    agents: Vec<String>,
    nested: bool,
}

/// Scans the folders of all `agents` under `home`. Only reads files.
pub fn scan(home: &Path, agents: &[Agent]) -> Report {
    let mut installed_agents = Vec::new();
    // Several agents can share a folder, so collect the folders first. Each one
    // is then read once. A BTreeMap keeps its keys sorted, so two scans of the
    // same files always give the same order.
    let mut roots: BTreeMap<PathBuf, Root> = BTreeMap::new();

    for agent in agents {
        let installed = agent.is_installed(home);
        if installed {
            installed_agents.push(agent.id.clone());
        }
        for path in agent.skill_roots(home) {
            // Folders of missing agents are scanned too: skills left behind by
            // an uninstalled tool are worth finding.
            let root = roots.entry(path).or_default();
            root.nested |= agent.nested;
            if installed {
                root.agents.push(agent.id.clone());
            }
        }
    }

    let mut scanner = Scanner::default();
    for (path, root) in &roots {
        scanner.read_folder(path, root, 0);
    }

    let mut skills: Vec<Skill> = scanner.skills.into_values().collect();
    skills.sort_by_cached_key(|skill| (skill.name.to_lowercase(), skill.path.clone()));
    Report { installed_agents, skills, unreadable_folders: scanner.unreadable_folders }
}

#[derive(Default)]
struct Scanner {
    /// Skills found so far, by their real path.
    skills: BTreeMap<PathBuf, Skill>,
    unreadable_folders: Vec<UnreadableFolder>,
}

impl Scanner {
    fn read_folder(&mut self, folder: &Path, root: &Root, depth: usize) {
        let entries = match sorted_entries(folder) {
            Ok(entries) => entries,
            // Most people have only a few of the agents.
            Err(error) if error.kind() == io::ErrorKind::NotFound => return,
            Err(error) => {
                self.unreadable_folders.push(UnreadableFolder {
                    path: folder.to_path_buf(),
                    reason: error.to_string(),
                });
                return;
            }
        };

        for path in entries {
            let name = file_name(&path);
            if SKIPPED_FOLDERS.contains(&name.as_str()) {
                continue;
            }

            let is_link = path.is_symlink();
            if is_link && !path.exists() {
                self.add_broken_link(path, root);
            } else if !path.is_dir() {
                continue;
            } else if let Some(skill_file) = find_skill_file(&path) {
                self.add_skill(path, &skill_file, is_link, root);
            } else if !is_link && depth < self.depth_limit(root) {
                // Not following links here means a link that points back to
                // its own parent cannot trap the scan in a loop.
                self.read_folder(&path, root, depth + 1);
            }
        }
    }

    /// Every agent gets one extra level, because some keep a group of skills in
    /// a subfolder, such as Claude Code's `synced`.
    fn depth_limit(&self, root: &Root) -> usize {
        if root.nested { MAX_DEPTH } else { 1 }
    }

    fn add_skill(&mut self, path: PathBuf, skill_file: &Path, is_link: bool, root: &Root) {
        let real_path = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let skill = self
            .skills
            .entry(real_path)
            .or_insert_with_key(|real_path| read_skill(real_path, skill_file));
        skill.add_location(Location { path, is_link }, root);
    }

    fn add_broken_link(&mut self, path: PathBuf, root: &Root) {
        let skill = self.skills.entry(path.clone()).or_insert_with(|| Skill {
            name: file_name(&path),
            description: None,
            path: path.clone(),
            locations: Vec::new(),
            agents: Vec::new(),
            files: 0,
            bytes: 0,
            problems: vec![Problem::BrokenLink],
        });
        skill.add_location(Location { path, is_link: true }, root);
    }
}

impl Skill {
    fn add_location(&mut self, location: Location, root: &Root) {
        self.locations.push(location);
        for agent in &root.agents {
            if !self.agents.contains(agent) {
                self.agents.push(agent.clone());
            }
        }
    }
}

fn read_skill(path: &Path, skill_file: &Path) -> Skill {
    let metadata = match fs::read(skill_file) {
        // `from_utf8_lossy` replaces damaged characters instead of failing.
        Ok(bytes) => metadata::parse(&String::from_utf8_lossy(&bytes)),
        Err(error) => metadata::Metadata {
            problems: vec![Problem::Unreadable(error.to_string())],
            ..Default::default()
        },
    };
    let (files, bytes) = measure(path);

    Skill {
        name: metadata.name.unwrap_or_else(|| file_name(path)),
        description: metadata.description,
        path: path.to_path_buf(),
        locations: Vec::new(),
        agents: Vec::new(),
        files,
        bytes,
        problems: metadata.problems,
    }
}

/// Finds `SKILL.md`, or the older spelling `skill.md`.
fn find_skill_file(folder: &Path) -> Option<PathBuf> {
    ["SKILL.md", "skill.md"].into_iter().map(|name| folder.join(name)).find(|path| path.is_file())
}

/// Counts the files in a folder and adds up their sizes. Links are not
/// followed, and anything unreadable is left out.
fn measure(folder: &Path) -> (u64, u64) {
    let (mut files, mut bytes) = (0, 0);
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.metadata() {
                Ok(info) if info.is_dir() => waiting.push(entry.path()),
                Ok(info) if info.is_file() => {
                    files += 1;
                    bytes += info.len();
                }
                _ => {}
            }
        }
    }
    (files, bytes)
}

fn sorted_entries(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths = fs::read_dir(folder)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    paths.sort();
    Ok(paths)
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}
