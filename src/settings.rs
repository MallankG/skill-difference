//! The person's settings. All of them have a value from the start.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::error::{Error, Result};
use crate::library::Mode;
use crate::{agents, backup, library, usage};

const THEMES: [&str; 3] = ["system", "light", "dark"];
const TEXT_SIZES: [&str; 4] = ["small", "medium", "large", "extra_large"];
const LANGUAGES: [&str; 6] = ["system", "en", "es", "ko", "zh", "zh-TW"];
const DEFAULT_HOURS: u32 = 24;
/// Once a year. Anything longer is the same as never.
const MAX_HOURS: u32 = 24 * 365;
const MAX_DEVICE: usize = 60;

#[derive(Debug, Clone, Serialize)]
pub struct Settings {
    pub theme: String,
    pub text_size: String,
    pub language: String,
    /// How skills are added to agents, unless the person says otherwise.
    pub mode: Mode,
    pub library_path: PathBuf,
    pub proxy: Option<String>,
    /// 0 means never.
    pub check_every_hours: u32,
    pub auto_update: bool,
    pub auto_backup: bool,
    /// Whether the logs of agents may be read to count uses. `null` until the
    /// person answers.
    pub read_logs: Option<bool>,
    /// This computer's name in the backup history.
    pub device: String,
}

/// Settings to change. A missing field stays as it is.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Change {
    theme: Option<String>,
    text_size: Option<String>,
    language: Option<String>,
    mode: Option<Mode>,
    library_path: Option<String>,
    /// `null` or an empty text means no proxy.
    #[serde(deserialize_with = "agents::present")]
    proxy: Option<Option<String>>,
    check_every_hours: Option<u32>,
    auto_update: Option<bool>,
    auto_backup: Option<bool>,
    read_logs: Option<bool>,
    /// An empty text brings the first name back.
    device: Option<String>,
}

pub fn get(app: &App) -> Result<Settings> {
    let text = |key: &str, first: &str| -> Result<String> {
        Ok(app.setting(key)?.unwrap_or_else(|| first.to_string()))
    };
    let is_on = |key: &str| -> Result<bool> { Ok(app.setting(key)?.as_deref() == Some("true")) };
    Ok(Settings {
        theme: text("theme", "system")?,
        text_size: text("text_size", "medium")?,
        language: text("language", "system")?,
        mode: if text("mode", "link")? == "copy" { Mode::Copy } else { Mode::Link },
        library_path: app.library()?,
        proxy: app.setting("proxy")?.filter(|proxy| !proxy.is_empty()),
        check_every_hours: hours(app)?,
        auto_update: is_on("auto_update")?,
        auto_backup: is_on("auto_backup")?,
        read_logs: usage::permission(app)?,
        device: backup::device(app)?,
    })
}

/// How often to look for updates. 0 means never.
pub fn hours(app: &App) -> Result<u32> {
    let saved = app.setting("check_every_hours")?;
    Ok(saved.and_then(|hours| hours.parse().ok()).unwrap_or(DEFAULT_HOURS))
}

/// Checks every new value first. Then saves all of them.
pub fn save(app: &App, change: Change) -> Result<Settings> {
    let mut new: Vec<(&str, Option<String>)> = Vec::new();
    if let Some(theme) = change.theme {
        new.push(("theme", Some(one_of("theme", theme, &THEMES)?)));
    }
    if let Some(size) = change.text_size {
        new.push(("text_size", Some(one_of("text size", size, &TEXT_SIZES)?)));
    }
    if let Some(language) = change.language {
        new.push(("language", Some(one_of("language", language, &LANGUAGES)?)));
    }
    if let Some(mode) = change.mode {
        let mode = if mode == Mode::Copy { "copy" } else { "link" };
        new.push(("mode", Some(mode.to_string())));
    }
    if let Some(proxy) = change.proxy {
        new.push(("proxy", clean_proxy(proxy)?));
    }
    if let Some(hours) = change.check_every_hours {
        if hours > MAX_HOURS {
            return Err(Error::invalid("Check at least once a year, or choose 0 for never."));
        }
        new.push(("check_every_hours", Some(hours.to_string())));
    }
    if let Some(on) = change.auto_update {
        new.push(("auto_update", Some(on.to_string())));
    }
    if let Some(on) = change.auto_backup {
        new.push(("auto_backup", Some(on.to_string())));
    }
    if let Some(device) = change.device {
        new.push(("device", clean_device(&device)?));
    }

    // The library comes before the others, because moving files can fail.
    if let Some(path) = change.library_path {
        let path = agents::expand(&app.home, path.trim());
        if path != app.library()? {
            library::move_library(app, &path)?;
        }
    }
    for (key, value) in new {
        app.set_setting(key, value.as_deref())?;
    }
    if let Some(yes) = change.read_logs {
        usage::allow(app, yes)?;
    }
    get(app)
}

fn one_of(what: &str, value: String, allowed: &[&str]) -> Result<String> {
    if allowed.contains(&value.as_str()) {
        return Ok(value);
    }
    Err(Error::invalid(format!("Choose a {what} from this list: {}.", allowed.join(", "))))
}

fn clean_proxy(proxy: Option<String>) -> Result<Option<String>> {
    let proxy = proxy.map(|proxy| proxy.trim().to_string()).filter(|proxy| !proxy.is_empty());
    if let Some(proxy) = &proxy
        && ureq::Proxy::new(proxy).is_err()
    {
        // The address is not repeated: it can hold a password.
        return Err(Error::invalid("Write the proxy like this: http://proxy.example:8080."));
    }
    Ok(proxy)
}

fn clean_device(device: &str) -> Result<Option<String>> {
    let device = device.trim();
    if device.chars().count() > MAX_DEVICE || device.chars().any(char::is_control) {
        return Err(Error::invalid(format!("Use a name with at most {MAX_DEVICE} characters.")));
    }
    Ok(Some(device.to_string()).filter(|device| !device.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(json: serde_json::Value) -> Change {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn a_wrong_value_changes_nothing() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        for wrong in [
            serde_json::json!({"auto_update": true, "theme": "pink"}),
            serde_json::json!({"auto_update": true, "check_every_hours": 9000}),
            serde_json::json!({"auto_update": true, "proxy": "http://"}),
            serde_json::json!({"auto_update": true, "library_path": "relative/../.."}),
        ] {
            assert!(save(&app, change(wrong.clone())).is_err(), "{wrong}");
            assert!(!get(&app).unwrap().auto_update, "{wrong}");
        }
        assert!(serde_json::from_value::<Change>(serde_json::json!({"thme": "dark"})).is_err());
    }

    #[test]
    fn values_are_saved_and_can_be_cleared() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        let saved = save(
            &app,
            change(serde_json::json!({
                "theme": "dark", "mode": "copy", "proxy": "http://proxy.example:8080",
                "auto_backup": true, "device": "Desk", "library_path": "~/skills"
            })),
        )
        .unwrap();
        assert_eq!(
            (saved.theme.as_str(), saved.mode, saved.device.as_str()),
            ("dark", Mode::Copy, "Desk")
        );
        assert_eq!(saved.library_path, app.home.join("skills"));
        assert_eq!(app.setting("auto_backup").unwrap().as_deref(), Some("true"));
        let saved = save(&app, change(serde_json::json!({"proxy": null, "device": ""}))).unwrap();
        assert_eq!(saved.proxy, None);
        assert_ne!(saved.device, "Desk");
        assert_eq!(saved.theme, "dark");
    }
}
