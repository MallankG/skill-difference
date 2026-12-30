//! Skills on this computer, and the trash.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Id, Ids, IdsAndConfirm, Nothing, answer, done, refuse_none, undo_ids};
use crate::app::App;
use crate::error::Result;
use crate::library::{self, Confirm, Mode, Target};
use crate::organize::{self, LabelChange};
use crate::parked::{self, Kind};
use crate::{agents, catalog, create, system};

pub fn list(app: &App, _: Nothing) -> Result<Value> {
    answer(catalog::list(app)?)
}

pub fn get(app: &App, body: Id) -> Result<Value> {
    answer(catalog::detail(app, &body.id)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadFile {
    id: String,
    path: String,
}

pub fn read_file(app: &App, body: ReadFile) -> Result<Value> {
    answer(catalog::read_file(app, &body.id, &body.path)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Create {
    name: String,
    description: String,
    #[serde(default)]
    targets: Vec<Target>,
}

pub fn create(app: &App, body: Create) -> Result<Value> {
    let slug = create::create(app, &body.name, &body.description, &body.targets)?;
    Ok(json!({ "slug": slug }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edit {
    id: String,
    path: String,
    text: String,
    expected_hash: String,
}

pub fn edit(app: &App, body: Edit) -> Result<Value> {
    let (content_hash, kept_copies) =
        library::edit_file(app, &body.id, &body.path, &body.text, &body.expected_hash)?;
    Ok(json!({ "content_hash": content_hash, "kept_copies": kept_copies }))
}

pub fn remove_broken_links(app: &App, _: Nothing) -> Result<Value> {
    let parked = library::remove_broken_links(app)?;
    Ok(json!({ "undo_id": parked.id, "count": parked.items.len() }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deploy {
    ids: Vec<String>,
    targets: Vec<Target>,
    #[serde(default)]
    mode: Option<Mode>,
}

pub fn deploy(app: &App, body: Deploy) -> Result<Value> {
    refuse_none(&body.ids, "skill")?;
    refuse_none(&body.targets, "agent")?;
    // Library skills first: when one of them cannot be added, nothing changed.
    let (in_library, on_disk): (Vec<String>, Vec<String>) =
        body.ids.into_iter().partition(|id| id.starts_with("lib:"));
    let slugs = super::slugs_of(&in_library)?;
    library::plan_deploy(app, &slugs, &body.targets, body.mode)?;
    let mut all = adopt_all(app, &on_disk)?;
    all.extend(slugs);
    library::deploy(app, &all, &body.targets, body.mode)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undeploy {
    ids: Vec<String>,
    targets: Vec<Target>,
    #[serde(default)]
    confirm: Confirm,
}

pub fn undeploy(app: &App, body: Undeploy) -> Result<Value> {
    undo_ids(library::take_out(app, &body.ids, &body.targets, body.confirm)?)
}

pub fn delete(app: &App, body: IdsAndConfirm) -> Result<Value> {
    let parked = library::delete(app, &body.ids, body.confirm)?;
    Ok(json!({ "undo_id": parked.id }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwitchOff {
    id: String,
    #[serde(default)]
    confirm: Confirm,
}

pub fn switch_off(app: &App, body: SwitchOff) -> Result<Value> {
    let parked = library::switch_off(app, &body.id, body.confirm)?;
    Ok(json!({ "undo_id": parked.id }))
}

pub fn switch_on(app: &App, body: Id) -> Result<Value> {
    library::switch_on(app, &body.id)?;
    done()
}

pub fn adopt(app: &App, body: Ids) -> Result<Value> {
    refuse_none(&body.ids, "skill")?;
    Ok(json!({ "slugs": adopt_all(app, &body.ids)? }))
}

/// Moves skills into the library, unless they are there already.
fn adopt_all(app: &App, ids: &[String]) -> Result<Vec<String>> {
    let mut slugs = Vec::new();
    for id in ids {
        let skill = library::locate(app, id)?;
        slugs.push(match skill.slug {
            Some(slug) => slug,
            None => library::adopt(app, &skill.path)?.slug,
        });
    }
    Ok(slugs)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    id: String,
    folder: String,
}

pub fn export(app: &App, body: Export) -> Result<Value> {
    let folder = agents::expand(&app.home, body.folder.trim());
    Ok(json!({ "path": library::export(app, &body.id, &folder)? }))
}

/// Takes an id and never a path, so only the folder of a skill can be opened.
pub fn reveal(app: &App, body: Id) -> Result<Value> {
    system::open_folder(&catalog::find(app, &body.id)?.folder)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetLabel {
    ids: Vec<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    starred: Option<bool>,
    #[serde(default)]
    add_tags: Vec<String>,
    #[serde(default)]
    remove_tags: Vec<String>,
}

pub fn label(app: &App, body: SetLabel) -> Result<Value> {
    let SetLabel { ids, note, starred, add_tags, remove_tags } = body;
    organize::label(app, &ids, &LabelChange { note, starred, add_tags, remove_tags })?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestoreVersion {
    id: String,
    version_id: String,
}

pub fn restore_version(app: &App, body: RestoreVersion) -> Result<Value> {
    let replaced = library::restore_version(app, &body.id, &body.version_id)?;
    Ok(json!({ "kept_copies": replaced.kept_copies }))
}

pub fn trash(app: &App, _: Nothing) -> Result<Value> {
    let mut items = answer(parked::list(app, Kind::Trash)?)?;
    for item in items.as_array_mut().into_iter().flatten() {
        // Only for us: the rows to put back.
        item.as_object_mut().map(|item| item.remove("extra"));
    }
    Ok(items)
}

pub fn restore(app: &App, body: Id) -> Result<Value> {
    let parked = parked::get(app, &body.id)?;
    if parked.kind == Kind::Off {
        library::switch_on(app, &body.id)?;
    } else if library::skill_ids(&parked).is_empty() {
        // Not a whole skill, such as a project's copy that was replaced.
        let _lock = app.write_lock()?;
        parked::restore(app, &body.id)?;
        app.record("undo", &parked.label)?;
    } else {
        library::undo(app, &body.id)?;
    }
    done()
}

pub fn delete_forever(app: &App, body: Id) -> Result<Value> {
    let _lock = app.write_lock()?;
    parked::delete_forever(app, &body.id)?;
    done()
}
