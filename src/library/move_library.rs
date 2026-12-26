//! Moving the library folder, for example into a synced folder.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::places::{self, real_folder, real_place};
use super::unfinished::{self, Work};
use super::{note, rows};
use crate::app::App;
use crate::error::{Error, Result};
use crate::{agents, files, parked, scan};

/// A link that leads to a library skill.
#[derive(Clone, Serialize, Deserialize)]
pub struct LibraryLink {
    path: PathBuf,
    slug: String,
}

/// Moves the library to `new_path`, which must be empty or not exist yet. Every
/// link is made again so that it leads to the new place.
pub fn move_library(app: &App, new_path: &Path) -> Result<()> {
    let _lock = unfinished::begin(app)?;
    let old = app.library()?;
    let new = check_new_place(app, &old, new_path)?;
    fs::create_dir_all(&old).map_err(|error| Error::io(&old, error))?;
    let links = library_links(app)?;

    let work = Work::MoveLibrary { old: old.clone(), new: new.clone(), links: links.clone() };
    unfinished::write_down(app, &work)?;

    let had_empty_folder = files::occupied(&new);
    if had_empty_folder {
        fs::remove_dir(&new).map_err(|error| Error::io(&new, error))?;
    }
    let moved = files::move_path(&old, &new).and_then(|()| lead_to(app, &links, &old, &new));
    if let Err(error) = moved {
        if !files::occupied(&old) {
            files::move_path(&new, &old)?;
        }
        lead_to(app, &links, &new, &old)?;
        if had_empty_folder {
            let _ = fs::create_dir(&new);
        }
        unfinished::finished(app)?;
        return Err(error);
    }
    unfinished::finished(app)?;
    note(app, "move_library", "");
    Ok(())
}

fn check_new_place(app: &App, old: &Path, new: &Path) -> Result<PathBuf> {
    if !new.is_absolute() {
        return Err(Error::invalid("Choose a full path, starting from the top folder."));
    }
    if files::is_link(new) {
        return Err(Error::invalid(format!("{} is a link. Choose a real folder.", new.display())));
    }
    let new = real_place(new);
    let real_old = real_folder(old);
    if new == real_old {
        return Err(Error::invalid("The library is in this folder already."));
    }
    if new.starts_with(&real_old) || real_old.starts_with(&new) {
        return Err(Error::conflict("The new folder and the present library overlap."));
    }
    if new.starts_with(&app.data) && new != app.data.join("library") {
        return Err(Error::invalid("This folder is used for other data. Choose another one."));
    }
    for reader in places::readers(app)? {
        if new.starts_with(&reader.root) || reader.root.starts_with(&new) {
            let message = format!("{} reads skills there. Choose another folder.", reader.name);
            return Err(Error::invalid(message));
        }
    }
    if files::occupied(&new) {
        let is_empty = fs::read_dir(&new).map_err(|error| Error::io(&new, error))?.next().is_none();
        if !is_empty {
            return Err(Error::conflict("The new folder is not empty.")
                .with_details([new.display().to_string()]));
        }
    }
    Ok(new)
}

/// Every link to a library skill, also ones the person made.
fn library_links(app: &App) -> Result<Vec<LibraryLink>> {
    let mut links = Vec::new();
    let library = app.library()?;
    for row in rows::deployments(app)? {
        if places::leads_to(&row.path, &library.join(&row.slug)) {
            links.push(LibraryLink { path: row.path, slug: row.slug });
        }
    }
    let library = real_folder(&library);
    for skill in scan::scan(&app.home, &agents::active(app)?).skills {
        let Ok(inside) = skill.path.strip_prefix(&library) else { continue };
        let slug = inside.to_string_lossy().into_owned();
        for location in skill.locations {
            if files::is_link(&location.path) {
                links.push(LibraryLink { path: location.path, slug: slug.clone() });
            }
        }
    }
    Ok(links)
}

/// Makes everything lead to the library at `new`. Doing it twice is harmless,
/// so it can also finish an interrupted move.
fn lead_to(app: &App, links: &[LibraryLink], old: &Path, new: &Path) -> Result<()> {
    for link in links {
        let target = new.join(&link.slug);
        if files::link_target(&link.path).is_ok_and(|found| found == target) {
            continue;
        }
        if files::is_link(&link.path) {
            files::remove_link(&link.path)?;
        }
        if !files::occupied(&link.path) {
            files::link_folder(&target, &link.path)?;
        }
    }
    parked::library_moved(app, old, new)?;
    app.set_setting("library_path", Some(&new.to_string_lossy()))
}

/// After a crash: finishes the move when the files arrived, or else makes
/// everything lead to the old place again.
pub fn recover(app: &App, old: &Path, new: &Path, links: &[LibraryLink]) -> Result<()> {
    if files::occupied(new) && !files::occupied(old) {
        lead_to(app, links, old, new)
    } else {
        lead_to(app, links, new, old)
    }
}
