//! A skill that teaches AI agents to use this program's command line.

use std::fs;

use crate::app::App;
use crate::error::{Error, Result};
use crate::files;
use crate::library::{self, Source, SourceKind, Target};

/// `include_str!` copies the text into the program while it compiles.
const TEXT: &str = include_str!("../assets/manage-skills/SKILL.md");
const SLUG: &str = "manage-skills";

/// Puts our skill in the library, or brings it up to date, and adds it to the
/// targets. Returns its name in the library.
pub fn install(app: &App, targets: &[Target]) -> Result<String> {
    if targets.is_empty() {
        return Err(Error::invalid("Choose at least one agent."));
    }
    let temporary = tempfile::Builder::new()
        .prefix("agent-skill-")
        .tempdir_in(&app.data)
        .map_err(|error| Error::io(&app.data, error))?;
    let folder = temporary.path().join(SLUG);
    files::write_file(&folder.join("SKILL.md"), TEXT.as_bytes())?;

    let source = Source {
        kind: SourceKind::Local,
        url: None,
        reference: None,
        subpath: None,
        revision: None,
    };
    match library::list(app)?.into_iter().find(|skill| skill.slug == SLUG) {
        None => drop(library::install(app, &folder, Some(SLUG), source)?),
        Some(skill) => {
            let text = fs::read_to_string(skill.path.join("SKILL.md")).unwrap_or_default();
            if !text.contains("skill-difference") {
                return Err(Error::conflict(format!(
                    "The library already has another skill called {SLUG}."
                )));
            }
            // An older text of ours becomes a version, so nothing is lost.
            if text != TEXT {
                library::replace(app, SLUG, &folder, source, "update")?;
            }
        }
    }
    library::deploy(app, &[SLUG.to_string()], targets, None)?;
    Ok(SLUG.to_string())
}
