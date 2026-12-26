//! `skill-difference.json`: sources, tags, notes, stars and presets.
//!
//! It holds no secrets and no paths of this computer. A file that comes from
//! the repository is untrusted, so `clean` checks every part of it.

use std::collections::{BTreeMap, BTreeSet};

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::address::check_address;
use super::merge::pick;
use crate::app::{App, random_id};
use crate::error::{Code, Error, Result};
use crate::files;
use crate::library::{Source, SourceKind};
use crate::mcp::secrets::mask_text;

const FORMAT: u32 = 1;
const MAX_NOTE: usize = 20_000;
const MAX_NAME: usize = 200;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Labels {
    pub format: u32,
    pub skills: BTreeMap<String, About>,
    /// By name, because each computer has its own preset ids.
    pub presets: BTreeMap<String, Preset>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub source: Option<Source>,
    pub note: String,
    pub starred: bool,
    pub tags: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    pub description: String,
    pub icon: Option<String>,
    pub slugs: Vec<String>,
}

impl Labels {
    /// Reads the labels of this computer.
    pub fn read(app: &App) -> Result<Self> {
        let mut labels = Self { format: FORMAT, ..Self::default() };
        let db = app.db();

        let mut query = db.prepare(
            "SELECT library.slug, source_kind, source_url, source_ref, source_subpath,
                    source_revision, COALESCE(note, ''), COALESCE(starred, 0)
             FROM library LEFT JOIN skill_labels ON skill_id = 'lib:' || library.slug",
        )?;
        let rows = query.query_map([], |row| {
            let kind: String = row.get(1)?;
            let source = Source {
                kind: kind_from_text(&kind),
                url: row.get(2)?,
                reference: row.get(3)?,
                subpath: row.get(4)?,
                revision: row.get(5)?,
            };
            let about = About {
                source: Some(clean_source(source)),
                note: row.get(6)?,
                starred: row.get(7)?,
                tags: BTreeSet::new(),
            };
            Ok((row.get(0)?, about))
        })?;
        labels.skills = rows.collect::<rusqlite::Result<_>>()?;

        let mut query = db.prepare("SELECT skill_id, tag FROM skill_tags")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let id: String = row.get(0)?;
            // Labels of skills outside the library belong to this computer.
            let about = id.strip_prefix("lib:").and_then(|slug| labels.skills.get_mut(slug));
            if let Some(about) = about {
                about.tags.insert(row.get(1)?);
            }
        }

        let mut query = db.prepare(
            "SELECT name, description, icon, slug FROM presets
             LEFT JOIN preset_skills ON preset_id = id
             ORDER BY presets.position, preset_skills.position",
        )?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let preset = labels.presets.entry(row.get(0)?).or_default();
            preset.description = row.get(1)?;
            preset.icon = row.get(2)?;
            preset.slugs.extend(row.get::<_, Option<String>>(3)?);
        }
        Ok(labels)
    }

    /// Reads the file from a repository and leaves out everything suspicious.
    pub fn from_backup(bytes: &[u8]) -> Result<Self> {
        let labels: Self = serde_json::from_slice(bytes).map_err(|_| {
            Error::new(Code::Git, "skill-difference.json in the backup could not be read.")
        })?;
        if labels.format > FORMAT {
            return Err(Error::new(
                Code::Unsupported,
                "The backup was made by a newer version of Skill Difference. Please update.",
            ));
        }
        Ok(labels.clean())
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    fn clean(mut self) -> Self {
        self.format = FORMAT;
        self.skills.retain(|slug, _| is_slug(slug));
        for about in self.skills.values_mut() {
            about.source = about.source.take().map(clean_source);
            about.note = about.note.chars().take(MAX_NOTE).collect();
            about.tags.retain(|tag| is_name(tag));
        }
        self.presets.retain(|name, _| is_name(name));
        for preset in self.presets.values_mut() {
            preset.description = preset.description.chars().take(MAX_NOTE).collect();
            preset.icon = preset.icon.take().filter(|icon| is_name(icon));
            let mut seen = BTreeSet::new();
            preset.slugs.retain(|slug| is_slug(slug) && seen.insert(slug.clone()));
        }
        self
    }

    /// Joins the changes of both sides. Each label is decided on its own, so a
    /// note from one computer and a tag from another both survive.
    pub fn merge(base: &Self, mine: &Self, theirs: &Self) -> Self {
        let mut merged = Self { format: FORMAT, ..Self::default() };
        let nothing = About::default();
        for slug in mine.skills.keys().chain(theirs.skills.keys()) {
            let about = match (mine.skills.get(slug), theirs.skills.get(slug)) {
                (Some(mine), Some(theirs)) => {
                    let base = base.skills.get(slug).unwrap_or(&nothing);
                    merge_about(base, mine, theirs)
                }
                (Some(only), None) | (None, Some(only)) => only.clone(),
                (None, None) => continue,
            };
            merged.skills.insert(slug.clone(), about);
        }
        for name in mine.presets.keys().chain(theirs.presets.keys()) {
            let (mine, theirs) = (mine.presets.get(name), theirs.presets.get(name));
            let chosen = merge_preset(base.presets.get(name), mine, theirs);
            if let Some(preset) = chosen {
                merged.presets.insert(name.clone(), preset.clone());
            }
        }
        merged
    }

    /// Writes these labels into the database, for the skills that exist here.
    pub fn apply(&self, app: &App) -> Result<()> {
        let now = Self::read(app)?;
        let mut db = app.db();
        let change = db.transaction()?;
        for (slug, about) in &self.skills {
            let Some(old) = now.skills.get(slug).filter(|old| *old != about) else { continue };
            let id = format!("lib:{slug}");
            change.execute(
                "INSERT INTO skill_labels (skill_id, note, starred) VALUES (?1, ?2, ?3)
                 ON CONFLICT (skill_id) DO UPDATE
                 SET note = excluded.note, starred = excluded.starred",
                params![id, about.note, about.starred],
            )?;
            change.execute("DELETE FROM skill_tags WHERE skill_id = ?1", [&id])?;
            for tag in &about.tags {
                change.execute(
                    "INSERT INTO skill_tags (skill_id, tag) VALUES (?1, ?2)",
                    [&id, tag],
                )?;
            }
            if let Some(source) = about.source.as_ref().filter(|_| about.source != old.source) {
                change.execute(
                    "UPDATE library SET source_kind = ?2, source_url = ?3, source_ref = ?4,
                     source_subpath = ?5, source_revision = ?6 WHERE slug = ?1",
                    params![
                        slug,
                        kind_to_text(&source.kind),
                        source.url,
                        source.reference,
                        source.subpath,
                        source.revision
                    ],
                )?;
            }
        }
        for name in now.presets.keys().filter(|name| !self.presets.contains_key(*name)) {
            change.execute("DELETE FROM presets WHERE name = ?1", [name])?;
        }
        for (name, preset) in &self.presets {
            if now.presets.get(name) != Some(preset) {
                write_preset(&change, name, preset)?;
            }
        }
        change.commit()?;
        Ok(())
    }
}

/// `None` means the preset is not there, because it was deleted or never made.
fn merge_preset<'a>(
    base: Option<&Preset>,
    mine: Option<&'a Preset>,
    theirs: Option<&'a Preset>,
) -> Option<&'a Preset> {
    if theirs == base {
        mine
    } else if mine == base {
        theirs
    } else {
        // Both changed it. A change is worth more than a deletion.
        mine.or(theirs)
    }
}

fn write_preset(db: &rusqlite::Connection, name: &str, preset: &Preset) -> Result<()> {
    db.execute(
        "INSERT INTO presets (id, name, description, icon, position)
         VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(position), 0) + 1 FROM presets))
         ON CONFLICT (name) DO UPDATE
         SET description = excluded.description, icon = excluded.icon",
        params![random_id(), name, preset.description, preset.icon],
    )?;
    let id: String =
        db.query_row("SELECT id FROM presets WHERE name = ?1", [name], |row| row.get(0))?;
    db.execute("DELETE FROM preset_skills WHERE preset_id = ?1", [&id])?;
    for (position, slug) in preset.slugs.iter().enumerate() {
        // Only skills that are in this library.
        db.execute(
            "INSERT INTO preset_skills (preset_id, slug, position)
             SELECT ?1, slug, ?3 FROM library WHERE slug = ?2",
            params![id, slug, position as i64],
        )?;
    }
    Ok(())
}

fn merge_about(base: &About, mine: &About, theirs: &About) -> About {
    let tags = mine.tags.union(&theirs.tags).filter(|tag| {
        // Gone on one side but known before means somebody removed it.
        let on_both = mine.tags.contains(*tag) && theirs.tags.contains(*tag);
        on_both || !base.tags.contains(*tag)
    });
    About {
        source: pick(&base.source, &mine.source, &theirs.source),
        note: pick(&base.note, &mine.note, &theirs.note),
        starred: pick(&base.starred, &mine.starred, &theirs.starred),
        tags: tags.cloned().collect(),
    }
}

/// Used in both directions: nothing private leaves, nothing dangerous enters.
pub fn clean_source(source: Source) -> Source {
    let local = |kind| Source { kind, url: None, reference: None, subpath: None, revision: None };
    let online = matches!(source.kind, SourceKind::Git | SourceKind::SkillsSh);
    // Local folders and archives are paths on one computer.
    let url = source
        .url
        .filter(|url| online && check_address(url).is_ok() && mask_text(url, None) == *url);
    if url.is_none() {
        return local(if online { SourceKind::Local } else { source.kind });
    }
    let argument = |text: &String| is_name(text) && !text.starts_with('-');
    let inside = |text: &String| {
        text.len() <= 1000
            && !text.starts_with(['/', '-'])
            && !text.contains(['\\', ':'])
            && !text.chars().any(char::is_control)
            && !text.split('/').any(|part| part == "..")
    };
    Source {
        kind: source.kind,
        url,
        reference: source.reference.filter(argument),
        subpath: source.subpath.filter(inside),
        revision: source.revision.filter(argument),
    }
}

pub fn is_slug(text: &str) -> bool {
    files::slug(text).as_deref() == Some(text)
}

fn is_name(text: &str) -> bool {
    !text.trim().is_empty() && text.len() <= MAX_NAME && !text.chars().any(char::is_control)
}

fn kind_from_text(text: &str) -> SourceKind {
    match text {
        "git" => SourceKind::Git,
        "skills_sh" => SourceKind::SkillsSh,
        "archive" => SourceKind::Archive,
        _ => SourceKind::Local,
    }
}

fn kind_to_text(kind: &SourceKind) -> &'static str {
    match kind {
        SourceKind::Git => "git",
        SourceKind::SkillsSh => "skills_sh",
        SourceKind::Archive => "archive",
        SourceKind::Local => "local",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(note: &str, tags: &[&str]) -> About {
        let tags = tags.iter().map(ToString::to_string).collect();
        About { note: note.to_string(), tags, ..About::default() }
    }

    fn with_skill(about: About) -> Labels {
        Labels { skills: BTreeMap::from([("pdf".to_string(), about)]), ..Labels::default() }
    }

    #[test]
    fn labels_from_both_sides_are_joined() {
        let base = with_skill(about("old", &["a", "b"]));
        let mine = with_skill(about("old", &["b", "mine"])); // removed a
        let theirs = with_skill(about("new", &["a", "b", "theirs"]));
        let merged = Labels::merge(&base, &mine, &theirs);
        assert_eq!(merged.skills["pdf"], about("new", &["b", "mine", "theirs"]));
    }

    #[test]
    fn presets_follow_the_side_that_changed() {
        let preset = |text: &str| Preset { description: text.to_string(), ..Preset::default() };
        let one = |preset: Option<Preset>| Labels {
            presets: preset.map(|preset| ("p".to_string(), preset)).into_iter().collect(),
            ..Labels::default()
        };
        let cases = [
            // base, mine, theirs, expected
            (Some("a"), None, Some("a"), None),
            (Some("a"), Some("a"), None, None),
            (Some("a"), Some("b"), None, Some("b")),
            (Some("a"), None, Some("b"), Some("b")),
            (Some("a"), Some("b"), Some("c"), Some("b")),
            (Some("a"), Some("a"), Some("c"), Some("c")),
            (None, None, Some("a"), Some("a")),
            (None, Some("a"), None, Some("a")),
        ];
        for (base, mine, theirs, expected) in cases {
            let [base, mine, theirs, expected] =
                [base, mine, theirs, expected].map(|text| one(text.map(preset)));
            let merged = Labels::merge(&base, &mine, &theirs);
            assert_eq!(merged.presets, expected.presets, "{base:?} {mine:?} {theirs:?}");
        }
    }

    #[test]
    fn unsafe_parts_of_the_file_are_left_out() {
        let bytes = br#"{"format": 1, "skills": {
            "../evil": {"note": "x"},
            "ok": {"tags": ["good", "bad\ntag"], "source": {"kind": "git",
                "url": "ext::sh -c evil", "reference": null, "subpath": null, "revision": null}},
            "two": {"source": {"kind": "git", "url": "https://a.b/c",
                "reference": "--upload-pack=x", "subpath": "../..", "revision": "abc"}}},
            "presets": {"p": {"slugs": ["ok", "ok", "../evil"]}}}"#;
        let labels = Labels::from_backup(bytes).unwrap();
        assert_eq!(labels.skills.keys().collect::<Vec<_>>(), ["ok", "two"]);
        assert_eq!(labels.skills["ok"].tags.len(), 1);
        assert_eq!(labels.skills["ok"].source.as_ref().unwrap().url, None);
        let source = labels.skills["two"].source.clone().unwrap();
        assert!(source.reference.is_none() && source.subpath.is_none());
        assert_eq!(source.revision.as_deref(), Some("abc"));
        assert_eq!(labels.presets["p"].slugs, ["ok"]);
        assert!(Labels::from_backup(br#"{"format": 2}"#).is_err());
    }

    #[test]
    fn private_sources_do_not_leave_this_computer() {
        let source = |kind, url: &str| Source {
            kind,
            url: Some(url.to_string()),
            reference: None,
            subpath: Some("/Users/me".to_string()),
            revision: None,
        };
        let hidden = [
            source(SourceKind::Local, "/Users/me/skills"),
            source(SourceKind::Archive, "/Users/me/a.zip"),
            source(SourceKind::Git, "https://me:pw@a.b/c"),
        ];
        for source in hidden {
            let clean = clean_source(source);
            assert!(clean.url.is_none() && clean.subpath.is_none());
        }
        let public = clean_source(source(SourceKind::Git, "https://a.b/c"));
        assert_eq!(public.url.as_deref(), Some("https://a.b/c"));
        assert!(public.subpath.is_none());
    }
}
