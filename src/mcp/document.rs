//! Changes one entry in a settings file and leaves the rest as it was.
//!
//! Entries are JSON objects here, also for TOML files, so the rest of the
//! module does not need to know which kind of file it is.

use serde_json::{Map, Value};
use toml_edit::{DocumentMut, Item, Table, TableLike};

use super::agents::Format;
use super::json_text;
use crate::error::{Code, Error, Result};

pub type Entry = Map<String, Value>;

const BOM: char = '\u{feff}';

/// A settings file that was read.
pub struct Document {
    format: Format,
    text: String,
    /// All settings.
    pub root: Entry,
    /// The file has comments or extra commas that writing would lose.
    has_comments: bool,
}

impl Document {
    /// An error never quotes the file, because it may hold secrets.
    pub fn read(text: &str, format: Format) -> std::result::Result<Self, String> {
        let plain = text.trim_start_matches(BOM);
        let mut has_comments = false;
        let root = match format {
            Format::Toml => {
                let document: DocumentMut =
                    plain.parse().map_err(|error: toml_edit::TomlError| {
                        let start = error.span().map_or(0, |span| span.start);
                        let before = plain.get(..start).unwrap_or_default();
                        not_understood(before.matches('\n').count() + 1)
                    })?;
                table_to_json(document.as_table())
            }
            Format::Json if plain.trim().is_empty() => Entry::new(),
            Format::Json => match serde_json::from_str(plain) {
                Ok(root) => root,
                Err(error) => {
                    has_comments = true;
                    serde_json::from_str(&json_text::without_comments(plain))
                        .map_err(|_| not_understood(error.line()))?
                }
            },
        };
        Ok(Self { format, text: text.to_string(), root, has_comments })
    }

    /// The file's new text with `entry` at `path`, or without that entry.
    pub fn with_entry(&self, path: &[String], entry: Option<&Entry>) -> Result<String> {
        if self.has_comments {
            return Err(Error::new(
                Code::Unsupported,
                "This settings file has comments or extra commas that would be lost. \
                 Please change it in a text editor.",
            ));
        }
        let plain = self.text.trim_start_matches(BOM);
        let changed = match self.format {
            Format::Json => {
                let plain = if plain.trim().is_empty() { "{}\n" } else { plain };
                match entry {
                    Some(entry) => json_text::set(plain, path, &Value::Object(entry.clone()))?,
                    None => json_text::remove(plain, path),
                }
            }
            Format::Toml => self.changed_toml(plain, path, entry)?,
        };
        let bom = if self.text.starts_with(BOM) { "\u{feff}" } else { "" };
        Ok(format!("{bom}{changed}"))
    }

    fn changed_toml(&self, text: &str, path: &[String], entry: Option<&Entry>) -> Result<String> {
        let [container, name] = path else {
            return Err(Error::invalid("This settings file has an unexpected shape."));
        };
        let mut document: DocumentMut =
            text.parse().map_err(|_| Error::invalid("This settings file could not be read."))?;
        let servers = document.entry(container).or_insert_with(|| {
            let mut table = Table::new();
            table.set_implicit(true); // Do not write an empty `[mcp_servers]` line.
            Item::Table(table)
        });
        let servers = servers.as_table_like_mut().ok_or_else(|| unexpected(container))?;

        match entry {
            None => {
                servers.remove(name);
            }
            Some(new) => {
                if !servers.contains_key(name) {
                    servers.insert(name, Item::Table(Table::new()));
                }
                let table = servers.get_mut(name).and_then(Item::as_table_like_mut);
                update_table(table.ok_or_else(|| unexpected(name))?, new);
            }
        }
        // The TOML library always ends lines with \n.
        let changed = document.to_string();
        Ok(if text.contains("\r\n") {
            changed.replace("\r\n", "\n").replace('\n', "\r\n")
        } else {
            changed
        })
    }
}

fn not_understood(line: usize) -> String {
    format!("This settings file could not be read. There is a mistake near line {line}.")
}

fn unexpected(name: &str) -> Error {
    Error::invalid(format!("\"{name}\" in this settings file has an unexpected shape."))
}

/// Changes only what is different, so comments and layout survive.
fn update_table(table: &mut dyn TableLike, new: &Entry) {
    let old = table_to_json(table);
    for name in old.keys().filter(|name| !new.contains_key(*name)) {
        table.remove(name);
    }
    for (name, value) in new.iter().filter(|(name, value)| old.get(*name) != Some(*value)) {
        let inner = table.get_mut(name).and_then(Item::as_table_like_mut);
        if let (Some(inner), Value::Object(value)) = (inner, value) {
            update_table(inner, value);
            continue;
        }
        let Some(mut value) = json_to_toml(value) else { continue };
        match table.get_mut(name) {
            Some(Item::Value(old)) => {
                // Spaces and a comment on the same line belong to the old value.
                *value.decor_mut() = old.decor().clone();
                *old = value;
            }
            _ => {
                table.insert(name, Item::Value(value));
            }
        }
    }
}

fn table_to_json(table: &dyn TableLike) -> Entry {
    table.iter().map(|(name, item)| (name.to_string(), item_to_json(item))).collect()
}

fn item_to_json(item: &Item) -> Value {
    match item {
        Item::None => Value::Null,
        Item::Value(value) => toml_to_json(value),
        Item::Table(table) => Value::Object(table_to_json(table)),
        Item::ArrayOfTables(tables) => {
            tables.iter().map(|table| Value::Object(table_to_json(table))).collect()
        }
    }
}

fn toml_to_json(value: &toml_edit::Value) -> Value {
    match value {
        toml_edit::Value::String(text) => Value::from(text.value().as_str()),
        toml_edit::Value::Integer(number) => Value::from(*number.value()),
        toml_edit::Value::Float(number) => Value::from(*number.value()),
        toml_edit::Value::Boolean(yes) => Value::from(*yes.value()),
        toml_edit::Value::Datetime(time) => Value::from(time.value().to_string()),
        toml_edit::Value::Array(items) => items.iter().map(toml_to_json).collect(),
        toml_edit::Value::InlineTable(table) => Value::Object(table_to_json(table)),
    }
}

/// `None` for null, which TOML does not have.
fn json_to_toml(value: &Value) -> Option<toml_edit::Value> {
    Some(match value {
        Value::Null => return None,
        Value::Bool(yes) => (*yes).into(),
        Value::Number(number) => match number.as_i64() {
            Some(whole) => whole.into(),
            None => number.as_f64()?.into(),
        },
        Value::String(text) => text.as_str().into(),
        Value::Array(items) => {
            items.iter().filter_map(json_to_toml).collect::<toml_edit::Array>().into()
        }
        Value::Object(fields) => {
            let mut table = toml_edit::InlineTable::new();
            for (name, value) in fields {
                if let Some(value) = json_to_toml(value) {
                    table.insert(name, value);
                }
            }
            table.into()
        }
    })
}
