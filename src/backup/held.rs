//! Holds back skills with something like a password inside.
//!
//! What was pushed once stays in the history of a repository, so this happens
//! before the push and not after it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::Skipped;
use crate::app::App;
use crate::error::Result;
use crate::secrets;

const ALLOWED: &str = "backup_allowed_secrets";

/// What the person said is fine: for each skill, the file and the kind of
/// secret. The secrets themselves are not stored, not even as a fingerprint.
#[derive(Default)]
pub struct Allowed(BTreeMap<String, BTreeSet<String>>);

impl Allowed {
    pub fn read(app: &App) -> Result<Self> {
        let text = app.setting(ALLOWED)?.unwrap_or_default();
        Ok(Self(serde_json::from_str(&text).unwrap_or_default()))
    }

    pub fn save(&self, app: &App) -> Result<()> {
        app.set_setting(ALLOWED, Some(&serde_json::to_string(&self.0)?))
    }

    pub fn add(&mut self, slug: &str, folder: &Path) {
        let kinds = secrets::check(folder).iter().map(kind).collect();
        self.0.insert(slug.to_string(), kinds);
    }

    /// Why the skill must wait, or `None` when it can go.
    pub fn hold(&self, slug: &str, folder: &Path) -> Option<Skipped> {
        let known = self.0.get(slug);
        let new = secrets::check(folder)
            .into_iter()
            .find(|found| known.is_none_or(|known| !known.contains(&kind(found))))?;
        let reason = format!("Something looks like a password or key: {}", secrets::place(&new));
        Some(Skipped { slug: slug.to_string(), reason, secret: true })
    }
}

/// Without the line, because lines move when a file is edited.
fn kind(found: &crate::safety::Finding) -> String {
    format!("{}: {}", found.file, found.title)
}
