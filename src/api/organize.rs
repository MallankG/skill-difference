//! Tags, presets, projects and agents.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{AddTo, Id, Ids, Nothing, answer, done, undo_ids};
use crate::agents::{self, AgentChange};
use crate::app::App;
use crate::error::Result;
use crate::finder;
use crate::library::{Confirm, Target};
use crate::organize::{self, presets, presets::PresetDraft};
use crate::projects::{self, Kind};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RenameTag {
    tag: String,
    to: String,
}

pub fn rename_tag(app: &App, body: RenameTag) -> Result<Value> {
    organize::rename_tag(app, &body.tag, &body.to)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tag {
    tag: String,
}

pub fn delete_tag(app: &App, body: Tag) -> Result<Value> {
    organize::delete_tag(app, &body.tag)?;
    done()
}

pub fn presets(app: &App, _: Nothing) -> Result<Value> {
    answer(presets::list(app)?)
}

pub fn save_preset(app: &App, body: PresetDraft) -> Result<Value> {
    Ok(json!({ "id": presets::save(app, &body)? }))
}

pub fn delete_preset(app: &App, body: Id) -> Result<Value> {
    presets::delete(app, &body.id)?;
    done()
}

pub fn order_presets(app: &App, body: Ids) -> Result<Value> {
    presets::order(app, &body.ids)?;
    done()
}

pub fn add_preset(app: &App, body: AddTo) -> Result<Value> {
    presets::add_to(app, &body.id, &body.targets, body.mode)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveFrom {
    id: String,
    targets: Vec<Target>,
    #[serde(default)]
    confirm: Confirm,
}

pub fn remove_preset(app: &App, body: RemoveFrom) -> Result<Value> {
    undo_ids(presets::remove_from(app, &body.id, &body.targets, body.confirm)?)
}

pub fn projects(app: &App, _: Nothing) -> Result<Value> {
    answer(projects::list(app)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddProject {
    path: String,
    #[serde(default)]
    kind: Kind,
    #[serde(default)]
    name: Option<String>,
}

pub fn add_project(app: &App, body: AddProject) -> Result<Value> {
    let id = projects::add(app, Path::new(body.path.trim()), body.kind, body.name.as_deref())?;
    Ok(json!({ "id": id }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Folder {
    folder: String,
}

pub fn find_projects(app: &App, body: Folder) -> Result<Value> {
    Ok(json!({ "paths": projects::find(app, Path::new(body.folder.trim()))? }))
}

pub fn project_ideas(app: &App, body: Id) -> Result<Value> {
    answer(finder::ideas(app, &body.id)?)
}

pub fn remove_project(app: &App, body: Id) -> Result<Value> {
    projects::remove(app, &body.id)?;
    done()
}

pub fn order_projects(app: &App, body: Ids) -> Result<Value> {
    projects::order(app, &body.ids)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sync {
    id: String,
    path: String,
    #[serde(default)]
    confirm: Confirm,
}

pub fn pull(app: &App, body: Sync) -> Result<Value> {
    projects::pull(app, &body.id, Path::new(&body.path), body.confirm)?;
    done()
}

pub fn push(app: &App, body: Sync) -> Result<Value> {
    projects::push(app, &body.id, Path::new(&body.path), body.confirm)?;
    done()
}

pub fn agents(app: &App, _: Nothing) -> Result<Value> {
    let mut rows = agents::rows(app)?;
    for row in &mut rows {
        // `.claude/skills` alone does not say where it is.
        let folders = [Some(&mut row.skills_dir), row.default_skills_dir.as_mut()];
        for folder in folders.into_iter().flatten().chain(&mut row.also_reads) {
            if !folder.starts_with('~') && !Path::new(folder.as_str()).has_root() {
                *folder = format!("~/{folder}");
            }
        }
    }
    answer(rows)
}

pub fn save_agent(app: &App, body: AgentChange) -> Result<Value> {
    agents::save(app, body)?;
    done()
}

pub fn delete_agent(app: &App, body: Id) -> Result<Value> {
    agents::delete(app, &body.id)?;
    done()
}

pub fn order_agents(app: &App, body: Ids) -> Result<Value> {
    agents::order(app, &body.ids)?;
    done()
}
