//! Looks once a day whether there is a newer Skill Difference. Says so, and
//! never installs it.

use std::time::Duration;

use serde_json::Value;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::app::{App, now};
use crate::error::Result;
use crate::settings;

const ADDRESS: &str = "https://api.github.com/repos/MallankG/skill-difference/releases/latest";
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_BYTES: u64 = 1024 * 1024;
const VERSION: &str = env!("CARGO_PKG_VERSION");

// Names in the `settings` table.
const LATEST: &str = "release_latest";
const CHECKED_AT: &str = "release_checked";

/// The newest version, when an earlier check found one newer than this program.
pub fn newer(app: &App) -> Result<Option<String>> {
    if settings::hours(app)? == 0 {
        return Ok(None);
    }
    Ok(app.setting(LATEST)?.filter(|latest| is_newer(latest, VERSION)))
}

/// Asks GitHub, at most once a day and never when checks are off. Without an
/// answer the last one is forgotten, so nobody sees old news.
pub fn check_if_due(app: &App) -> Result<()> {
    if settings::hours(app)? == 0 || !is_due(app.setting(CHECKED_AT)?.as_deref()) {
        return Ok(());
    }
    app.set_setting(CHECKED_AT, Some(&now()))?;
    let proxy = app.setting("proxy")?.filter(|proxy| !proxy.is_empty());
    app.set_setting(LATEST, fetch(proxy.as_deref()).as_deref())
}

fn is_due(last: Option<&str>) -> bool {
    let Some(last) = last.and_then(|last| OffsetDateTime::parse(last, &Rfc3339).ok()) else {
        return true;
    };
    let now = OffsetDateTime::now_utc();
    // A time in the future means that the clock was changed.
    last > now || now - last >= time::Duration::days(1)
}

/// `None` for every kind of failure: this is never worth a message.
fn fetch(proxy: Option<&str>) -> Option<String> {
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .https_only(true)
        .max_redirects(3)
        .user_agent("skill-difference");
    if let Some(proxy) = proxy {
        config = config.proxy(Some(ureq::Proxy::new(proxy).ok()?));
    }
    let agent = config.build().new_agent();
    let mut answer = agent.get(ADDRESS).call().ok()?;
    let text = answer.body_mut().with_config().limit(MAX_BYTES).read_to_string().ok()?;
    read_version(&text)
}

fn read_version(answer: &str) -> Option<String> {
    let answer: Value = serde_json::from_str(answer).ok()?;
    let version = answer.get("tag_name")?.as_str()?.trim_start_matches('v').to_string();
    // The text is shown on the page, so only a plain version is accepted.
    numbers(&version).is_some().then_some(version)
}

fn is_newer(version: &str, than: &str) -> bool {
    numbers(version) > numbers(than)
}

/// `1.20.3` as numbers, because as text `1.9` would come after `1.20`.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> = version.split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_as_numbers() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("nonsense", "0.1.0"));
    }

    #[test]
    fn reads_only_plain_versions() {
        assert_eq!(read_version(r#"{"tag_name":"v1.2.3"}"#).as_deref(), Some("1.2.3"));
        assert_eq!(read_version(r#"{"tag_name":"<b>1</b>"}"#), None);
        assert_eq!(read_version("not found"), None);
    }

    #[test]
    fn asks_once_a_day_and_never_when_checks_are_off() {
        assert!(is_due(None) && is_due(Some("2020-01-01T00:00:00Z")) && !is_due(Some(&now())));
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        app.set_setting(LATEST, Some("99.0.0")).unwrap();
        assert_eq!(newer(&app).unwrap().as_deref(), Some("99.0.0"));
        app.set_setting("check_every_hours", Some("0")).unwrap();
        assert_eq!(newer(&app).unwrap(), None);
        check_if_due(&app).unwrap();
        assert_eq!(app.setting(CHECKED_AT).unwrap(), None);
    }
}
