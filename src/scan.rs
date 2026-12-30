//! Looks through agent folders and lists the skills inside.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::agents::{self, Agent};
use crate::app::App;
use crate::error::Result;
use crate::files;
use crate::metadata::{self, Problem};
use crate::projects;

/// How many folders deep to look for skills sorted into categories.
const MAX_DEPTH: usize = 6;
/// Folders that hold downloaded code or history, never skills.
const SKIPPED_FOLDERS: [&str; 3] = [".git", "node_modules", ".venv"];
/// The only agent whose plugins we know how to find.
const PLUGIN_AGENT: &str = "claude-code";
/// Where Claude Code puts what it gets from claude.ai.
const SYNCED: &str = "synced";
/// Claude Code's logs call the skills of the account `anthropic-skills:pdf`.
const ACCOUNT_PLUGIN: &str = "anthropic-skills";

/// Everything one scan found.
#[derive(Debug, Serialize)]
pub struct Report {
    pub installed_agents: Vec<String>,
    pub skills: Vec<Skill>,
    /// Folders that exist but could not be read.
    pub unreadable_folders: Vec<UnreadableFolder>,
}

/// One skill folder on disk. It appears once, however many agents link to it.
#[derive(Debug, Clone, Serialize)]
pub struct Skill {
    /// Stays the same for as long as the folder stays where it is.
    pub id: String,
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
    /// Installed agents that read this place.
    pub agents: Vec<String>,
    pub origin: Origin,
    /// Set when the place belongs to a project.
    pub project_id: Option<String>,
    /// A copy we made that the person edited since. The scan alone cannot know;
    /// the catalog fills it in.
    pub edited: bool,
    /// The plugin's name. Logs call its skills `plugin:skill`.
    #[serde(skip)]
    pub plugin: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// An agent's folder in the home folder. Works in every project.
    Global,
    Project,
    Plugin,
}

#[derive(Debug, Serialize)]
pub struct UnreadableFolder {
    pub path: PathBuf,
    pub reason: String,
}

/// A skills folder, and who reads it.
struct Root {
    agents: Vec<String>,
    max_depth: usize,
    origin: Origin,
    project_id: Option<String>,
    plugin: Option<String>,
}

impl Root {
    fn new(origin: Origin, max_depth: usize) -> Self {
        Self { agents: Vec::new(), max_depth, origin, project_id: None, plugin: None }
    }

    fn location(&self, path: PathBuf, is_link: bool) -> Location {
        Location {
            path,
            is_link,
            agents: self.agents.clone(),
            origin: self.origin,
            project_id: self.project_id.clone(),
            edited: false,
            plugin: self.plugin.clone(),
        }
    }

    fn add_agent(&mut self, agent: &Agent) {
        self.max_depth = self.max_depth.max(depth_for(agent));
        add_missing(&mut self.agents, std::slice::from_ref(&agent.id));
    }
}

/// Every agent gets one extra level, because some keep a group of skills in a
/// subfolder.
fn depth_for(agent: &Agent) -> usize {
    if agent.nested { MAX_DEPTH } else { 1 }
}

/// Folders by path. Several agents can share a folder, and this way each one is
/// read once. A BTreeMap keeps its keys sorted, so two scans of the same files
/// always give the same order.
type Roots = BTreeMap<PathBuf, Root>;

/// The id of the skill folder at `path`: `disk:` and 16 hex digits.
pub fn disk_id(path: &Path) -> String {
    let real_path = files::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let hash = Sha256::digest(real_path.to_string_lossy().as_bytes());
    let digits: String = hash.iter().take(8).map(|byte| format!("{byte:02x}")).collect();
    format!("disk:{digits}")
}

/// Scans everything this computer has: agents, plugins and projects.
pub fn scan_app(app: &App) -> Result<Report> {
    let mut agents = agents::active(app)?;
    let mut report = scan(&app.home, &agents);
    agents.retain(|agent| report.installed_agents.contains(&agent.id));
    report.add(scan_projects(&projects::folders(app)?, &agents));
    Ok(report)
}

/// Scans the folders of all `agents` under `home`, and Claude Code's plugins.
/// Only reads files.
pub fn scan(home: &Path, agents: &[Agent]) -> Report {
    let mut installed_agents = Vec::new();
    let mut roots = Roots::new();

    for agent in agents {
        let installed = agent.is_installed(home);
        if installed {
            installed_agents.push(agent.id.clone());
        }
        for path in agent.skill_roots(home) {
            // Folders of missing agents are scanned too: skills left behind by
            // an uninstalled tool are worth finding.
            let root = roots.entry(path).or_insert_with(|| Root::new(Origin::Global, 1));
            root.max_depth = root.max_depth.max(depth_for(agent));
            if installed {
                root.add_agent(agent);
            }
        }
    }

    let mut scanner = Scanner::default();
    scanner.read_roots(&roots);
    if agents.iter().any(|agent| agent.id == PLUGIN_AGENT) {
        let agent_is_installed = installed_agents.iter().any(|id| id == PLUGIN_AGENT);
        scanner.read_roots(&plugin_roots(home, agent_is_installed));
    }
    scanner.into_report(installed_agents)
}

/// Scans project folders. Each project is `(id, path, linked)`; a linked one is
/// itself a skills folder, and no agent is known to read it.
///
/// Pass only the installed agents: a project does not show which those are.
/// Combine the result with `Report::add`.
pub fn scan_projects(projects: &[(String, PathBuf, bool)], agents: &[Agent]) -> Report {
    let mut scanner = Scanner::default();
    for (id, path, linked) in projects {
        let new_root = || Root { project_id: Some(id.clone()), ..Root::new(Origin::Project, 1) };
        let mut roots = Roots::new();
        if *linked {
            roots.insert(path.clone(), new_root());
        } else {
            for agent in agents {
                if let Some(folder) = &agent.project_dir {
                    roots
                        .entry(files::join(path, folder))
                        .or_insert_with(new_root)
                        .add_agent(agent);
                }
            }
        }
        scanner.read_roots(&roots);
    }
    scanner.into_report(Vec::new())
}

/// Finds the skills folders of installed Claude Code plugins.
///
/// `installed_plugins.json` is not a promised format, so several shapes are
/// accepted: `{"plugins": {"name@market": [{"installPath": "..."}]}}`, one
/// object instead of the list, and no outer `plugins`. Anything else is skipped.
/// Old versions stay in the cache for a while, so we never list the cache itself.
fn plugin_roots(home: &Path, agent_is_installed: bool) -> Roots {
    let mut roots = synced_roots(home, agent_is_installed);
    let Some(file) = read_json(&home.join(".claude/plugins/installed_plugins.json")) else {
        return roots;
    };
    let settings = read_json(&home.join(".claude/settings.json")).unwrap_or_default();
    let Some(plugins) = file.get("plugins").unwrap_or(&file).as_object() else {
        return roots;
    };

    for (key, installs) in plugins {
        // `key` is `name@market`. A plugin that is switched off cannot be used.
        if settings["enabledPlugins"][key] == Value::Bool(false) {
            continue;
        }
        let installs = match installs {
            Value::Array(list) => list.as_slice(),
            single => std::slice::from_ref(single),
        };
        for install in installs {
            let Some(folder) = install.get("installPath").and_then(Value::as_str) else {
                continue;
            };
            let folder = Path::new(folder);
            if !folder.is_absolute() {
                continue;
            }
            let mut root = Root::new(Origin::Plugin, 0);
            root.plugin = Some(plugin_name(folder, key));
            if agent_is_installed {
                root.agents.push(PLUGIN_AGENT.to_string());
            }
            roots.insert(folder.join("skills"), root);
        }
    }
    roots
}

/// Claude Code also gets skills and plugins from the person's claude.ai
/// account. They are in `synced/<account>/`, and Claude Code replaces them by
/// itself, so they count as a plugin's.
fn synced_roots(home: &Path, agent_is_installed: bool) -> Roots {
    let new_root = |plugin: String| {
        let mut root = Root::new(Origin::Plugin, 0);
        root.plugin = Some(plugin);
        if agent_is_installed {
            root.agents.push(PLUGIN_AGENT.to_string());
        }
        root
    };
    let mut roots = Roots::new();
    for account in visible_folders(&home.join(".claude/skills").join(SYNCED)) {
        roots.insert(account, new_root(ACCOUNT_PLUGIN.to_string()));
    }
    for account in visible_folders(&home.join(".claude/plugins").join(SYNCED)) {
        for plugin in visible_folders(&account) {
            let name = plugin_name(&plugin, &file_name(&plugin));
            roots.insert(plugin.join("skills"), new_root(name));
        }
    }
    roots
}

/// Folders inside `folder`. Hidden ones hold downloads that are not finished.
fn visible_folders(folder: &Path) -> Vec<PathBuf> {
    let mut folders = files::entries(folder).unwrap_or_default();
    folders.retain(|path| path.is_dir() && !file_name(path).starts_with('.'));
    folders
}

/// Skills are named after the plugin's own file, which can differ from `key`.
fn plugin_name(folder: &Path, key: &str) -> String {
    read_json(&folder.join(".claude-plugin/plugin.json"))
        .and_then(|manifest| Some(manifest.get("name")?.as_str()?.to_string()))
        .unwrap_or_else(|| key.split('@').next().unwrap_or(key).to_string())
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

impl Report {
    /// Adds what another scan found. A skill in both is listed once, with the
    /// places from both.
    pub fn add(&mut self, other: Report) {
        let mut positions: HashMap<String, usize> =
            self.skills.iter().enumerate().map(|(at, skill)| (skill.id.clone(), at)).collect();
        for skill in other.skills {
            match positions.get(&skill.id) {
                Some(&at) => {
                    for location in skill.locations {
                        self.skills[at].add_location(location);
                    }
                }
                None => {
                    positions.insert(skill.id.clone(), self.skills.len());
                    self.skills.push(skill);
                }
            }
        }
        self.unreadable_folders.extend(other.unreadable_folders);
        sort(&mut self.skills);
    }
}

fn sort(skills: &mut [Skill]) {
    skills.sort_by_cached_key(|skill| (skill.name.to_lowercase(), skill.path.clone()));
}

#[derive(Default)]
struct Scanner {
    /// Skills found so far, by their real path.
    skills: BTreeMap<PathBuf, Skill>,
    unreadable_folders: Vec<UnreadableFolder>,
}

impl Scanner {
    fn read_roots(&mut self, roots: &Roots) {
        for (path, root) in roots {
            self.read_folder(path, root, 0);
        }
    }

    fn into_report(self, installed_agents: Vec<String>) -> Report {
        let mut skills: Vec<Skill> = self.skills.into_values().collect();
        sort(&mut skills);
        Report { installed_agents, skills, unreadable_folders: self.unreadable_folders }
    }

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
            if SKIPPED_FOLDERS.contains(&name.as_str()) || name.starts_with(files::TEMPORARY) {
                continue;
            }

            let is_link = path.is_symlink();
            if is_link && !path.exists() {
                self.add_broken_link(path, root);
            } else if !path.is_dir() {
                continue;
            } else if let Some(skill_file) = find_skill_file(&path) {
                self.add_skill(path, &skill_file, is_link, root);
            } else if !is_link && depth < root.max_depth {
                // Not following links here means a link that points back to
                // its own parent cannot trap the scan in a loop.
                self.read_folder(&path, root, depth + 1);
            }
        }
    }

    fn add_skill(&mut self, path: PathBuf, skill_file: &Path, is_link: bool, root: &Root) {
        let real_path = files::canonicalize(&path).unwrap_or_else(|_| path.clone());
        let skill = self
            .skills
            .entry(real_path)
            .or_insert_with_key(|real_path| read_skill(real_path, skill_file));
        skill.add_location(root.location(path, is_link));
    }

    fn add_broken_link(&mut self, path: PathBuf, root: &Root) {
        let skill = self.skills.entry(path.clone()).or_insert_with(|| Skill {
            id: disk_id(&path),
            name: file_name(&path),
            description: None,
            path: path.clone(),
            locations: Vec::new(),
            agents: Vec::new(),
            files: 0,
            bytes: 0,
            problems: vec![Problem::BrokenLink],
        });
        skill.add_location(root.location(path, true));
    }
}

impl Skill {
    /// Adds a place, unless it is already listed. One folder can be reached
    /// twice: the home folder can also be a project, for example.
    fn add_location(&mut self, location: Location) {
        add_missing(&mut self.agents, &location.agents);
        let known = self.locations.iter_mut().find(|known| {
            known.path == location.path
                && (known.project_id == location.project_id || known.project_id.is_none())
        });
        match known {
            Some(known) => add_missing(&mut known.agents, &location.agents),
            None => self.locations.push(location),
        }
    }
}

fn add_missing(list: &mut Vec<String>, new: &[String]) {
    for item in new {
        if !list.contains(item) {
            list.push(item.clone());
        }
    }
}

/// Reads one skill folder that no scan covers, such as one in the library.
pub fn read_folder(path: &Path) -> Skill {
    // Without the file, reading it fails, and that becomes the skill's problem.
    let skill_file = find_skill_file(path).unwrap_or_else(|| path.join("SKILL.md"));
    read_skill(path, &skill_file)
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
        id: disk_id(path),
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
pub fn find_skill_file(folder: &Path) -> Option<PathBuf> {
    ["SKILL.md", "skill.md"].into_iter().map(|name| folder.join(name)).find(|path| path.is_file())
}

/// Counts the files in a folder and adds up their sizes. Links are not
/// followed, and system files and anything unreadable are left out.
fn measure(folder: &Path) -> (u64, u64) {
    let (mut files, mut bytes) = (0, 0);
    let mut waiting = vec![folder.to_path_buf()];
    while let Some(folder) = waiting.pop() {
        for path in files::entries(&folder).unwrap_or_default() {
            match fs::symlink_metadata(&path) {
                Ok(info) if info.is_dir() => waiting.push(path),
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
