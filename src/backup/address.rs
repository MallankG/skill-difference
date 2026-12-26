//! Checks repository addresses before Git sees them.

use std::time::Duration;

use crate::app::App;
use crate::error::{Code, Error, Need, Result};

/// Accepts `https://host/path`, `ssh://host/path` and `git@host:path`.
///
/// Git knows other kinds of address, and some of them run programs.
pub fn check_address(url: &str) -> Result<()> {
    // Tests use folders as repositories. This line is not in the real program.
    #[cfg(test)]
    if std::path::Path::new(url).is_absolute() {
        return Ok(());
    }
    let strange = |c: char| c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '\\');
    if url.contains(strange) || url.starts_with('-') || url.len() > 500 {
        return Err(not_an_address());
    }
    let (login, host, path) = parts(url).ok_or_else(not_an_address)?;
    if login.contains(':') || looks_like_token(login) {
        return Err(Error::invalid(
            "This address contains a password or token, which would be stored in plain text. \
             Remove it and let Git remember your sign-in with a credential helper instead. \
             See https://git-scm.com/doc/credential-helpers",
        ));
    }
    let bad_start = |text: &str| text.is_empty() || text.starts_with('-');
    if bad_start(host) || bad_start(path.trim_matches('/')) {
        return Err(not_an_address());
    }
    Ok(())
}

fn not_an_address() -> Error {
    Error::invalid(
        "Please use an address such as https://github.com/you/skills or \
         git@github.com:you/skills.git.",
    )
}

/// Splits an address into sign-in name, host and path.
fn parts(url: &str) -> Option<(&str, &str, &str)> {
    let (place, path) = match url.split_once("://") {
        Some(("https" | "ssh", rest)) => rest.split_once('/')?,
        Some(_) => return None,
        // `C:folder` is a Windows path, not a host with one letter.
        None => url.split_once(':').filter(|(host, _)| host.len() > 1 && !host.contains('/'))?,
    };
    // `ext::command` would run a program.
    if path.starts_with(':') {
        return None;
    }
    let (login, host) = place.rsplit_once('@').unwrap_or(("", place));
    Some((login, host, path))
}

fn looks_like_token(login: &str) -> bool {
    let known = ["ghp_", "gho_", "ghs_", "ghu_", "github_pat_", "glpat-"];
    known.iter().any(|start| login.starts_with(start)) || login.len() >= 30
}

/// Branch names become part of Git arguments.
pub fn check_branch(branch: &str) -> Result<()> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/');
    let bad = branch.is_empty()
        || branch.len() > 200
        || !branch.chars().all(allowed)
        || branch.starts_with(['-', '/', '.'])
        || branch.ends_with(['/', '.'])
        || branch.ends_with(".lock")
        || ["..", "//", "/."].iter().any(|part| branch.contains(part));
    if bad {
        return Err(Error::invalid("Please use a simple branch name, such as main."));
    }
    Ok(())
}

/// Refuses a repository that anyone can read, because notes and skills would
/// be public.
pub fn refuse_public(app: &App, url: &str) -> Result<()> {
    let Some((address, is_github)) = web_address(url) else { return Ok(()) };
    match is_public(app, &address) {
        Some(false) => Ok(()),
        Some(true) => Err(Error::needs_confirmation(
            "Anyone can read this repository. Your skills, tags and notes would be public. \
             Make the repository private, or allow a public backup on purpose.",
            &[Need::Public],
        )),
        None if is_github => Err(Error::new(
            Code::Network,
            "Could not check whether this repository is private, so nothing was sent. \
             Please try again later.",
        )),
        None => Ok(()),
    }
}

/// The web address of a repository, and whether it is on GitHub. `None` for a
/// server that we can reach only over SSH.
fn web_address(url: &str) -> Option<(String, bool)> {
    let (_, host, path) = parts(url)?;
    let name = host.split(':').next()?.to_lowercase();
    let name = if name == "ssh.github.com" { "github.com".to_string() } else { name };
    let path = path.trim_matches('/');
    let is_github = name == "github.com" || name == "www.github.com";
    let known = is_github || ["gitlab.com", "bitbucket.org", "codeberg.org"].contains(&&*name);
    if url.starts_with("https://") {
        let host = if is_github { &name } else { host };
        Some((format!("https://{host}/{path}"), is_github))
    } else {
        known.then(|| (format!("https://{name}/{path}"), is_github))
    }
}

/// Asks for the repository without signing in, like a stranger. `None` when
/// there is no clear answer.
fn is_public(app: &App, address: &str) -> Option<bool> {
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .http_status_as_error(false);
    if let Some(proxy) = app.setting("proxy").ok()?.filter(|proxy| !proxy.is_empty()) {
        config = config.proxy(Some(ureq::Proxy::new(&proxy).ok()?));
    }
    let agent: ureq::Agent = config.build().into();
    let answer = agent.get(format!("{address}/info/refs?service=git-upload-pack")).call().ok()?;
    let kind = answer.headers().get("content-type").and_then(|kind| kind.to_str().ok());
    public_from_answer(answer.status().as_u16(), kind.unwrap_or_default())
}

fn public_from_answer(status: u16, content_type: &str) -> Option<bool> {
    match status {
        // A sign-in page also answers 200, but it is not a list of branches.
        200 => Some(content_type.starts_with("application/x-git")),
        // 403 is not here: it can also come from a company's own network.
        401 | 404 => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_web_address_behind_ssh() {
        let github = Some(("https://github.com/me/x.git".to_string(), true));
        assert_eq!(web_address("git@github.com:me/x.git"), github);
        assert_eq!(web_address("ssh://git@ssh.github.com:443/me/x.git"), github);
        assert_eq!(web_address("https://me@GitHub.com/me/x.git"), github);
        assert_eq!(web_address("git@my.server:x.git"), None);
        let other = Some(("https://my.server:8443/x".to_string(), false));
        assert_eq!(web_address("https://my.server:8443/x"), other);
    }

    #[test]
    fn understands_the_answer_to_a_stranger() {
        assert_eq!(
            public_from_answer(200, "application/x-git-upload-pack-advertisement"),
            Some(true)
        );
        assert_eq!(public_from_answer(200, "text/html"), Some(false));
        assert_eq!(public_from_answer(401, ""), Some(false));
        assert_eq!(public_from_answer(403, ""), None);
    }
}
