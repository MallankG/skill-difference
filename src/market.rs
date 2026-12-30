//! Searches the public skills.sh directory.
//!
//! The search has a JSON address. The boards do not, so their skills are read
//! from the data inside the web page. Fetching and reading are kept apart, so
//! the reading can be tested without a network.

use std::collections::HashSet;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::error::{Code, Error, Result};
use crate::library::SourceKind;
use crate::sources::{self, Request};

const SITE: &str = "https://skills.sh";
const TIMEOUT: Duration = Duration::from_secs(15);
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

/// `board` is `hot`, `trending` or `all`.
pub fn board(app: &App, board: &str) -> Result<Vec<MarketSkill>> {
    let path = match board {
        "hot" => "/hot",
        "trending" => "/trending",
        "all" => "/",
        _ => return Err(Error::invalid("Choose hot, trending or all.")),
    };
    read_board(&fetch(app, path, &[])?)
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
}

#[derive(Deserialize)]
struct SearchAnswer {
    skills: Vec<serde_json::Value>,
}

fn read_search(text: &str) -> Result<Vec<MarketSkill>> {
    let answer: SearchAnswer = serde_json::from_str(text).map_err(|_| changed())?;
    // One strange skill should not hide the others.
    let skills = answer.skills.into_iter().filter_map(|value| serde_json::from_value(value).ok());
    Ok(clean(skills))
}

fn read_board(page: &str) -> Result<Vec<MarketSkill>> {
    // The data is JSON inside a JavaScript text, so its quotes are written \".
    let page = page.replace("\\\"", "\"");
    let skills = ["\"skillId\":", "\"skill_id\":"].into_iter().flat_map(|key| {
        page.match_indices(key).filter_map(|(index, _)| {
            // Go back to the start of the object, then let the JSON reader
            // find its end.
            let start = page[..index].rfind('{')?;
            serde_json::Deserializer::from_str(&page[start..]).into_iter::<Raw>().next()?.ok()
        })
    });
    let skills = clean(skills);
    if skills.is_empty() { Err(changed()) } else { Ok(skills) }
}

fn changed() -> Error {
    Error::new(Code::Network, "skills.sh sent an answer this version cannot read.")
}

/// Leaves out repeats and skills we could not install. The answer comes from
/// the web, so `from` must be a plain `owner/repo@skill` and nothing else.
fn clean(skills: impl Iterator<Item = Raw>) -> Vec<MarketSkill> {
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
            Some(MarketSkill { id, name, source: raw.source, installs: raw.installs, from })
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
    fn reads_the_data_inside_a_board_page() {
        let page = r#"<script>self.__next_f.push([1,"5:[{\"source\":\"a/b\",\"skillId\":\"one\",\"name\":\"One\",\"installs\":7,\"change\":1},{\"installs\":3,\"name\":\"\",\"skillId\":\"two\",\"source\":\"a/b\"},{\"source\":\"a/b\",\"skillId\":\"one\",\"name\":\"One\",\"installs\":7}]\n"])</script>"#;
        let skills = read_board(page).unwrap();
        let names: Vec<_> =
            skills.iter().map(|skill| (skill.name.as_str(), skill.installs)).collect();
        assert_eq!(names, [("One", 7), ("two", 3)]);
        assert_eq!(skills[1].from, "a/b@two");
    }

    #[test]
    fn a_changed_page_is_an_error_and_not_an_empty_list() {
        assert_eq!(read_board("<html>new design</html>").unwrap_err().code, Code::Network);
    }

    #[test]
    fn unknown_boards_are_refused() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        assert_eq!(board(&app, "../x").unwrap_err().code, Code::Invalid);
        assert!(search(&app, "  ").unwrap().is_empty());
    }

    #[test]
    #[ignore = "uses the internet"]
    fn the_real_site_still_works() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        assert!(!search(&app, "pdf").unwrap().is_empty());
        for name in ["hot", "trending", "all"] {
            assert!(!board(&app, name).unwrap().is_empty(), "{name}");
        }
    }
}
