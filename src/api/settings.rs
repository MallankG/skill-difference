//! MCP servers, backup, settings and the program itself.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Id, Nothing, answer, done};
use crate::app::App;
use crate::backup::{self, Keep};
use crate::error::Result;
use crate::mcp::{self, McpServer};
use crate::settings::Change;
use crate::{agents, release, service, settings};

const DEFAULT_ACTIVITY: u32 = 100;
const MAX_ACTIVITY: u32 = 100_000;

pub fn mcp(app: &App, _: Nothing) -> Result<Value> {
    let installed: Vec<String> = agents::rows(app)?
        .into_iter()
        .filter(|agent| agent.installed && agent.enabled)
        .map(|agent| agent.id)
        .collect();
    let mut agents = mcp::list(app)?;
    // Settings that are there are shown, whatever happened to the agent.
    agents.retain(|agent| installed.contains(&agent.agent_id) || agent.file.exists());
    answer(agents)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveServer {
    agent_id: String,
    name: String,
    server: McpServer,
}

pub fn save_mcp(app: &App, body: SaveServer) -> Result<Value> {
    mcp::save(app, &body.agent_id, &body.name, &body.server)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Server {
    agent_id: String,
    name: String,
}

pub fn remove_mcp(app: &App, body: Server) -> Result<Value> {
    Ok(json!({ "undo_id": mcp::remove(app, &body.agent_id, &body.name)? }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undo {
    undo_id: String,
}

pub fn undo_mcp(app: &App, body: Undo) -> Result<Value> {
    mcp::undo(app, &body.undo_id)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwitchServer {
    agent_id: String,
    name: String,
    on: bool,
}

pub fn switch_mcp(app: &App, body: SwitchServer) -> Result<Value> {
    mcp::switch(app, &body.agent_id, &body.name, body.on)?;
    done()
}

pub fn backup_status(app: &App, _: Nothing) -> Result<Value> {
    answer(backup::status(app)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connect {
    url: String,
    #[serde(default)]
    branch: Option<String>,
    #[serde(default)]
    allow_public: bool,
}

pub fn connect_backup(app: &App, body: Connect) -> Result<Value> {
    backup::connect(app, &body.url, body.branch.as_deref(), body.allow_public)?;
    done()
}

pub fn disconnect_backup(app: &App, _: Nothing) -> Result<Value> {
    backup::disconnect(app)?;
    done()
}

pub fn run_backup(app: &App, _: Nothing) -> Result<Value> {
    answer(backup::run(app)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolve {
    slug: String,
    keep: Keep,
}

pub fn resolve_backup(app: &App, body: Resolve) -> Result<Value> {
    backup::resolve(app, &body.slug, body.keep)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allow {
    slug: String,
}

pub fn allow_backup(app: &App, body: Allow) -> Result<Value> {
    backup::allow(app, &body.slug)?;
    done()
}

pub fn backup_history(app: &App, _: Nothing) -> Result<Value> {
    answer(backup::history(app)?)
}

pub fn restore_backup(app: &App, body: Id) -> Result<Value> {
    backup::restore(app, &body.id)?;
    done()
}

pub fn get(app: &App, _: Nothing) -> Result<Value> {
    answer(settings::get(app)?)
}

pub fn save(app: &App, body: Change) -> Result<Value> {
    answer(settings::save(app, body)?)
}

pub fn service(app: &App, _: Nothing) -> Result<Value> {
    answer(service::status(app)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetService {
    on: bool,
}

pub fn set_service(app: &App, body: SetService) -> Result<Value> {
    answer(service::set(app, body.on)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    #[serde(default)]
    limit: Option<u32>,
}

pub fn activity(app: &App, body: Limit) -> Result<Value> {
    answer(app.activity(body.limit.unwrap_or(DEFAULT_ACTIVITY).min(MAX_ACTIVITY))?)
}

pub fn info(app: &App, _: Nothing) -> Result<Value> {
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "data_folder": app.data,
        "platform": std::env::consts::OS,
        // Only what an earlier check found. The page must not wait for GitHub.
        "latest_version": release::newer(app)?,
    }))
}
