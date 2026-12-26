//! Understands what a person typed as the place to get skills from.
//!
//! Nothing here touches the disk or the network. An address can end up as an
//! argument of `git`, so everything that is not clearly harmless is refused.
//! Error messages never repeat the address, because it can hold a password.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, Result};
use crate::files;
use crate::library::SourceKind;

/// Where to look for skills.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A folder on this computer. May still start with `~`.
    Folder(PathBuf),
    /// A `.zip` or `.skill` file on this computer. May still start with `~`.
    Archive(PathBuf),
    Git(GitRequest),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitRequest {
    pub address: Address,
    pub place: Place,
    pub kind: SourceKind,
}

/// Which part of a repository was asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Everything,
    /// The text after `/tree/` in a GitHub link: a branch, then maybe a folder.
    /// Branch names can contain `/`, so only the repository knows where the
    /// branch ends.
    Tree(String),
    /// One skill, by its folder or name.
    Skill(String),
}

/// A repository address that is safe to give to `git`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// Never contains a password, so it can be shown and saved.
    pub url: String,
    pub(super) login: Option<Login>,
}

/// The `user:password` part of a web address. Used once and never saved.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Login(pub(super) String);

/// Written by hand so that a debug print can never show the password.
impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("(hidden)")
    }
}

/// Lets `file://` addresses through. Only tests turn this on: no text a person
/// types, no setting and no web answer can.
static LOCAL_REPOSITORIES: AtomicBool = AtomicBool::new(false);

#[doc(hidden)]
pub fn allow_local_repositories_for_tests() {
    LOCAL_REPOSITORIES.store(true, Ordering::Relaxed);
}

pub(super) fn local_repositories_allowed() -> bool {
    LOCAL_REPOSITORIES.load(Ordering::Relaxed)
}

/// Turns text into a request, or explains why it cannot be used.
pub fn parse(text: &str) -> Result<Request> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::invalid("Type a folder, a .zip file or a repository."));
    }
    if text.starts_with('-') || text.chars().any(char::is_control) {
        return Err(Error::invalid("That is not a valid address."));
    }

    if is_local_path(text) {
        return local(text);
    }
    if let Some((scheme, rest)) = text.split_once("://") {
        return web(&scheme.to_lowercase(), rest);
    }
    // Git runs a helper program for addresses such as `ext::command`.
    if text.contains("::") {
        return Err(Error::invalid("That kind of address is not allowed. Use https or ssh."));
    }
    if let Some((login, path)) = split_ssh_shorthand(text) {
        return ssh_shorthand(login, path);
    }
    if is_archive(text) {
        return Ok(Request::Archive(PathBuf::from(text)));
    }
    github_shorthand(text)
}

fn is_local_path(text: &str) -> bool {
    let starts = ["/", "./", "../", ".\\", "..\\", "\\\\", "~"];
    let bytes = text.as_bytes();
    let has_drive = bytes.len() > 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'/' | b'\\');
    text == "." || text == ".." || has_drive || starts.iter().any(|start| text.starts_with(start))
}

fn local(text: &str) -> Result<Request> {
    let is_other_home =
        text.starts_with('~') && !matches!(text.as_bytes().get(1), None | Some(b'/' | b'\\'));
    if is_other_home {
        return Err(Error::invalid("Use ~/ for your own home folder, or type the full path."));
    }
    let path = PathBuf::from(text);
    Ok(if is_archive(text) { Request::Archive(path) } else { Request::Folder(path) })
}

fn is_archive(text: &str) -> bool {
    Path::new(text)
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("zip") || end.eq_ignore_ascii_case("skill"))
}

/// Replaces a leading `~` with the home folder.
pub(crate) fn expand_home(path: &Path, home: &Path) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix('~')) {
        Some(rest) => files::join(home, rest.trim_start_matches(['/', '\\'])),
        None => path.to_path_buf(),
    }
}

fn web(scheme: &str, rest: &str) -> Result<Request> {
    match scheme {
        "https" => https(rest),
        "ssh" => ssh(rest),
        "file" if local_repositories_allowed() => {
            let address = Address { url: format!("file://{rest}"), login: None };
            Ok(whole_repository(address))
        }
        "http" => Err(Error::invalid(
            "http is not safe, because others can change what you get. Use https.",
        )),
        _ => Err(Error::invalid("That kind of address is not allowed. Use https or ssh.")),
    }
}

fn https(rest: &str) -> Result<Request> {
    // What follows ? or # is for browsers, and can hold a secret.
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (server, path) = split_server(rest);
    let (login, host) = match server.rsplit_once('@') {
        Some((login, host)) => (Some(login), host),
        None => (None, server),
    };
    let host = host.to_lowercase();
    check_host(&host)?;
    let login = login.filter(|login| !login.is_empty()).map(|login| Login(login.to_string()));

    if host == "skills.sh" {
        return github_shorthand(path).map(from_skills_sh);
    }
    if host == "github.com" || host == "www.github.com" {
        return github_link(path, login);
    }
    check_repository_path(path)?;
    Ok(whole_repository(Address { url: format!("https://{host}/{path}"), login }))
}

fn from_skills_sh(request: Request) -> Request {
    match request {
        Request::Git(git) => Request::Git(GitRequest { kind: SourceKind::SkillsSh, ..git }),
        other => other,
    }
}

fn ssh(rest: &str) -> Result<Request> {
    let (server, path) = split_server(rest);
    let (user, host) = match server.rsplit_once('@') {
        // SSH needs the user name, usually `git`. It cannot use a password.
        Some((login, host)) => (Some(login.split(':').next().unwrap_or_default()), host),
        None => (None, server),
    };
    check_host(host)?;
    check_repository_path(path)?;
    let url = match user {
        Some(user) => {
            check_user(user)?;
            format!("ssh://{user}@{host}/{path}")
        }
        None => format!("ssh://{host}/{path}"),
    };
    Ok(whole_repository(Address { url, login: None }))
}

/// Splits `git@host:path`. In `owner/repo@skill` a `/` comes before the `@`.
fn split_ssh_shorthand(text: &str) -> Option<(&str, &str)> {
    let (login, path) = text.split_once(':')?;
    (login.contains('@') && !login.contains('/')).then_some((login, path))
}

fn ssh_shorthand(login: &str, path: &str) -> Result<Request> {
    let (user, host) = login.split_once('@').unwrap_or_default();
    check_user(user)?;
    check_host(host)?;
    let path = path.trim_end_matches('/');
    check_repository_path(path.trim_start_matches('/'))?;
    Ok(whole_repository(Address { url: format!("{user}@{host}:{path}"), login: None }))
}

fn whole_repository(address: Address) -> Request {
    Request::Git(GitRequest { address, place: Place::Everything, kind: SourceKind::Git })
}

/// `owner/repo`, `owner/repo/skill` or `owner/repo@skill`.
fn github_shorthand(text: &str) -> Result<Request> {
    let text = text.trim_end_matches('/');
    // skills.sh writes `owner/repo@skill`, so this form counts as its own kind.
    if let Some((repository, skill)) = text.split_once('@') {
        let (owner, name) = repository.split_once('/').ok_or_else(unknown_text)?;
        return github(owner, name, None, skill_place(skill)?, SourceKind::SkillsSh);
    }
    let mut parts = text.splitn(3, '/');
    let (Some(owner), Some(name)) = (parts.next(), parts.next()) else {
        return Err(unknown_text());
    };
    let place = parts.next().map_or(Ok(Place::Everything), skill_place)?;
    github(owner, name, None, place, SourceKind::Git)
}

fn unknown_text() -> Error {
    Error::invalid(
        "Not sure what that is. Use a full folder path, a .zip file, a Git address or owner/repo.",
    )
}

fn skill_place(skill: &str) -> Result<Place> {
    if skill.is_empty() || skill.len() > 200 || skill.starts_with('-') {
        return Err(Error::invalid("The skill name is missing or not valid."));
    }
    Ok(Place::Skill(skill.to_string()))
}

/// The part of a github.com link after the host.
fn github_link(path: &str, login: Option<Login>) -> Result<Request> {
    let mut parts = path.splitn(4, '/');
    let (Some(owner), Some(name)) = (parts.next(), parts.next()) else {
        return Err(Error::invalid("That GitHub link does not lead to a repository."));
    };
    let place = match (parts.next(), parts.next()) {
        (None, _) => Place::Everything,
        (Some("tree"), Some(tree)) => Place::Tree(decode(tree)?),
        // A link to the SKILL.md file itself means the folder it is in.
        (Some("blob"), Some(file)) => match decode(file)?.rsplit_once('/') {
            Some((folder, name)) if name.eq_ignore_ascii_case("skill.md") => {
                Place::Tree(folder.to_string())
            }
            _ => return Err(Error::invalid("Link to the skill's folder, not to one file.")),
        },
        _ => {
            return Err(Error::invalid(
                "That GitHub link does not lead to a repository or folder.",
            ));
        }
    };
    github(owner, name, login, place, SourceKind::Git)
}

fn github(
    owner: &str,
    name: &str,
    login: Option<Login>,
    place: Place,
    kind: SourceKind,
) -> Result<Request> {
    // One spelling for each repository, so it is recognized the next time.
    let name = name.strip_suffix(".git").unwrap_or(name);
    if !is_github_name(owner) || !is_github_name(name) {
        return Err(unknown_text());
    }
    let address = Address { url: format!("https://github.com/{owner}/{name}"), login };
    Ok(Request::Git(GitRequest { address, place, kind }))
}

fn is_github_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn split_server(rest: &str) -> (&str, &str) {
    let (server, path) = rest.split_once('/').unwrap_or((rest, ""));
    (server, path.trim_end_matches('/'))
}

fn check_host(host: &str) -> Result<()> {
    let (name, port) = host.split_once(':').unwrap_or((host, "0"));
    let name_is_fine = !name.is_empty()
        && !name.starts_with('-')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if name_is_fine && port.parse::<u16>().is_ok() {
        return Ok(());
    }
    Err(Error::invalid("The server name in that address is not valid."))
}

fn check_user(user: &str) -> Result<()> {
    let is_fine = !user.is_empty()
        && !user.starts_with('-')
        && user.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if is_fine {
        Ok(())
    } else {
        Err(Error::invalid("The user name in that address is not valid."))
    }
}

fn check_repository_path(path: &str) -> Result<()> {
    let is_fine = !path.is_empty()
        && !path.starts_with('-')
        && !path.contains(char::is_whitespace)
        && !path.split('/').any(|part| part == "..");
    if !is_fine {
        return Err(Error::invalid("That address does not lead to a repository."));
    }
    if is_archive(path) {
        return Err(Error::invalid("Download that file first, then choose it here."));
    }
    Ok(())
}

/// Turns `%20` in a link back into a space, and so on.
fn decode(text: &str) -> Result<String> {
    let broken = || Error::invalid("That link is not valid.");
    let mut parts = text.split('%');
    let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        let code = part.get(..2).ok_or_else(broken)?;
        bytes.push(u8::from_str_radix(code, 16).map_err(|_| broken())?);
        bytes.extend_from_slice(&part.as_bytes()[2..]);
    }
    let text = String::from_utf8(bytes).map_err(|_| broken())?;
    if text.chars().any(char::is_control) { Err(broken()) } else { Ok(text) }
}

/// Checks a branch or tag name, following the main rules of Git itself.
pub(crate) fn check_reference(name: &str) -> Result<()> {
    let is_fine = !name.is_empty()
        && !name.starts_with(['-', '+', '/'])
        && !name.contains("..")
        && !name.contains("@{")
        && !name.contains(|c: char| c.is_control() || " ~^:?*[\\".contains(c));
    if is_fine { Ok(()) } else { Err(Error::invalid("That branch or tag name is not valid.")) }
}

/// Checks a folder inside a repository. Empty means the repository itself.
pub(crate) fn check_subpath(path: &str) -> Result<()> {
    let is_fine = path.is_empty()
        || path.split('/').all(|part| {
            !matches!(part, "" | "." | "..") && !part.contains(['\\', '\0']) && !has_drive(part)
        });
    if is_fine { Ok(()) } else { Err(Error::invalid("That folder path is not valid.")) }
}

/// On Windows, joining `C:` to a path would leave the folder.
fn has_drive(part: &str) -> bool {
    cfg!(windows) && part.contains(':')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git(text: &str) -> GitRequest {
        match parse(text) {
            Ok(Request::Git(git)) => git,
            other => panic!("{text} gave {other:?}"),
        }
    }

    #[test]
    fn short_names_lead_to_github() {
        let url = "https://github.com/anthropics/skills";
        assert_eq!(git("anthropics/skills").address.url, url);
        assert_eq!(git("anthropics/skills").place, Place::Everything);
        assert_eq!(git("anthropics/skills/pdf").place, Place::Skill("pdf".into()));
        let one = git("anthropics/skills@pdf");
        assert_eq!((one.address.url.as_str(), one.kind), (url, SourceKind::SkillsSh));
        assert_eq!(one.place, Place::Skill("pdf".into()));
        assert_eq!(git("https://skills.sh/anthropics/skills/pdf").place, one.place);
    }

    #[test]
    fn every_spelling_of_a_github_repository_is_the_same() {
        for text in [
            "https://github.com/a/b.git",
            "https://www.github.com/a/b/",
            "https://GitHub.com/a/b?tab=readme#top",
            " a/b.git ",
        ] {
            assert_eq!(git(text).address.url, "https://github.com/a/b", "{text}");
        }
    }

    #[test]
    fn github_folder_links_keep_branch_and_folder() {
        let link = git("https://github.com/a/b/tree/main/my%20skills/pdf");
        assert_eq!(link.place, Place::Tree("main/my skills/pdf".into()));
        let file = git("https://github.com/a/b/blob/main/pdf/SKILL.md");
        assert_eq!(file.place, Place::Tree("main/pdf".into()));
        assert!(parse("https://github.com/a/b/issues/1").is_err());
        assert!(parse("https://github.com/a/b/tree/main/%zz").is_err());
        assert!(parse("https://github.com/a/b/tree/main/%é").is_err());
    }

    #[test]
    fn other_git_servers_work() {
        for text in [
            "https://gitlab.com/group/sub/repo.git",
            "ssh://git@example.com:2222/a/b.git",
            "git@github.com:a/b.git",
        ] {
            assert_eq!(git(text).address.url, text);
        }
    }

    #[test]
    fn passwords_are_kept_apart_and_never_printed() {
        for text in ["https://me:hunter2@example.com/a/b", "https://hunter2@github.com/a/b"] {
            let request = git(text);
            assert!(request.address.login.is_some());
            assert!(!format!("{request:?}").contains("hunter2"));
        }
        assert_eq!(git("ssh://git:hunter2@example.com/a").address.url, "ssh://git@example.com/a");
        let error = parse("https://me:hunter2@bad host/a").unwrap_err();
        assert!(!format!("{error:?}").contains("hunter2"));
    }

    #[test]
    fn local_paths_and_archives() {
        for text in ["/tmp/skills", "~/skills", "./skills", "C:\\skills", "~", "."] {
            assert_eq!(parse(text).unwrap(), Request::Folder(text.into()), "{text}");
        }
        for text in ["/tmp/a.zip", "~/a.SKILL", "a.zip"] {
            assert_eq!(parse(text).unwrap(), Request::Archive(text.into()), "{text}");
        }
        let home = Path::new("/home/me");
        assert_eq!(expand_home(Path::new("~/a"), home), home.join("a"));
        assert_eq!(expand_home(Path::new("/a"), home), Path::new("/a"));
    }

    #[test]
    fn tricks_are_refused() {
        for text in [
            "",
            "--upload-pack=touch /tmp/x",
            "-oProxyCommand=x",
            "ext::sh -c id",
            "ext::sh://x/y",
            "file:///etc",
            "FILE:///etc",
            "http://example.com/a/b",
            "git://example.com/a/b",
            "ftp://example.com/a",
            "ssh://-oProxyCommand=x/a",
            "ssh://-x@host/a",
            "-x@host:a",
            "git@-host:a",
            "git@host:-a",
            "git@host:a/../b",
            "https://example.com",
            "https://example.com/../a",
            "https://github.com/-a/b",
            "https://example.com/a.zip",
            "a/..",
            "a/b\nc",
            "a/b@",
            "a/b@-x",
            "word",
            "~root/x",
        ] {
            assert!(parse(text).is_err(), "{text:?} was accepted");
        }
    }

    #[test]
    fn references_and_subpaths_are_checked() {
        assert!(check_reference("feature/new-skill").is_ok());
        for name in ["", "-x", "+main", "a..b", "a:b", "a b", "refs/*"] {
            assert!(check_reference(name).is_err(), "{name}");
        }
        assert!(check_subpath("").is_ok() && check_subpath("skills/pdf").is_ok());
        for path in ["..", "a/../b", "/a", "a//b", "a\\b", "./a"] {
            assert!(check_subpath(path).is_err(), "{path}");
        }
    }
}
