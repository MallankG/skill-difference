//! The files inside one skill.

use std::fs;
use std::path::Path;

use serde::Serialize;

use crate::app::App;
use crate::error::{Error, Result};
use crate::{files, library};

/// Bigger files are not shown on the page.
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct SkillFile {
    /// The path inside the skill, with `/`.
    pub path: String,
    pub bytes: u64,
    pub executable: bool,
}

#[derive(Debug, Serialize)]
pub struct FileText {
    pub text: Option<String>,
    /// Why there is no text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<NoText>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoText {
    Binary,
    TooLarge,
}

/// Every file of a skill, sorted. Does not follow links to folders.
pub fn list(folder: &Path) -> Vec<SkillFile> {
    let mut found = Vec::new();
    let mut waiting = vec![(folder.to_path_buf(), String::new())];
    while let Some((folder, prefix)) = waiting.pop() {
        // A folder we may not read is left out, and the scan reports it.
        for path in files::entries(&folder).unwrap_or_default() {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let name = format!("{prefix}{name}");
            let Ok(info) = fs::metadata(&path) else { continue };
            if info.is_file() {
                let executable = is_executable(&info);
                found.push(SkillFile { path: name, bytes: info.len(), executable });
            } else if info.is_dir() && !files::is_link(&path) {
                waiting.push((path, format!("{name}/")));
            }
        }
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

fn is_executable(info: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        info.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        // Windows decides by the end of the name, not by a permission.
        let _ = info;
        false
    }
}

/// The text of one file in a skill.
pub fn read_file(app: &App, id: &str, relative_path: &str) -> Result<FileText> {
    let folder = super::find(app, id)?.folder;
    let path = library::path_inside(&folder, relative_path)?;
    // Also refuses pipes and devices, which would never stop giving data.
    if !path.is_file() {
        return Err(Error::not_found(format!("{relative_path} is not in this skill.")));
    }
    let size = fs::metadata(&path).map_err(|error| Error::io(&path, error))?.len();
    if size > MAX_BYTES {
        return Ok(FileText { text: None, reason: Some(NoText::TooLarge) });
    }
    let bytes = fs::read(&path).map_err(|error| Error::io(&path, error))?;
    Ok(match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => FileText { text: Some(text), reason: None },
        _ => FileText { text: None, reason: Some(NoText::Binary) },
    })
}
