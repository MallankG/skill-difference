//! What the logs and the files tell about skills.

use serde::Deserialize;
use serde_json::Value;

use super::{Nothing, answer, done};
use crate::app::App;
use crate::error::Result;
use crate::usage::{self, By};
use crate::{catalog, insights};

pub fn refresh(app: &App, _: Nothing) -> Result<Value> {
    answer(usage::refresh_if_allowed(app)?)
}

pub fn forget(app: &App, _: Nothing) -> Result<Value> {
    usage::forget(app)?;
    done()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Chart {
    days: u32,
    by: By,
}

pub fn chart(app: &App, body: Chart) -> Result<Value> {
    usage::refresh_if_stale(app)?;
    answer(usage::chart(app, body.days, body.by)?)
}

pub fn duplicates(app: &App, _: Nothing) -> Result<Value> {
    answer(insights::duplicates(&catalog::read(app)?.switched_on()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unused {
    days: u32,
}

pub fn unused(app: &App, body: Unused) -> Result<Value> {
    usage::refresh_if_stale(app)?;
    let mut skills = catalog::read(app)?.switched_on();
    // A skill that no agent has cannot be used, so it says nothing.
    skills.retain(|skill| !skill.agents.is_empty());
    answer(insights::unused(app, &skills, body.days)?)
}
