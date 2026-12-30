//! Searches the public skills.sh directory.
//!
//! Fetching and reading are kept apart, so the reading can be tested without a
//! network.

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::error::{Code, Error, Result};
use crate::files;
use crate::library::SourceKind;
use crate::sources::{self, Request};

const SITE: &str = "https://skills.sh";
const TIMEOUT: Duration = Duration::from_secs(15);
/// How long a saved answer counts as new. skills.sh counts installs by the
/// week, and it refuses to answer when it is asked too often.
const FRESH: Duration = Duration::from_secs(12 * 60 * 60);
const MAX_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MarketSkill {
    pub id: String,
    pub name: String,
    /// The GitHub repository, as `owner/repo`.
    pub source: String,
    pub installs: u64,
    /// Give this to `sources::preview` to install the skill.
    pub from: String,
}

pub fn search(app: &App, query: &str) -> Result<Vec<MarketSkill>> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let text = fetch(app, "/api/search", &[("q", query), ("limit", "50")])?;
    read_search(&text)
}

/// A skill of the list of most installed ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Popular {
    pub skill: MarketSkill,
    /// Installs of each of the last weeks. The newest is the last one, and it
    /// can be a week that is not over yet.
    pub weeks: Vec<u64>,
}

/// One page of the most installed skills, 200 on each. The first page is 0.
pub fn popular(app: &App, page: usize) -> Result<Vec<Popular>> {
    let folder = app.data.join("cache").join("skills-sh");
    saved(&folder.join(format!("page-{page}.json")), read_popular, || {
        fetch(app, &format!("/api/skills/all-time/{page}"), &[])
    })
}

/// Like `search`, but the answer may be some hours old. Only for our own fixed
/// questions, because the question is part of the file name.
pub(crate) fn known_search(app: &App, query: &'static str) -> Result<Vec<MarketSkill>> {
    let folder = app.data.join("cache").join("skills-sh");
    saved(&folder.join(format!("search-{}.json", query.replace(' ', "-"))), read_search, || {
        fetch(app, "/api/search", &[("q", query), ("limit", "50")])
    })
}

/// Takes the saved answer while it is new. An old one is still better than
/// nothing when skills.sh does not answer.
fn saved<T>(
    file: &Path,
    read: fn(&str) -> Result<T>,
    ask: impl FnOnce() -> Result<String>,
) -> Result<T> {
    let old = || fs::read_to_string(file).ok().and_then(|text| read(&text).ok());
    let age = fs::metadata(file).and_then(|meta| meta.modified()).map(|at| at.elapsed());
    if matches!(age, Ok(Ok(age)) if age < FRESH)
        && let Some(answer) = old()
    {
        return Ok(answer);
    }
    match ask().and_then(|text| read(&text).map(|answer| (text, answer))) {
        Ok((text, answer)) => {
            // Without the file we only ask again next time.
            if let Some(folder) = file.parent()
                && fs::create_dir_all(folder).is_ok()
            {
                let _ = files::write_file(file, text.as_bytes());
            }
            Ok(answer)
        }
        Err(error) => old().ok_or(error),
    }
}

/// Speaks to websites the way the settings ask for.
pub(crate) fn client(app: &App, timeout: Duration) -> Result<ureq::Agent> {
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .https_only(true)
        .max_redirects(3)
        .user_agent("skill-difference");
    if let Some(proxy) = app.setting("proxy")?.filter(|proxy| !proxy.is_empty()) {
        // Do not repeat the address: it can hold a password.
        let proxy = ureq::Proxy::new(&proxy)
            .map_err(|_| Error::invalid("The proxy address in the settings is not valid."))?;
        config = config.proxy(Some(proxy));
    }
    Ok(config.build().new_agent())
}

fn fetch(app: &App, path: &str, query: &[(&str, &str)]) -> Result<String> {
    let mut answer = client(app, TIMEOUT)?
        .get(format!("{SITE}{path}"))
        .query_pairs(query.iter().copied())
        .call()
        .map_err(explain)?;
    answer.body_mut().with_config().limit(MAX_BYTES).read_to_string().map_err(explain)
}

fn explain(error: ureq::Error) -> Error {
    let message = match error {
        ureq::Error::StatusCode(429) => "skills.sh is busy. Wait a minute and try again.".into(),
        ureq::Error::StatusCode(status) => format!("skills.sh answered with error {status}."),
        ureq::Error::Timeout(_) => "skills.sh took too long to answer. Please try again.".into(),
        ureq::Error::BodyExceedsLimit(_) => "skills.sh sent far too much data.".into(),
        _ => "Could not reach skills.sh. Check your internet connection.".into(),
    };
    Error::new(Code::Network, message)
}

/// One skill as skills.sh writes it.
#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "skillId", alias = "skill_id")]
    skill_id: String,
    #[serde(default)]
    name: String,
    source: String,
    #[serde(default)]
    installs: u64,
    #[serde(default, rename = "weeklyInstalls")]
    weeks: Vec<u64>,
}

#[derive(Deserialize)]
struct SearchAnswer {
    skills: Vec<serde_json::Value>,
}

fn read(text: &str) -> Result<impl Iterator<Item = Raw> + use<>> {
    let answer: SearchAnswer = serde_json::from_str(text).map_err(|_| changed())?;
    // One strange skill should not hide the others.
    Ok(answer.skills.into_iter().filter_map(|value| serde_json::from_value(value).ok()))
}

fn read_search(text: &str) -> Result<Vec<MarketSkill>> {
    Ok(clean(read(text)?).into_iter().map(|one| one.skill).collect())
}

fn read_popular(text: &str) -> Result<Vec<Popular>> {
    Ok(clean(read(text)?))
}

fn changed() -> Error {
    Error::new(Code::Network, "skills.sh sent an answer this version cannot read.")
}

/// Leaves out repeats and skills we could not install. The answer comes from
/// the web, so `from` must be a plain `owner/repo@skill` and nothing else.
fn clean(skills: impl Iterator<Item = Raw>) -> Vec<Popular> {
    let mut seen = HashSet::new();
    skills
        .filter_map(|raw| {
            let from = format!("{}@{}", raw.source, raw.skill_id);
            let is_safe = matches!(
                sources::parse(&from),
                Ok(Request::Git(git)) if git.kind == SourceKind::SkillsSh
            );
            let id = format!("{}/{}", raw.source, raw.skill_id);
            if !is_safe || !seen.insert(id.clone()) {
                return None;
            }
            let name = if raw.name.is_empty() { raw.skill_id } else { raw.name };
            let skill = MarketSkill { id, name, source: raw.source, installs: raw.installs, from };
            Some(Popular { skill, weeks: raw.weeks })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_search_answer() {
        let text = r#"{"query":"pdf","skills":[
            {"id":"anthropics/skills/pdf","skillId":"pdf","name":"pdf","installs":12,"source":"anthropics/skills"},
            {"id":"broken"},
            {"skillId":"x","name":"x","source":"https://evil.example/a"},
            {"skillId":"x","name":"x","source":"--upload-pack=x/y"}],"count":4}"#;
        let skills = read_search(text).unwrap();
        assert_eq!(
            skills,
            [MarketSkill {
                id: "anthropics/skills/pdf".into(),
                name: "pdf".into(),
                source: "anthropics/skills".into(),
                installs: 12,
                from: "anthropics/skills@pdf".into(),
            }]
        );
        assert_eq!(read_search("<html>").unwrap_err().code, Code::Network);
        assert!(read_search(r#"{"skills":[]}"#).unwrap().is_empty());
    }

    #[test]
    fn reads_the_most_installed_skills() {
        let text = r#"{"skills":[
            {"source":"a/b","skillId":"one","name":"One","installs":7,"weeklyInstalls":[3,4]},
            {"source":"a/b","skillId":"two","name":"","installs":3},
            {"source":"a/b","skillId":"one","name":"One","installs":7}],"total":3,"page":0}"#;
        let popular = read_popular(text).unwrap();
        let found: Vec<_> =
            popular.iter().map(|one| (one.skill.from.as_str(), one.weeks.len())).collect();
        assert_eq!(found, [("a/b@one", 2), ("a/b@two", 0)]);
        assert_eq!(popular[1].skill.name, "two");
        assert_eq!(read_popular(r#"{"error":"Invalid view"}"#).unwrap_err().code, Code::Network);
    }

    #[test]
    fn answers_are_saved_and_help_when_the_site_is_busy() {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("cache/page-0.json");
        let busy = || Err(Error::new(Code::Network, "busy"));
        assert_eq!(saved(&file, read_search, busy).unwrap_err().message, "busy");

        let text = r#"{"skills":[{"source":"a/b","skillId":"one"}]}"#;
        assert_eq!(saved(&file, read_search, || Ok(text.into())).unwrap().len(), 1);
        let never = || panic!("a new answer is there already");
        assert_eq!(saved(&file, read_search, never).unwrap().len(), 1);

        let long_ago = std::time::SystemTime::now() - 2 * FRESH;
        fs::File::options().write(true).open(&file).unwrap().set_modified(long_ago).unwrap();
        assert_eq!(saved(&file, read_search, busy).unwrap().len(), 1);
        // An answer we cannot read does not replace a good one.
        assert_eq!(saved(&file, read_search, || Ok("<html>".into())).unwrap().len(), 1);
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
        assert!(saved(&file, read_search, || Ok(r#"{"skills":[]}"#.into())).unwrap().is_empty());
    }

    #[test]
    fn an_empty_search_asks_nobody() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        assert!(search(&app, "  ").unwrap().is_empty());
    }

    #[test]
    #[ignore = "uses the internet"]
    fn the_real_site_still_works() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        assert!(!search(&app, "pdf").unwrap().is_empty());
        let popular = popular(&app, 0).unwrap();
        assert!(popular.len() > 50 && popular.iter().any(|one| one.weeks.len() > 3));
    }
}
