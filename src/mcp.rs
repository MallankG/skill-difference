//! Reads and changes the MCP servers of supported agents.
//!
//! The agent's own settings file is the truth. We change one entry in it, keep
//! a copy of the old file, and never show or log a secret.

mod agents;
mod document;
mod json_text;
pub(crate) mod secrets;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app::{App, random_id};
use crate::error::{Code, Error, Result};
use crate::files;
use agents::{Format, McpAgent, Switch};
use document::{Document, Entry};
use secrets::{mask_args, mask_text, unmask_args, unmask_text, unmask_value};

pub use secrets::MASK;

/// How many old copies of each settings file, and how many undo records, stay.
const COPIES_KEPT: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// A program on this computer.
    Stdio,
    /// A web address.
    Http,
}

/// One server as the page sees it. There is no `Debug` on purpose: a server
/// that is being saved holds real secrets, and they must not reach a log.
#[derive(Clone, Serialize, Deserialize)]
pub struct McpServer {
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub on: bool,
    pub transport: Transport,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Serialize)]
pub struct AgentServers {
    pub agent_id: String,
    pub file: PathBuf,
    /// Why the file could not be read.
    pub error: Option<String>,
    pub servers: Vec<McpServer>,
}

/// Servers that are off in agents without an off switch, by name.
type Held = BTreeMap<String, Entry>;

/// What `undo` needs to put a removed server back.
#[derive(Serialize, Deserialize)]
struct Removed {
    agent_id: String,
    name: String,
    on: bool,
    path: Vec<String>,
    entry: Entry,
}

/// True when this agent's MCP servers can be shown and changed.
pub fn is_supported(agent_id: &str) -> bool {
    agents::find(agent_id).is_some()
}

/// The servers of every supported agent, with all secrets hidden.
pub fn list(app: &App) -> Result<Vec<AgentServers>> {
    agents::AGENTS.iter().map(|agent| list_one(app, agent)).collect()
}

fn list_one(app: &App, agent: &'static McpAgent) -> Result<AgentServers> {
    let mut servers = Vec::new();
    let mut error = None;
    match Settings::open(app, agent) {
        Ok(settings) => {
            for found in settings.servers() {
                servers.push(to_server(agent, &found.name, &found.entry, is_on(&found.entry)));
            }
        }
        Err(problem) => error = Some(problem.message),
    }
    match read_held(app, agent) {
        Ok(held) => {
            for (name, entry) in &held {
                // After a crash an entry can be in both places. The file wins.
                if !servers.iter().any(|server| server.name == *name) {
                    servers.push(to_server(agent, name, entry, false));
                }
            }
        }
        Err(problem) => error = error.or(Some(problem.message)),
    }
    Ok(AgentServers { agent_id: agent.id.to_string(), file: agent.file(&app.home), error, servers })
}

/// Adds a server or changes the one called `name`. Settings we do not know stay.
pub fn save(app: &App, agent_id: &str, name: &str, server: &McpServer) -> Result<()> {
    let agent = supported(agent_id)?;
    check(name, server)?;
    let _lock = app.write_lock()?;
    let settings = Settings::open(app, agent)?;
    let old = find_server(app, agent, &settings, name)?;
    let (path, old_entry) = match old {
        Some(old) => (old.path, old.entry),
        None => (settings.new_path(name), Entry::new()),
    };
    let entry = merge(agent, &old_entry, server)?;
    place(app, agent, &settings, name, &path, entry, server.on)?;
    app.record("mcp.save", &format!("{} {name}", agent.id))
}

/// Takes a server away and returns an id for `undo`.
pub fn remove(app: &App, agent_id: &str, name: &str) -> Result<String> {
    let agent = supported(agent_id)?;
    let _lock = app.write_lock()?;
    let settings = Settings::open(app, agent)?;
    let server = find_server(app, agent, &settings, name)?.ok_or_else(|| no_such_server(name))?;

    let undo_id = random_id();
    let record = Removed {
        agent_id: agent.id.to_string(),
        name: name.to_string(),
        on: server.on,
        path: server.path.clone(),
        entry: server.entry,
    };
    let folder = undo_folder(app);
    files::write_file(&folder.join(format!("{undo_id}.json")), &serde_json::to_vec(&record)?)?;
    keep_newest(&folder, COPIES_KEPT)?;

    settings.write(app, &server.path, None)?;
    let mut held = read_held(app, agent)?;
    if held.remove(name).is_some() {
        write_held(app, agent, &held)?;
    }
    app.record("mcp.remove", &format!("{} {name}", agent.id))?;
    Ok(undo_id)
}

/// Puts a removed server back.
pub fn undo(app: &App, undo_id: &str) -> Result<()> {
    // The id becomes a file name, so it must not lead anywhere else.
    let valid = !undo_id.is_empty() && undo_id.chars().all(|c| c.is_ascii_hexdigit());
    let path = undo_folder(app).join(format!("{undo_id}.json"));
    if !valid || !path.is_file() {
        return Err(Error::not_found("That server can no longer be brought back."));
    }
    let _lock = app.write_lock()?;
    let bytes = fs::read(&path).map_err(|error| Error::io(&path, error))?;
    let record: Removed = serde_json::from_slice(&bytes)
        .map_err(|_| Error::invalid("The saved copy of that server could not be read."))?;

    let agent = supported(&record.agent_id)?;
    let settings = Settings::open(app, agent)?;
    if find_server(app, agent, &settings, &record.name)?.is_some() {
        return Err(Error::conflict(format!(
            "There is already a server called \"{}\".",
            record.name
        )));
    }
    place(app, agent, &settings, &record.name, &record.path, record.entry, record.on)?;
    fs::remove_file(&path).map_err(|error| Error::io(&path, error))?;
    app.record("mcp.undo", &format!("{} {}", agent.id, record.name))
}

/// Switches a server on or off without losing its settings.
pub fn switch(app: &App, agent_id: &str, name: &str, on: bool) -> Result<()> {
    let agent = supported(agent_id)?;
    let _lock = app.write_lock()?;
    let settings = Settings::open(app, agent)?;
    let server = find_server(app, agent, &settings, name)?.ok_or_else(|| no_such_server(name))?;
    if server.on == on {
        return Ok(());
    }
    place(app, agent, &settings, name, &server.path, server.entry, on)?;
    let action = if on { "mcp.on" } else { "mcp.off" };
    app.record(action, &format!("{} {name}", agent.id))
}

/// A server that already exists, in the settings file or held by us.
struct Found {
    name: String,
    path: Vec<String>,
    entry: Entry,
    on: bool,
}

/// One agent's settings file as it was when we read it.
struct Settings {
    agent: &'static McpAgent,
    file: PathBuf,
    /// `None` when the file does not exist.
    bytes: Option<Vec<u8>>,
    document: Document,
}

impl Settings {
    fn open(app: &App, agent: &'static McpAgent) -> Result<Self> {
        let file = agent.file(&app.home);
        let bytes = read_if_there(&file)?;
        let text = std::str::from_utf8(bytes.as_deref().unwrap_or_default())
            .map_err(|_| Error::invalid(format!("{} is not a text file.", file.display())))?;
        let document = Document::read(text, agent.format)
            .map_err(|reason| Error::invalid(format!("{}: {reason}", file.display())))?;
        Ok(Self { agent, file, bytes, document })
    }

    fn servers(&self) -> Vec<Found> {
        let mut found = Vec::new();
        for container in self.containers() {
            let mut entries = Some(&self.document.root);
            for key in &container {
                entries = entries.and_then(|entries| entries.get(key)).and_then(Value::as_object);
            }
            for (name, entry) in entries.into_iter().flatten() {
                let Value::Object(entry) = entry else { continue };
                // OpenCode keeps other settings next to its servers.
                if self.agent.id == "opencode" && !entry.get("type").is_some_and(Value::is_string) {
                    continue;
                }
                let mut path = container.clone();
                path.push(name.clone());
                let on = is_on(entry);
                found.push(Found { name: name.clone(), path, entry: entry.clone(), on });
            }
        }
        found
    }

    /// The settings that can hold servers. New servers go into the first.
    fn containers(&self) -> Vec<Vec<String>> {
        let first = vec![self.agent.container.to_string()];
        if self.agent.id != "opencode" {
            return vec![first];
        }
        // Version 2 of OpenCode moved servers to `mcp.servers` and still reads
        // the old place. A server that is itself called "servers" has a type.
        let nested = self.document.root.get("mcp").and_then(|mcp| mcp.get("servers"));
        match nested.and_then(Value::as_object) {
            Some(servers) if !servers.get("type").is_some_and(Value::is_string) => {
                vec![vec!["mcp".to_string(), "servers".to_string()], first]
            }
            _ => vec![first],
        }
    }

    fn new_path(&self, name: &str) -> Vec<String> {
        let mut path = self.containers().swap_remove(0);
        path.push(name.to_string());
        path
    }

    /// Writes the entry at `path`, or takes it out. Saves the old file first.
    fn write(&self, app: &App, path: &[String], entry: Option<&Entry>) -> Result<()> {
        if self.bytes.is_none() && entry.is_none() {
            return Ok(());
        }
        let text = self.document.with_entry(path, entry)?;
        if self.bytes.as_deref() == Some(text.as_bytes()) {
            return Ok(());
        }
        // Reading the new text back catches our own mistakes before they land.
        Document::read(&text, self.agent.format).map_err(Error::invalid)?;

        if let Some(bytes) = &self.bytes {
            keep_copy(app, self.agent, bytes)?;
        }
        if read_if_there(&self.file)? != self.bytes {
            return Err(Error::conflict(format!(
                "{} was changed by another program just now. Please try again.",
                self.file.display()
            )));
        }
        files::write_file(&self.file, text.as_bytes())
    }
}

fn read_if_there(file: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(file) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io(file, error)),
    }
}

fn supported(agent_id: &str) -> Result<&'static McpAgent> {
    agents::find(agent_id).ok_or_else(|| {
        Error::new(Code::Unsupported, "MCP servers cannot be changed for this agent yet.")
    })
}

fn no_such_server(name: &str) -> Error {
    Error::not_found(format!("There is no server called \"{name}\"."))
}

fn find_server(
    app: &App,
    agent: &McpAgent,
    settings: &Settings,
    name: &str,
) -> Result<Option<Found>> {
    if let Some(found) = settings.servers().into_iter().find(|found| found.name == name) {
        return Ok(Some(found));
    }
    Ok(read_held(app, agent)?.remove(name).map(|entry| Found {
        name: name.to_string(),
        path: settings.new_path(name),
        entry,
        on: false,
    }))
}

/// Puts an entry where it belongs: in the settings file, or in our own folder
/// when it is off and the agent has no off switch.
fn place(
    app: &App,
    agent: &McpAgent,
    settings: &Settings,
    name: &str,
    path: &[String],
    mut entry: Entry,
    on: bool,
) -> Result<()> {
    let mut held = read_held(app, agent)?;
    if agent.switch == Switch::Aside && !on {
        // Our copy is written first. If the next step fails, the file still has
        // the entry, and the file is what counts.
        held.insert(name.to_string(), entry);
        write_held(app, agent, &held)?;
        return settings.write(app, path, None);
    }
    set_on(agent, path, &mut entry, on);
    settings.write(app, path, Some(&entry))?;
    if held.remove(name).is_some() {
        write_held(app, agent, &held)?;
    }
    Ok(())
}

fn is_on(entry: &Entry) -> bool {
    entry.get("disabled") != Some(&Value::Bool(true))
        && entry.get("enabled") != Some(&Value::Bool(false))
}

fn set_on(agent: &McpAgent, path: &[String], entry: &mut Entry, on: bool) {
    if is_on(entry) == on {
        return;
    }
    // In OpenCode the name of the field depends on where the server is.
    let nested = path.len() > 2;
    match agent.switch {
        Switch::Disabled => entry.insert("disabled".to_string(), Value::Bool(!on)),
        Switch::Enabled if nested => entry.insert("disabled".to_string(), Value::Bool(!on)),
        Switch::Enabled => entry.insert("enabled".to_string(), Value::Bool(on)),
        Switch::Aside => None,
    };
}

/// The page's view of an entry. Everything secret is hidden here.
fn to_server(agent: &McpAgent, name: &str, entry: &Entry, on: bool) -> McpServer {
    let url = stored_url(agent, entry);
    let (command, args) = stored_command(entry);
    McpServer {
        name: name.to_string(),
        on,
        transport: if url.is_some() { Transport::Http } else { Transport::Stdio },
        command: command.map(|command| mask_text(&command, None)),
        args: mask_args(&args),
        url: url.map(|url| mask_text(url, None)),
        env: hidden_values(entry, agent.env_key),
        headers: hidden_values(entry, agent.headers_key),
    }
}

fn stored_url<'a>(agent: &McpAgent, entry: &'a Entry) -> Option<&'a str> {
    agent.url_keys.iter().find_map(|key| entry.get(*key)).and_then(Value::as_str)
}

/// OpenCode writes the command and its arguments as one list.
fn stored_command(entry: &Entry) -> (Option<String>, Vec<String>) {
    match entry.get("command") {
        Some(Value::Array(_)) => {
            let mut parts = texts(entry.get("command")).into_iter();
            (parts.next(), parts.collect())
        }
        Some(Value::String(command)) => (Some(command.clone()), texts(entry.get("args"))),
        _ => (None, texts(entry.get("args"))),
    }
}

fn texts(value: Option<&Value>) -> Vec<String> {
    let items = value.and_then(Value::as_array).into_iter().flatten();
    items
        .map(|item| match item {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
        .collect()
}

fn hidden_values(entry: &Entry, key: &str) -> BTreeMap<String, String> {
    let values = entry.get(key).and_then(Value::as_object).into_iter().flatten();
    values.map(|(name, _)| (name.clone(), MASK.to_string())).collect()
}

fn check(name: &str, server: &McpServer) -> Result<()> {
    if name.trim().is_empty() || name.trim() != name || name.len() > 100 {
        return Err(Error::invalid(
            "Please give the server a short name without spaces around it.",
        ));
    }
    if name.chars().any(char::is_control) {
        return Err(Error::invalid("The server's name has a character that is not allowed."));
    }
    if !server.name.is_empty() && server.name != name {
        return Err(Error::invalid(
            "A server cannot be renamed. Add it with the new name, then remove the old one.",
        ));
    }
    let filled = |text: &Option<String>| text.as_ref().is_some_and(|text| !text.trim().is_empty());
    match server.transport {
        Transport::Stdio if !filled(&server.command) => {
            Err(Error::invalid("Please enter the command that starts the server."))
        }
        Transport::Http if !filled(&server.url) => {
            Err(Error::invalid("Please enter the server's web address."))
        }
        Transport::Http if !looks_like_address(server.url.as_deref().unwrap_or_default()) => {
            Err(Error::invalid("The web address must start with https:// or http://."))
        }
        _ => Ok(()),
    }
}

/// Agents also allow a variable, such as `${MY_SERVER}/mcp`.
fn looks_like_address(url: &str) -> bool {
    let starts = ["https://", "http://", "wss://", "ws://", "$", "{"];
    starts.iter().any(|start| url.starts_with(start)) && !url.contains(char::is_whitespace)
}

/// The stored entry with the page's changes. Fields the page does not know stay.
fn merge(agent: &McpAgent, old: &Entry, server: &McpServer) -> Result<Entry> {
    let mut entry = old.clone();
    match server.transport {
        Transport::Stdio => merge_command(agent, old, server, &mut entry)?,
        Transport::Http => merge_url(agent, old, server, &mut entry)?,
    }
    merge_values(&mut entry, agent.env_key, &server.env)?;
    merge_values(&mut entry, agent.headers_key, &server.headers)?;
    // Copilot asks for a list of allowed tools. Its own command writes "all".
    if agent.id == "github-copilot" && old.is_empty() {
        entry.insert("tools".to_string(), Value::from(vec!["*"]));
    }
    Ok(entry)
}

fn merge_command(
    agent: &McpAgent,
    old: &Entry,
    server: &McpServer,
    entry: &mut Entry,
) -> Result<()> {
    let (old_command, old_args) = stored_command(old);
    let command = server.command.as_deref().unwrap_or_default();
    let command = unmask_text(command, old_command.as_deref(), "the command")?;
    let args = unmask_args(&server.args, &old_args)?;
    if stored_url(agent, old).is_some() || old.is_empty() {
        for key in agent.url_keys {
            entry.shift_remove(*key);
        }
        set_type(entry, agent.stdio_type);
    }
    let changed = old_command.as_ref() != Some(&command) || old_args != args;
    if !changed {
        return Ok(());
    }
    if agent.id == "opencode" {
        let parts: Vec<String> = std::iter::once(command).chain(args).collect();
        entry.insert("command".to_string(), Value::from(parts));
        return Ok(());
    }
    entry.insert("command".to_string(), Value::from(command));
    if args.is_empty() {
        entry.shift_remove("args");
    } else if old_args != args {
        entry.insert("args".to_string(), Value::from(args));
    }
    Ok(())
}

fn merge_url(agent: &McpAgent, old: &Entry, server: &McpServer, entry: &mut Entry) -> Result<()> {
    let old_url = stored_url(agent, old);
    let url = server.url.as_deref().unwrap_or_default();
    let url = unmask_text(url, old_url, "the web address")?;
    if old_url.is_none() {
        entry.shift_remove("command");
        entry.shift_remove("args");
        set_type(entry, agent.http_type);
    }
    // Keep the name the entry already uses: for Gemini it also says which kind
    // of connection this is.
    let used = agent.url_keys.iter().find(|key| old.contains_key(**key));
    let key = used.unwrap_or(&agent.url_keys[0]);
    entry.insert(key.to_string(), Value::from(url));
    Ok(())
}

fn set_type(entry: &mut Entry, new: Option<&str>) {
    match new {
        Some(new) => {
            entry.insert("type".to_string(), Value::from(new));
        }
        None => {
            entry.shift_remove("type");
        }
    }
}

fn merge_values(entry: &mut Entry, key: &str, new: &BTreeMap<String, String>) -> Result<()> {
    let old = entry.get(key).and_then(Value::as_object).cloned().unwrap_or_default();
    // Walking the old names first keeps their order in the file.
    let kept = old.keys().filter(|name| new.contains_key(*name));
    let added = new.keys().filter(|name| !old.contains_key(*name));
    let mut values = Entry::new();
    for name in kept.chain(added) {
        values.insert(name.clone(), unmask_value(&new[name], old.get(name), name)?);
    }
    if values == old {
        return Ok(());
    }
    if values.is_empty() {
        entry.shift_remove(key);
    } else {
        entry.insert(key.to_string(), Value::Object(values));
    }
    Ok(())
}

fn held_file(app: &App, agent: &McpAgent) -> PathBuf {
    app.data.join("mcp-off").join(format!("{}.json", agent.id))
}

fn read_held(app: &App, agent: &McpAgent) -> Result<Held> {
    let file = held_file(app, agent);
    match read_if_there(&file)? {
        None => Ok(Held::new()),
        Some(bytes) => serde_json::from_slice(&bytes)
            .map_err(|_| Error::invalid(format!("{} could not be read.", file.display()))),
    }
}

/// New files are readable only by this user, like the folder around them.
fn write_held(app: &App, agent: &McpAgent, held: &Held) -> Result<()> {
    files::write_file(&held_file(app, agent), &serde_json::to_vec_pretty(held)?)
}

fn undo_folder(app: &App) -> PathBuf {
    app.data.join("mcp-undo")
}

/// Saves the settings file as it was, in a private place.
fn keep_copy(app: &App, agent: &McpAgent, bytes: &[u8]) -> Result<()> {
    let folder = app.data.join("config-backups").join(agent.id);
    let ending = match agent.format {
        Format::Json => "json",
        Format::Toml => "toml",
    };
    files::write_file(&folder.join(format!("{}.{ending}", time_name())), bytes)?;
    keep_newest(&folder, COPIES_KEPT)
}

/// The time as a file name that sorts correctly. Windows forbids `:` in names.
fn time_name() -> String {
    let now = time::OffsetDateTime::now_utc();
    let (hour, minute, second, nano) = now.to_hms_nano();
    format!("{}T{hour:02}-{minute:02}-{second:02}.{nano:09}Z", now.date())
}

/// Removes our own oldest copies.
fn keep_newest(folder: &Path, count: usize) -> Result<()> {
    let mut copies = Vec::new();
    for path in files::entries(folder)? {
        let changed = fs::metadata(&path).and_then(|data| data.modified());
        copies.push((changed.map_err(|error| Error::io(&path, error))?, path));
    }
    copies.sort();
    let too_many = copies.len().saturating_sub(count);
    for (_, path) in &copies[..too_many] {
        fs::remove_file(path).map_err(|error| Error::io(path, error))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_agent_is_a_known_agent_and_stays_in_the_home_folder() {
        let known = crate::agents::built_in();
        for agent in agents::AGENTS {
            assert!(known.iter().any(|other| other.id == agent.id), "{}", agent.id);
            let files = agent.files.iter().chain(agent.windows_files.into_iter().flatten());
            for file in files {
                assert!(!file.starts_with('/') && !file.contains(".."), "{file}");
            }
        }
    }

    #[test]
    fn notices_a_file_that_changed_after_it_was_read() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        let agent = agents::find("cursor").unwrap();
        let settings = Settings::open(&app, agent).unwrap();
        files::write_file(&agent.file(&app.home), b"{\"theirs\": 1}").unwrap();

        let error = settings.write(&app, &settings.new_path("x"), Some(&Entry::new()));
        assert_eq!(error.unwrap_err().code, Code::Conflict);
        assert_eq!(fs::read(agent.file(&app.home)).unwrap(), b"{\"theirs\": 1}");
    }

    #[test]
    fn keeps_only_the_newest_copies() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        let agent = agents::find("codex").unwrap();
        for number in 0..COPIES_KEPT + 3 {
            keep_copy(&app, agent, number.to_string().as_bytes()).unwrap();
        }
        let copies = files::entries(&app.data.join("config-backups/codex")).unwrap();
        assert_eq!(copies.len(), COPIES_KEPT);
        assert_eq!(fs::read(copies.last().unwrap()).unwrap(), b"22");
    }
}
