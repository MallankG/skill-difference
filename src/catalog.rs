//! The list of skills as a person sees it.
//!
//! A scan finds folders. This joins them with everything else we know: the
//! library, copies we made, switched-off skills, labels, presets and usage.
//! Only reads.

mod facts;
mod files_of;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::app::App;
use crate::error::{Error, Result};
use crate::files;
use crate::insights::Cost;
use crate::library::{self, Deployment, LibrarySkill, Mode, Source, Version};
use crate::market::MarketSkill;
use crate::metadata::Problem;
use crate::organize::{self, Label, presets};
use crate::parked::{self, Kind, Parked};
use crate::scan::{self, Location, Origin, Skill, UnreadableFolder};
use crate::usage::{self, Quality, SkillUsage};

pub use facts::FactCache;
pub use files_of::{FileText, SkillFile, read_file};

/// One skill, however many agents use it.
pub struct Entry {
    /// Its `id` and `path` are the ones to show: a copy or link we made belongs
    /// to its library skill, and a switched-off skill keeps its old path.
    pub skill: Skill,
    pub slug: Option<String>,
    /// Set when the skill is switched off.
    pub off_id: Option<String>,
    /// Where the files are now.
    pub folder: PathBuf,
}

pub struct Catalog {
    pub entries: Vec<Entry>,
    pub installed_agents: Vec<String>,
    pub unreadable_folders: Vec<UnreadableFolder>,
    library: HashMap<String, LibrarySkill>,
}

/// The answer to `skills.list`.
#[derive(Debug, Serialize)]
pub struct List {
    pub skills: Vec<SkillRow>,
    pub installed_agents: Vec<String>,
    pub unreadable_folders: Vec<UnreadableFolder>,
}

/// One row of the list. `docs/ARCHITECTURE.md` describes every field.
#[derive(Debug, Serialize)]
pub struct SkillRow {
    /// `flatten` puts the fields of the scanned skill next to the others.
    #[serde(flatten)]
    pub skill: Skill,
    pub slug: Option<String>,
    pub content_hash: Option<String>,
    pub managed_by: ManagedBy,
    pub off_id: Option<String>,
    #[serde(flatten)]
    pub label: Label,
    /// Ids of the presets it is in.
    pub presets: Vec<String>,
    pub source: Option<Source>,
    pub update_status: Option<String>,
    pub update_detail: Option<String>,
    pub cost: Cost,
    pub usage: RowUsage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ManagedBy {
    Library,
    Plugin,
    Disk,
}

#[derive(Debug, Serialize)]
pub struct RowUsage {
    pub runs: i64,
    pub runs_30d: i64,
    pub last_at: Option<String>,
    pub quality: Quality,
}

/// The answer to `skills.get`.
#[derive(Debug, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub row: SkillRow,
    /// The text of `SKILL.md`.
    pub document: String,
    pub file_list: Vec<SkillFile>,
    pub versions: Vec<Version>,
    /// Which agents read each place.
    pub shared_with: BTreeMap<String, Vec<String>>,
}

/// Every skill, sorted by name.
pub fn read(app: &App) -> Result<Catalog> {
    let library = library::list(app)?;
    let deployments = library::deployments(app)?;
    let off = parked::list(app, Kind::Off)?;
    let report = scan::scan_app(app)?;

    let mut found: HashMap<PathBuf, Skill> =
        report.skills.into_iter().map(|skill| (skill.path.clone(), skill)).collect();
    let mut entries: Vec<Entry> =
        library.iter().map(|skill| library_entry(skill, &mut found)).collect();
    add_copies(app, &mut entries, &library, &deployments, &mut found);
    entries.extend(found.into_values().map(|skill| Entry {
        folder: skill.path.clone(),
        skill,
        slug: None,
        off_id: None,
    }));
    add_switched_off(app, &mut entries, &off)?;

    entries.sort_by_cached_key(|entry| (entry.skill.name.to_lowercase(), entry.skill.path.clone()));
    Ok(Catalog {
        entries,
        installed_agents: report.installed_agents,
        unreadable_folders: report.unreadable_folders,
        library: library.into_iter().map(|skill| (skill.slug.clone(), skill)).collect(),
    })
}

/// A library skill, with the places that link to it.
fn library_entry(library: &LibrarySkill, found: &mut HashMap<PathBuf, Skill>) -> Entry {
    // The scan names a skill after the end of its links.
    let real = crate::files::canonicalize(&library.path).unwrap_or_else(|_| library.path.clone());
    let mut skill = found.remove(&real).unwrap_or_else(|| scan::read_folder(&library.path));
    skill.id = library::library_id(&library.slug);
    skill.path = library.path.clone();
    Entry { skill, slug: Some(library.slug.clone()), off_id: None, folder: library.path.clone() }
}

/// To the scan, a copy we made is a skill of its own. To the person it is one
/// more place of the library skill.
fn add_copies(
    app: &App,
    entries: &mut [Entry],
    library: &[LibrarySkill],
    deployments: &[Deployment],
    found: &mut HashMap<PathBuf, Skill>,
) {
    let position: HashMap<&str, usize> =
        library.iter().enumerate().map(|(at, skill)| (skill.slug.as_str(), at)).collect();
    for row in deployments.iter().filter(|row| row.mode == Mode::Copy && row.present) {
        // A link in its place leads to somebody else's skill.
        if files::is_link(&row.path) {
            continue;
        }
        let Ok(real) = crate::files::canonicalize(&row.path) else { continue };
        let (Some(at), Some(copy)) = (position.get(row.slug.as_str()), found.remove(&real)) else {
            continue;
        };
        let entry = &mut entries[*at];
        let hash = app.facts.get(&copy.path, &copy).hash;
        let is_ours = hash.as_ref() == Some(&row.content_hash)
            // Equal to the library also counts: nothing would be lost.
            || (hash.is_some() && hash == app.facts.get(&entry.folder, &entry.skill).hash);
        for agent in copy.agents {
            if !entry.skill.agents.contains(&agent) {
                entry.skill.agents.push(agent);
            }
        }
        for mut location in copy.locations {
            location.edited = !is_ours;
            entry.skill.locations.push(location);
        }
    }
}

/// Switched-off skills are not in any agent's folder, so no scan finds them.
fn add_switched_off(app: &App, entries: &mut Vec<Entry>, off: &[Parked]) -> Result<()> {
    if off.is_empty() {
        return Ok(());
    }
    let readers = library::readers(app)?;
    for parked in off {
        let old_places: Vec<Location> =
            parked.items.iter().map(|item| old_place(item, &readers)).collect();
        for id in library::skill_ids(parked) {
            if let Some(entry) = entries.iter_mut().find(|entry| entry.skill.id == id) {
                entry.off_id = Some(parked.id.clone());
                entry.skill.locations.extend(old_places.iter().cloned());
            } else if id.starts_with("disk:") {
                entries.push(switched_off_entry(app, parked, id, old_places.clone()));
            }
        }
    }
    Ok(())
}

fn old_place(item: &parked::Item, readers: &[library::Reader]) -> Location {
    let mut place = Location {
        path: item.original.clone(),
        is_link: item.link_target.is_some(),
        agents: Vec::new(),
        origin: Origin::Global,
        project_id: None,
        edited: false,
        plugin: None,
    };
    for reader in library::readers_of(readers, &item.original) {
        if reader.installed && !place.agents.contains(&reader.agent_id) {
            place.agents.push(reader.agent_id.clone());
        }
        if let Some(project) = &reader.project_id {
            place.origin = Origin::Project;
            place.project_id = Some(project.clone());
        }
    }
    place
}

/// A skill outside the library. Its files wait with the parked things.
fn switched_off_entry(app: &App, parked: &Parked, id: String, places: Vec<Location>) -> Entry {
    let folder_at = parked.items.iter().position(|item| item.link_target.is_none());
    let (path, folder) = match (folder_at, parked.items.first()) {
        (Some(at), _) => {
            (parked.items[at].original.clone(), parked::stored_path(app, &parked.id, at))
        }
        // Only links were moved away. The files are where they always were.
        (None, Some(link)) => (link.original.clone(), link.link_target.clone().unwrap_or_default()),
        (None, None) => (PathBuf::new(), PathBuf::new()),
    };
    let mut skill = scan::read_folder(&folder);
    if folder_at.is_none() && !folder.is_dir() {
        skill.problems = vec![Problem::BrokenLink];
    }
    if skill.name == file_name(&folder) {
        // The stored folder has a number for a name.
        skill.name = parked.label.clone();
    }
    Entry {
        skill: Skill { id, path, locations: places, ..skill },
        slug: None,
        off_id: Some(parked.id.clone()),
        folder,
    }
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl Catalog {
    /// Skills that are switched on, for the functions that compare skills.
    pub fn switched_on(self) -> Vec<Skill> {
        let on = self.entries.into_iter().filter(|entry| entry.off_id.is_none());
        on.map(|entry| entry.skill).collect()
    }

    /// The id of the library skill that came from the same place as a skill on
    /// skills.sh.
    pub fn installed_from(&self, skill: &MarketSkill) -> Option<String> {
        let folder = skill.id.rsplit('/').next()?;
        let is_same = |known: &&LibrarySkill| {
            let url = known.source.url.as_deref().unwrap_or_default().trim_end_matches(".git");
            let last = known.source.subpath.as_deref().and_then(|path| path.rsplit('/').next());
            url.to_lowercase().ends_with(&format!("/{}", skill.source.to_lowercase()))
                && (last == Some(folder) || known.slug == folder)
        };
        self.library.values().find(is_same).map(|known| library::library_id(&known.slug))
    }
}

/// Everything the skill list shows.
pub fn list(app: &App) -> Result<List> {
    let catalog = read(app)?;
    let extras = Extras::read(app)?;
    let Catalog { entries, installed_agents, unreadable_folders, library } = catalog;
    // Reading every file of every skill takes a while the first time.
    app.facts.prepare(&entries);
    let skills = entries.into_iter().map(|entry| extras.row(app, entry, &library)).collect();
    Ok(List { skills, installed_agents, unreadable_folders })
}

/// Finds one skill by its id.
pub fn find(app: &App, id: &str) -> Result<Entry> {
    read(app)?
        .entries
        .into_iter()
        .find(|entry| entry.skill.id == id)
        .ok_or_else(|| Error::not_found("That skill is no longer there."))
}

/// Everything about one skill, with its text and its files.
pub fn detail(app: &App, id: &str) -> Result<Detail> {
    let Catalog { entries, library, .. } = read(app)?;
    let entry = entries
        .into_iter()
        .find(|entry| entry.skill.id == id)
        .ok_or_else(|| Error::not_found("That skill is no longer there."))?;
    let document = facts::skill_text(&entry.folder);
    let file_list = files_of::list(&entry.folder);
    let row = Extras::read(app)?.row(app, entry, &library);
    let shared_with = row
        .skill
        .locations
        .iter()
        .map(|place| (place.path.display().to_string(), place.agents.clone()))
        .collect();
    Ok(Detail { document, file_list, versions: library::versions(app, id)?, shared_with, row })
}

/// What our own data says about skills.
struct Extras {
    labels: BTreeMap<String, Label>,
    /// Preset ids by library skill.
    presets: HashMap<String, Vec<String>>,
    usage: usage::Summary,
    /// Without the logs, "never used" would be a guess.
    counts_uses: bool,
}

impl Extras {
    fn read(app: &App) -> Result<Self> {
        let mut by_skill: HashMap<String, Vec<String>> = HashMap::new();
        for preset in presets::list(app)? {
            for slug in preset.slugs {
                by_skill.entry(slug).or_default().push(preset.id.clone());
            }
        }
        let counts_uses = usage::is_allowed(app)?;
        let usage = if counts_uses { usage::summary(app)? } else { usage::Summary::new() };
        Ok(Self { labels: organize::labels(app)?, presets: by_skill, usage, counts_uses })
    }

    fn row(&self, app: &App, entry: Entry, library: &HashMap<String, LibrarySkill>) -> SkillRow {
        let facts = app.facts.get(&entry.folder, &entry.skill);
        let Entry { mut skill, slug, off_id, .. } = entry;
        skill.problems.extend(facts.secrets.into_iter().map(Problem::Secret));
        let library = slug.as_ref().and_then(|slug| library.get(slug));
        let used = usage::usage_of(&skill, &self.usage);
        SkillRow {
            content_hash: facts.hash,
            managed_by: managed_by(&skill, slug.is_some()),
            off_id,
            label: self.labels.get(&skill.id).cloned().unwrap_or_default(),
            presets: slug
                .as_ref()
                .and_then(|slug| self.presets.get(slug))
                .cloned()
                .unwrap_or_default(),
            source: library.map(|skill| skill.source.clone()),
            update_status: library.map(|skill| skill.update_status.clone()),
            update_detail: library.and_then(|skill| skill.update_detail.clone()),
            cost: facts.cost,
            usage: RowUsage {
                quality: if self.counts_uses { quality(&skill, &used) } else { Quality::None },
                runs: used.runs,
                runs_30d: used.runs_30d,
                last_at: used.last_at,
            },
            slug,
            skill,
        }
    }
}

fn managed_by(skill: &Skill, in_library: bool) -> ManagedBy {
    if in_library {
        ManagedBy::Library
    } else if skill.locations.iter().any(|place| place.origin == Origin::Plugin) {
        ManagedBy::Plugin
    } else {
        ManagedBy::Disk
    }
}

/// How far the counts of one skill can be trusted. One agent that only gives an
/// estimate makes the sum an estimate.
fn quality(skill: &Skill, used: &SkillUsage) -> Quality {
    let agents = if used.agents.is_empty() { &skill.agents } else { &used.agents };
    let found: Vec<Quality> = agents.iter().map(|agent| usage::quality(agent)).collect();
    if found.contains(&Quality::Estimate) {
        Quality::Estimate
    } else if found.contains(&Quality::Exact) {
        Quality::Exact
    } else {
        Quality::None
    }
}
