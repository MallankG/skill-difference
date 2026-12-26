//! Tags, notes and stars. Presets are in [`presets`].

pub mod presets;

use std::collections::BTreeMap;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::error::{Error, Result};

/// The longest tag, in characters.
const MAX_TAG: usize = 40;

/// What the person wrote about one skill.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Label {
    pub note: String,
    pub starred: bool,
    pub tags: Vec<String>,
}

/// A change to the labels of skills. Missing fields stay as they are.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LabelChange {
    pub note: Option<String>,
    pub starred: Option<bool>,
    pub add_tags: Vec<String>,
    pub remove_tags: Vec<String>,
}

/// Changes the labels of several skills. `ids` are skill ids such as `lib:pdf`.
pub fn label(app: &App, ids: &[String], change: &LabelChange) -> Result<()> {
    if let Some(id) = ids.iter().find(|id| !is_skill_id(id)) {
        return Err(Error::invalid(format!("{id} is not the id of a skill.")));
    }
    let add = clean_tags(&change.add_tags)?;

    let mut db = app.db();
    // Dropping a transaction without `commit` undoes it, so an error halfway
    // changes nothing.
    let saving = db.transaction()?;
    let known = known_tags(&saving)?;
    for id in ids {
        saving.execute("INSERT OR IGNORE INTO skill_labels (skill_id) VALUES (?1)", [id])?;
        saving.execute(
            "UPDATE skill_labels SET note = COALESCE(?2, note), starred = COALESCE(?3, starred)
             WHERE skill_id = ?1",
            params![id, change.note, change.starred],
        )?;
        for tag in change.remove_tags.iter().flat_map(|tag| spellings(&known, tag)) {
            saving.execute("DELETE FROM skill_tags WHERE skill_id = ?1 AND tag = ?2", [id, tag])?;
        }
        for tag in &add {
            // Reusing the spelling of an existing tag keeps `pdf` and `PDF`
            // from becoming two tags.
            let tag = spellings(&known, tag).next().unwrap_or(tag);
            saving.execute(
                "INSERT OR IGNORE INTO skill_tags (skill_id, tag) VALUES (?1, ?2)",
                [id, tag],
            )?;
        }
    }
    saving.commit()?;
    Ok(())
}

/// The labels of every skill that has some, by skill id.
pub fn labels(app: &App) -> Result<BTreeMap<String, Label>> {
    let db = app.db();
    let mut labels: BTreeMap<String, Label> = BTreeMap::new();

    let mut query = db.prepare("SELECT skill_id, note, starred FROM skill_labels")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        let label = Label { note: row.get(1)?, starred: row.get(2)?, tags: Vec::new() };
        labels.insert(row.get(0)?, label);
    }

    let mut query = db.prepare("SELECT skill_id, tag FROM skill_tags")?;
    let mut rows = query.query([])?;
    while let Some(row) = rows.next()? {
        labels.entry(row.get(0)?).or_default().tags.push(row.get(1)?);
    }
    for label in labels.values_mut() {
        label.tags.sort_by_key(|tag| tag.to_lowercase());
    }
    // A cleared note leaves an empty row behind.
    labels.retain(|_, label| *label != Label::default());
    Ok(labels)
}

/// Renames a tag everywhere. When the new name is already a tag, the two
/// become one.
pub fn rename_tag(app: &App, from: &str, to: &str) -> Result<()> {
    let to = clean_name(to, MAX_TAG)?;
    let mut db = app.db();
    let saving = db.transaction()?;
    let known = known_tags(&saving)?;
    let old: Vec<&String> = spellings(&known, from).collect();
    if old.is_empty() {
        return Err(no_tag(from));
    }
    // `pdf` to `PDF` only changes the spelling. Otherwise an existing tag
    // keeps its own spelling.
    let to = match spellings(&known, &to).next() {
        Some(existing) if !same_text(from, &to) => existing,
        _ => &to,
    };
    for old in old.into_iter().filter(|old| *old != to) {
        // `OR IGNORE` skips skills that already have the new tag. Their old
        // tag is then removed by the second line.
        saving.execute("UPDATE OR IGNORE skill_tags SET tag = ?2 WHERE tag = ?1", [old, to])?;
        saving.execute("DELETE FROM skill_tags WHERE tag = ?1", [old])?;
    }
    saving.commit()?;
    Ok(())
}

/// Takes a tag off every skill.
pub fn delete_tag(app: &App, tag: &str) -> Result<()> {
    let mut db = app.db();
    let saving = db.transaction()?;
    let known = known_tags(&saving)?;
    let mut removed = 0;
    for tag in spellings(&known, tag) {
        removed += saving.execute("DELETE FROM skill_tags WHERE tag = ?1", [tag])?;
    }
    if removed == 0 {
        return Err(no_tag(tag));
    }
    saving.commit()?;
    Ok(())
}

fn no_tag(tag: &str) -> Error {
    Error::not_found(format!("There is no tag called {tag}."))
}

/// Skill ids are described in docs/ARCHITECTURE.md.
fn is_skill_id(id: &str) -> bool {
    ["lib:", "disk:"]
        .iter()
        .any(|start| id.strip_prefix(start).is_some_and(|rest| !rest.is_empty()))
}

/// Checks tags and leaves out repeats such as `pdf` and `PDF`.
fn clean_tags(tags: &[String]) -> Result<Vec<String>> {
    let mut clean: Vec<String> = Vec::new();
    for tag in tags {
        let tag = clean_name(tag, MAX_TAG)?;
        if !clean.iter().any(|other| same_text(other, &tag)) {
            clean.push(tag);
        }
    }
    Ok(clean)
}

fn known_tags(db: &Connection) -> Result<Vec<String>> {
    let mut query = db.prepare("SELECT DISTINCT tag FROM skill_tags ORDER BY tag")?;
    let tags = query.query_map([], |row| row.get(0))?;
    Ok(tags.collect::<rusqlite::Result<_>>()?)
}

/// How a tag is written in the database. Usually one spelling, or none.
fn spellings<'a>(known: &'a [String], tag: &str) -> impl Iterator<Item = &'a String> {
    let tag = tag.trim().to_lowercase();
    known.iter().filter(move |other| other.to_lowercase() == tag)
}

/// Compares names the way people do: `pdf` and `PDF` are the same.
pub(crate) fn same_text(one: &str, other: &str) -> bool {
    one.trim().to_lowercase() == other.trim().to_lowercase()
}

/// Checks a name the person typed, and removes spaces around it.
pub(crate) fn clean_name(text: &str, max: usize) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::invalid("The name cannot be empty."));
    }
    if text.chars().count() > max {
        return Err(Error::invalid(format!("Use at most {max} characters for the name.")));
    }
    if text.chars().any(char::is_control) {
        return Err(Error::invalid("The name cannot have line breaks or invisible characters."));
    }
    Ok(text.to_string())
}

/// Puts `wanted` first and everything else after it, in its old order. That way
/// nothing gets lost when the page did not know about a new item yet.
pub(crate) fn new_order(current: &[String], wanted: &[String]) -> Result<Vec<String>> {
    let mut order: Vec<String> = Vec::new();
    for id in wanted {
        if !current.contains(id) {
            return Err(Error::not_found(format!("{id} does not exist.")));
        }
        if order.contains(id) {
            return Err(Error::invalid(format!("{id} is in the list twice.")));
        }
        order.push(id.clone());
    }
    order.extend(current.iter().filter(|id| !wanted.contains(id)).cloned());
    Ok(order)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    #[test]
    fn a_new_order_never_loses_items() {
        let current = list(&["a", "b", "c"]);
        assert_eq!(new_order(&current, &list(&["c", "a"])).unwrap(), ["c", "a", "b"]);
        assert!(new_order(&current, &list(&["x"])).is_err());
        assert!(new_order(&current, &list(&["a", "a"])).is_err());
    }

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(clean_name("  my tag ", 40).unwrap(), "my tag");
        assert_eq!(clean_name(&"é".repeat(40), 40).unwrap().chars().count(), 40);
        for bad in ["  ", "a\nb", &"x".repeat(41)] {
            assert!(clean_name(bad, 40).is_err());
        }
    }

    #[test]
    fn repeated_tags_are_kept_once() {
        assert_eq!(
            clean_tags(&list(&["PDF", " pdf", "Écrit", "écrit"])).unwrap(),
            ["PDF", "Écrit"]
        );
    }
}
