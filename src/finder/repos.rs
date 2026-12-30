//! What GitHub says about the repository of a skill: stars, and whether anyone
//! still looks after it. Only nice to know, so every failure is silent.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::market;

const TIMEOUT: Duration = Duration::from_secs(4);
const MAX_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    #[serde(rename(deserialize = "stargazers_count"))]
    pub stars: u64,
    /// The owner said that it no longer changes.
    pub archived: bool,
    /// When somebody last changed it.
    pub pushed_at: Option<String>,
}

/// Without a sign-in, GitHub answers only 60 questions an hour. So the answers
/// are kept until the program ends.
static KNOWN: LazyLock<Mutex<HashMap<String, Repo>>> = LazyLock::new(Mutex::default);

fn known() -> MutexGuard<'static, HashMap<String, Repo>> {
    KNOWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Asks about each `owner/repo` at the same time.
pub fn look_up(app: &App, names: &[String]) -> HashMap<String, Repo> {
    std::thread::scope(|scope| {
        let asked: Vec<_> = names
            .iter()
            .map(|name| scope.spawn(move || Some((name.clone(), one(app, name)?))))
            .collect();
        asked.into_iter().filter_map(|thread| thread.join().ok()?).collect()
    })
}

fn one(app: &App, name: &str) -> Option<Repo> {
    if let Some(repo) = known().get(name) {
        return Some(repo.clone());
    }
    let address = format!("https://api.github.com/repos/{name}");
    let mut answer = market::client(app, TIMEOUT).ok()?.get(address).call().ok()?;
    let text = answer.body_mut().with_config().limit(MAX_BYTES).read_to_string().ok()?;
    let repo = read(&text)?;
    known().insert(name.to_string(), repo.clone());
    Some(repo)
}

fn read(text: &str) -> Option<Repo> {
    serde_json::from_str(text).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_answer_of_github() {
        let text =
            r#"{"id":1,"stargazers_count":42,"archived":true,"pushed_at":"2026-01-02T03:04:05Z"}"#;
        let repo = read(text).unwrap();
        assert_eq!((repo.stars, repo.archived), (42, true));
        assert_eq!(serde_json::to_value(repo).unwrap()["stars"], 42);
        assert_eq!(read(r#"{"message":"API rate limit exceeded"}"#), None);
    }
}
