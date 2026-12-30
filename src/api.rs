//! Every action by name, with JSON in and out. `docs/ARCHITECTURE.md` lists
//! them. The page and the command line both use this.

mod insights;
mod install;
mod organize;
mod settings;
mod skills;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::app::App;
use crate::error::{Error, Result};
use crate::library::{Confirm, Mode, Target};
use crate::parked::Parked;

/// Runs one action. `read(body)?` turns the JSON into whatever the function on
/// the same line takes, and refuses fields it does not know.
pub fn call(app: &App, name: &str, body: Value) -> Result<Value> {
    match name {
        "skills.list" => skills::list(app, read(body)?),
        "skills.get" => skills::get(app, read(body)?),
        "skills.read_file" => skills::read_file(app, read(body)?),
        "skills.create" => skills::create(app, read(body)?),
        "skills.edit" => skills::edit(app, read(body)?),
        "skills.deploy" => skills::deploy(app, read(body)?),
        "skills.undeploy" => skills::undeploy(app, read(body)?),
        "skills.delete" => skills::delete(app, read(body)?),
        "skills.remove_broken_links" => skills::remove_broken_links(app, read(body)?),
        "skills.switch_off" => skills::switch_off(app, read(body)?),
        "skills.switch_on" => skills::switch_on(app, read(body)?),
        "skills.adopt" => skills::adopt(app, read(body)?),
        "skills.export" => skills::export(app, read(body)?),
        "skills.reveal" => skills::reveal(app, read(body)?),
        "skills.label" => skills::label(app, read(body)?),
        "skills.restore_version" => skills::restore_version(app, read(body)?),
        "tags.rename" => organize::rename_tag(app, read(body)?),
        "tags.delete" => organize::delete_tag(app, read(body)?),
        "trash.list" => skills::trash(app, read(body)?),
        "trash.restore" => skills::restore(app, read(body)?),
        "trash.delete_forever" => skills::delete_forever(app, read(body)?),

        "install.preview" => install::preview(app, read(body)?),
        "install.confirm" => install::confirm(app, read(body)?),
        "install.cancel" => install::cancel(app, read(body)?),
        "market.search" => install::search(app, read(body)?),
        "market.board" => install::board(app, read(body)?),
        "market.trends" => install::trends(app, read(body)?),
        "market.use_case" => install::use_case(app, read(body)?),
        "market.find" => install::find(app, read(body)?),
        "updates.check" => install::check_updates(app, read(body)?),
        "updates.preview" => install::preview_update(app, read(body)?),
        "updates.apply" => install::apply_updates(app, read(body)?),
        "updates.set_source" => install::set_source(app, read(body)?),
        "repos.list" => install::repos(app, read(body)?),
        "repos.dismiss" => install::dismiss(app, read(body)?),
        "agent_skill.install" => install::agent_skill(app, read(body)?),

        "usage.refresh" => insights::refresh(app, read(body)?),
        "usage.forget" => insights::forget(app, read(body)?),
        "usage.chart" => insights::chart(app, read(body)?),
        "insights.duplicates" => insights::duplicates(app, read(body)?),
        "insights.unused" => insights::unused(app, read(body)?),

        "presets.list" => organize::presets(app, read(body)?),
        "presets.save" => organize::save_preset(app, read(body)?),
        "presets.delete" => organize::delete_preset(app, read(body)?),
        "presets.order" => organize::order_presets(app, read(body)?),
        "presets.add_to" => organize::add_preset(app, read(body)?),
        "presets.remove_from" => organize::remove_preset(app, read(body)?),
        "projects.list" => organize::projects(app, read(body)?),
        "projects.add" => organize::add_project(app, read(body)?),
        "projects.find" => organize::find_projects(app, read(body)?),
        "projects.ideas" => organize::project_ideas(app, read(body)?),
        "projects.remove" => organize::remove_project(app, read(body)?),
        "projects.order" => organize::order_projects(app, read(body)?),
        "projects.pull" => organize::pull(app, read(body)?),
        "projects.push" => organize::push(app, read(body)?),
        "agents.list" => organize::agents(app, read(body)?),
        "agents.save" => organize::save_agent(app, read(body)?),
        "agents.delete" => organize::delete_agent(app, read(body)?),
        "agents.order" => organize::order_agents(app, read(body)?),

        "mcp.list" => settings::mcp(app, read(body)?),
        "mcp.save" => settings::save_mcp(app, read(body)?),
        "mcp.remove" => settings::remove_mcp(app, read(body)?),
        "mcp.undo" => settings::undo_mcp(app, read(body)?),
        "mcp.switch" => settings::switch_mcp(app, read(body)?),
        "backup.status" => settings::backup_status(app, read(body)?),
        "backup.connect" => settings::connect_backup(app, read(body)?),
        "backup.disconnect" => settings::disconnect_backup(app, read(body)?),
        "backup.run" => settings::run_backup(app, read(body)?),
        "backup.allow" => settings::allow_backup(app, read(body)?),
        "backup.resolve" => settings::resolve_backup(app, read(body)?),
        "backup.history" => settings::backup_history(app, read(body)?),
        "backup.restore" => settings::restore_backup(app, read(body)?),
        "settings.get" => settings::get(app, read(body)?),
        "settings.save" => settings::save(app, read(body)?),
        "service.status" => settings::service(app, read(body)?),
        "service.set" => settings::set_service(app, read(body)?),
        "activity.list" => settings::activity(app, read(body)?),
        "app.info" => settings::info(app, read(body)?),
        _ => Err(Error::not_found(format!("There is no action called {name}."))),
    }
}

// Requests that several actions share.

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ids {
    ids: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct IdsAndConfirm {
    ids: Vec<String>,
    #[serde(default)]
    confirm: Confirm,
}

/// Something with an id that is added to agents.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AddTo {
    id: String,
    targets: Vec<Target>,
    #[serde(default)]
    mode: Option<Mode>,
}

fn read<T: DeserializeOwned>(body: Value) -> Result<T> {
    serde_json::from_value(body)
        .map_err(|error| Error::invalid(format!("The request is not right: {error}")))
}

fn answer(value: impl Serialize) -> Result<Value> {
    Ok(serde_json::to_value(value)?)
}

/// The answer of actions that have nothing to tell.
fn done() -> Result<Value> {
    Ok(json!({}))
}

fn undo_ids(parked: Vec<Parked>) -> Result<Value> {
    let ids: Vec<String> = parked.into_iter().map(|parked| parked.id).collect();
    Ok(json!({ "undo_ids": ids }))
}

/// The library name in an id such as `lib:pdf`.
fn slug_of(id: &str) -> Result<String> {
    id.strip_prefix("lib:").map(str::to_string).ok_or_else(|| {
        Error::invalid("This skill is not in the library yet. Move it to the library first.")
    })
}

fn slugs_of(ids: &[String]) -> Result<Vec<String>> {
    ids.iter().map(|id| slug_of(id)).collect()
}

fn refuse_none<T>(list: &[T], what: &str) -> Result<()> {
    if list.is_empty() {
        return Err(Error::invalid(format!("Choose at least one {what}.")));
    }
    Ok(())
}
