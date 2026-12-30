//! Getting skills and keeping them new.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Id, IdsAndConfirm, Nothing, answer, done, refuse_none, slug_of, slugs_of};
use crate::app::App;
use crate::error::Result;
use crate::library::{self, Mode, Source, Target};
use crate::sources::{self, Choice};
use crate::{agent_skill, discover, finder, market, service, updates};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct From {
    from: String,
}

pub fn preview(app: &App, body: From) -> Result<Value> {
    answer(sources::preview(app, &body.from)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Install {
    preview_id: String,
    choices: Vec<Choice>,
    targets: Vec<Target>,
    #[serde(default)]
    mode: Option<Mode>,
}

pub fn confirm(app: &App, body: Install) -> Result<Value> {
    let Install { preview_id, choices, targets, mode } = body;
    // Installing without agents is fine: the skills wait in the library.
    let installed = sources::confirm_and(app, &preview_id, &choices, |skills| {
        let slugs: Vec<String> = skills.iter().map(|skill| skill.slug.clone()).collect();
        library::deploy(app, &slugs, &targets, mode)
    })?;
    let slugs: Vec<String> = installed.into_iter().map(|skill| skill.slug).collect();
    Ok(json!({ "slugs": slugs }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviewId {
    preview_id: String,
}

pub fn cancel(app: &App, body: PreviewId) -> Result<Value> {
    sources::cancel(app, &body.preview_id)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    query: String,
}

pub fn search(app: &App, body: Search) -> Result<Value> {
    answer(market::search(app, &body.query)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    need: String,
}

pub fn find(app: &App, body: Need) -> Result<Value> {
    answer(finder::find(app, &body.need)?)
}

pub fn trends(app: &App, _: Nothing) -> Result<Value> {
    answer(discover::trends(app)?)
}

pub fn use_case(app: &App, body: Id) -> Result<Value> {
    answer(discover::use_case(app, &body.id)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    board: String,
}

pub fn board(app: &App, body: Board) -> Result<Value> {
    answer(market::board(app, &body.board)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    #[serde(default)]
    ids: Option<Vec<String>>,
}

pub fn check_updates(app: &App, body: Check) -> Result<Value> {
    let slugs = body.ids.as_deref().map(slugs_of).transpose()?;
    let checked = updates::check(app, slugs.as_deref())?;
    if slugs.is_none() {
        // The background job does not need to do the same again.
        service::mark_checked(app)?;
    }
    answer(checked)
}

pub fn preview_update(app: &App, body: Id) -> Result<Value> {
    answer(updates::preview(app, &slug_of(&body.id)?)?)
}

pub fn apply_updates(app: &App, body: IdsAndConfirm) -> Result<Value> {
    refuse_none(&body.ids, "skill")?;
    answer(updates::apply(app, &slugs_of(&body.ids)?, body.confirm)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetSource {
    id: String,
    source: Option<Source>,
}

pub fn set_source(app: &App, body: SetSource) -> Result<Value> {
    updates::set_source(app, &slug_of(&body.id)?, body.source)?;
    done()
}

pub fn repos(app: &App, _: Nothing) -> Result<Value> {
    answer(sources::repos(app)?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dismiss {
    url: String,
    subpath: String,
}

pub fn dismiss(app: &App, body: Dismiss) -> Result<Value> {
    sources::dismiss(app, &body.url, &body.subpath)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Targets {
    targets: Vec<Target>,
}

pub fn agent_skill(app: &App, body: Targets) -> Result<Value> {
    Ok(json!({ "slug": agent_skill::install(app, &body.targets)? }))
}
