//! Runs the `git` program that is installed on this computer.
//!
//! Repositories are untrusted. Hooks are off, submodules are never fetched and
//! only safe kinds of address are allowed, so nothing in a repository can run.

use std::fs;
use std::io::{self, Read, Seek};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;

use super::address::{Address, check_reference, local_repositories_allowed};
use crate::app::App;
use crate::error::{Code, Error, Result};

const TIMEOUT: Duration = Duration::from_secs(180);
/// More text than this from Git is a mistake or an attack.
const MAX_OUTPUT: u64 = 50 * 1024 * 1024;

/// A branch or tag as the server knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RemoteRef {
    /// The full name, such as `refs/heads/main`.
    pub name: String,
    pub commit: String,
}

/// Asks the server which commit a branch or tag is at now. `None` as the
/// reference means the default branch. Returns `None` when it does not exist.
pub(crate) fn resolve(
    app: &App,
    address: &Address,
    reference: Option<&str>,
) -> Result<Option<RemoteRef>> {
    let Some(reference) = reference else {
        let refs = list_refs(app, address, &["HEAD"])?;
        return Ok(refs.into_iter().find(|found| found.name == "HEAD"));
    };
    check_reference(reference)?;
    if is_commit(reference) {
        // A commit never changes, so there is nothing to ask.
        return Ok(Some(RemoteRef { name: reference.into(), commit: reference.into() }));
    }
    let branch = format!("refs/heads/{reference}");
    let tag = format!("refs/tags/{reference}");
    // `^{}` asks which commit a tag leads to, if the tag has its own message.
    let refs = list_refs(app, address, &[&branch, &tag, &format!("{tag}^{{}}")])?;
    Ok(pick(&refs, reference))
}

/// Finds the branch at the start of `tree`, such as `feature/x/skills/pdf`,
/// and returns the short branch name and the folder after it.
pub(crate) fn split_tree(app: &App, address: &Address, tree: &str) -> Result<(String, String)> {
    let refs = list_refs(app, address, &["refs/heads/*", "refs/tags/*"])?;
    split_with_refs(&refs, tree).ok_or_else(|| {
        Error::not_found("The branch in that link does not exist in the repository.")
    })
}

fn split_with_refs(refs: &[RemoteRef], tree: &str) -> Option<(String, String)> {
    let tree = tree.trim_matches('/');
    // Git does not allow both `a` and `a/b`, but a branch and a tag may do
    // that, so try the longest name first.
    let mut ends: Vec<usize> = tree.match_indices('/').map(|(index, _)| index).collect();
    ends.push(tree.len());
    ends.into_iter().rev().find_map(|end| {
        let name = &tree[..end];
        let known = pick(refs, name).is_some() || is_commit(name);
        known.then(|| (name.to_string(), tree[end..].trim_start_matches('/').to_string()))
    })
}

/// Chooses a branch before a tag of the same name.
fn pick(refs: &[RemoteRef], reference: &str) -> Option<RemoteRef> {
    let find = |name: String| refs.iter().find(|found| found.name == name);
    if let Some(branch) = find(format!("refs/heads/{reference}")) {
        return Some(branch.clone());
    }
    let tag = find(format!("refs/tags/{reference}"))?;
    let commit = find(format!("refs/tags/{reference}^{{}}")).unwrap_or(tag).commit.clone();
    Some(RemoteRef { name: tag.name.clone(), commit })
}

fn is_commit(text: &str) -> bool {
    text.len() == 40 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn list_refs(app: &App, address: &Address, patterns: &[&str]) -> Result<Vec<RemoteRef>> {
    let mut arguments = vec!["ls-remote", "--", &address.url];
    arguments.extend(patterns);
    let text = run(app, None, Some(address), &arguments)?;
    Ok(text
        .lines()
        .filter_map(|line| {
            let (commit, name) = line.split_once('\t')?;
            Some(RemoteRef { name: name.to_string(), commit: commit.to_string() })
        })
        .collect())
}

/// Gets the files of one commit, without its history, into a new `folder`.
/// `what` is a full reference name or a commit. Returns the commit.
pub(crate) fn download(app: &App, address: &Address, what: &str, folder: &Path) -> Result<String> {
    let commit = fetch(app, address, what, folder, &["--depth=1"])?;
    run(app, Some(folder), None, &["checkout", "--quiet", "--detach", &commit])?;
    Ok(commit)
}

/// Gets only the lists of files of one commit, not what is in them. Enough to
/// see whether a folder changed, and much faster. `folder` can be used again.
pub(crate) fn download_trees(
    app: &App,
    address: &Address,
    what: &str,
    folder: &Path,
) -> Result<String> {
    fetch(app, address, what, folder, &["--depth=1", "--filter=blob:none"])
}

fn fetch(
    app: &App,
    address: &Address,
    what: &str,
    folder: &Path,
    options: &[&str],
) -> Result<String> {
    fs::create_dir_all(folder).map_err(|error| Error::io(folder, error))?;
    run(app, Some(folder), None, &["init", "--quiet"])?;
    let mut arguments = vec!["fetch", "--quiet", "--no-tags", "--no-recurse-submodules"];
    arguments.extend(options);
    arguments.extend(["--", &address.url, what]);
    run(app, Some(folder), Some(address), &arguments)?;
    let commit = run(app, Some(folder), None, &["rev-parse", "--verify", "FETCH_HEAD^{commit}"])?;
    Ok(commit.trim().to_string())
}

/// Git's fingerprint of one folder in a commit. `None` when there is no such
/// folder. An empty `subpath` means the whole repository.
pub(crate) fn tree_id(
    app: &App,
    folder: &Path,
    commit: &str,
    subpath: &str,
) -> Result<Option<String>> {
    if subpath.is_empty() {
        let id = run(app, Some(folder), None, &["rev-parse", &format!("{commit}^{{tree}}")])?;
        return Ok(Some(id.trim().to_string()));
    }
    let text =
        run(app, Some(folder), None, &["ls-tree", "--full-tree", "-d", commit, "--", subpath])?;
    // A line looks like `040000 tree <id>` and then the path.
    let mut words = text.split_whitespace().skip(1);
    Ok(match (words.next(), words.next()) {
        (Some("tree"), Some(id)) => Some(id.to_string()),
        _ => None,
    })
}

/// The paths of all files in a commit.
pub(crate) fn file_names(app: &App, folder: &Path, commit: &str) -> Result<Vec<String>> {
    // `-z` separates the names with a zero, so no name needs quotes.
    let text = run(
        app,
        Some(folder),
        None,
        &["ls-tree", "--full-tree", "-r", "-z", "--name-only", commit],
    )?;
    Ok(text.split('\0').filter(|name| !name.is_empty()).map(str::to_string).collect())
}

/// Runs Git and returns what it printed.
fn run(
    app: &App,
    folder: Option<&Path>,
    address: Option<&Address>,
    arguments: &[&str],
) -> Result<String> {
    let mut command = prepare(app, address)?;
    command.args(arguments);
    if let Some(folder) = folder {
        command.current_dir(folder);
    }
    let output = run_with_timeout(command, TIMEOUT)?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(explain(&String::from_utf8_lossy(&output.stderr)))
}

fn prepare(app: &App, address: Option<&Address>) -> Result<Command> {
    let no_hooks = app.data.join("cache").join("no-hooks");
    fs::create_dir_all(&no_hooks).map_err(|error| Error::io(&no_hooks, error))?;

    let mut command = Command::new("git");
    // Set when we were started by Git itself. They would point it elsewhere.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY"] {
        command.env_remove(name);
    }
    let protocols =
        if local_repositories_allowed() { "https:ssh:git:file" } else { "https:ssh:git" };
    command
        .env("GIT_ALLOW_PROTOCOL", protocols)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_LFS_SKIP_SMUDGE", "1")
        .env("GIT_LITERAL_PATHSPECS", "1")
        // `explain` looks for English words.
        .env("LC_ALL", "C");

    let mut settings = vec![
        ("core.hooksPath".to_string(), no_hooks.to_string_lossy().into_owned()),
        ("core.fsmonitor".into(), "false".into()),
        ("submodule.recurse".into(), "false".into()),
        // Windows would change line endings, and then every file looks edited.
        ("core.autocrlf".into(), "false".into()),
        ("core.longpaths".into(), "true".into()),
    ];
    if let Some(proxy) = app.setting("proxy")?.filter(|proxy| !proxy.is_empty()) {
        settings.push(("http.proxy".into(), proxy));
    }
    settings.extend(address.and_then(login_setting));

    // Other users can see the arguments of a program but not its environment.
    // Settings may hold a password, so they go into the environment.
    command.env("GIT_CONFIG_COUNT", settings.len().to_string());
    for (index, (key, value)) in settings.iter().enumerate() {
        command.env(format!("GIT_CONFIG_KEY_{index}"), key);
        command.env(format!("GIT_CONFIG_VALUE_{index}"), value);
    }
    Ok(command)
}

/// Tells Git to add the password itself when it connects.
fn login_setting(address: &Address) -> Option<(String, String)> {
    let login = &address.login.as_ref()?.0;
    let server = address.url.strip_prefix("https://")?.split('/').next()?;
    Some((format!("url.https://{login}@{server}/.insteadOf"), format!("https://{server}/")))
}

struct Output {
    status: ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Runs a program and stops it when it takes too long.
///
/// The output goes to temporary files. With pipes, a helper that outlives Git
/// would keep the pipe open and make us wait for it.
fn run_with_timeout(mut command: Command, timeout: Duration) -> Result<Output> {
    let failed = |error: io::Error| Error::new(Code::Git, format!("Git could not run: {error}"));
    let mut stdout = tempfile::tempfile().map_err(failed)?;
    let mut stderr = tempfile::tempfile().map_err(failed)?;
    command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().map_err(failed)?)
        .stderr(stderr.try_clone().map_err(failed)?);
    hide_window(&mut command);

    let mut child = command.spawn().map_err(|error| match error.kind() {
        io::ErrorKind::NotFound => Error::new(
            Code::Git,
            "Git is not installed. Get it from https://git-scm.com and try again.",
        ),
        _ => failed(error),
    })?;
    let status = wait(&mut child, timeout).map_err(failed)?.ok_or_else(|| {
        Error::new(Code::Network, "The repository took too long to answer. Please try again.")
    })?;
    Ok(Output {
        status,
        stdout: read_back(&mut stdout).map_err(failed)?,
        stderr: read_back(&mut stderr).map_err(failed)?,
    })
}

/// Returns `None` when the time was up and the program was stopped.
fn wait(child: &mut Child, timeout: Duration) -> io::Result<Option<ExitStatus>> {
    let end = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= end {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(Duration::from_millis(20));
    }
}

fn read_back(file: &mut fs::File) -> io::Result<Vec<u8>> {
    file.rewind()?;
    let mut bytes = Vec::new();
    file.take(MAX_OUTPUT).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Without this, Windows shows a black window for a moment.
fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// Turns Git's messages into a sentence that helps.
fn explain(stderr: &str) -> Error {
    let has = |parts: &[&str]| parts.iter().any(|part| stderr.contains(part));
    let (code, message) = if has(&[
        "could not read Username",
        "could not read Password",
        "Authentication failed",
        "Permission denied",
        "Repository not found",
        "not found",
        "does not appear to be a git repository",
        "returned error: 403",
    ]) {
        (Code::Git, "The repository does not exist, or you need to sign in to it with Git first.")
    } else if has(&["Host key verification failed"]) {
        (Code::Git, "This server is new to SSH. Connect to it once with ssh, then try again.")
    } else if has(&["not allowed"]) {
        (Code::Git, "Git refused this kind of address. Use https or ssh.")
    } else if has(&["Could not resolve", "unable to access", "Connection", "timed out", "Network"])
    {
        (Code::Network, "Could not reach the repository. Check your internet connection.")
    } else {
        (Code::Git, "Git could not do this.")
    };
    let last_line = stderr.lines().rev().find(|line| !line.trim().is_empty());
    Error::new(code, message).with_details(last_line.map(hide_logins))
}

/// Removes `user:password@` from any address in the text.
fn hide_logins(text: &str) -> String {
    static LOGIN: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"://[^/\s]*@").expect("the pattern is valid"));
    let clean = LOGIN.replace_all(text, "://");
    clean.chars().filter(|c| !c.is_control()).take(300).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refs(names: &[&str]) -> Vec<RemoteRef> {
        names
            .iter()
            .map(|name| RemoteRef { name: name.to_string(), commit: format!("commit of {name}") })
            .collect()
    }

    #[test]
    fn a_branch_name_with_a_slash_is_found() {
        let refs = refs(&["refs/heads/main", "refs/heads/feature/new", "refs/tags/v1"]);
        let split = |tree| split_with_refs(&refs, tree);
        assert_eq!(split("main"), Some(("main".into(), "".into())));
        assert_eq!(split("main/skills/pdf/"), Some(("main".into(), "skills/pdf".into())));
        assert_eq!(split("feature/new/pdf"), Some(("feature/new".into(), "pdf".into())));
        assert_eq!(split("v1/pdf"), Some(("v1".into(), "pdf".into())));
        assert_eq!(split("gone/pdf"), None);
    }

    #[test]
    fn a_tag_with_a_message_leads_to_its_commit() {
        let refs = refs(&["refs/tags/v1", "refs/tags/v1^{}"]);
        assert_eq!(pick(&refs, "v1").unwrap().commit, "commit of refs/tags/v1^{}");
    }

    #[test]
    fn errors_are_plain_and_hold_no_password() {
        let error =
            explain("fatal: unable to access 'https://me:pw@x.org/': Could not resolve host");
        assert_eq!(error.code, Code::Network);
        assert!(!error.to_string().contains("pw"));
        assert_eq!(explain("remote: Repository not found.").code, Code::Git);
        // `@` in a password must not leave half of it behind.
        assert!(!hide_logins("https://me:p@ss@x.org/a").contains("ss"));
    }

    #[test]
    fn a_password_reaches_git_but_not_its_arguments() {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(home.path()).unwrap();
        let request = super::super::parse("https://me:hunter2@example.com/a/b").unwrap();
        let super::super::Request::Git(request) = request else { panic!("not a repository") };
        // This prints the address Git would use, without connecting.
        let arguments = ["ls-remote", "--get-url", "--", &request.address.url];
        assert!(!arguments.concat().contains("hunter2"));
        let used = run(&app, None, Some(&request.address), &arguments).unwrap();
        assert_eq!(used.trim(), "https://me:hunter2@example.com/a/b");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_hangs_is_stopped() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let start = Instant::now();
        let error = run_with_timeout(command, Duration::from_millis(100)).err().unwrap();
        assert_eq!(error.code, Code::Network);
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn a_missing_program_is_explained() {
        let command = Command::new("no-such-program-here");
        let error = run_with_timeout(command, Duration::from_secs(1)).err().unwrap();
        assert!(error.message.contains("not installed"));
    }
}
