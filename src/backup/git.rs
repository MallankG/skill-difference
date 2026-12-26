//! Runs the installed `git` program, so the person's own sign-in works.
//!
//! Skills in a repository are untrusted. They are compared by Git's own
//! fingerprints ("tree ids") and unpacked only into temporary folders.

use std::ffi::OsString;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::app::App;
use crate::error::{Code, Error, Result};
use crate::mcp::secrets::mask_text;

/// Long enough for a big first backup on a slow connection.
const TIME_LIMIT: Duration = Duration::from_secs(300);
/// Git answers are lists of names. More than this is not a normal answer.
const MAX_ANSWER: u64 = 64 * 1024 * 1024;
/// The newest commit of the repository on the internet, as we last saw it.
const TIP: &str = "refs/remotes/backup/tip";
/// Copies made before `restore`. They never leave this computer.
const SNAPSHOTS: &str = "refs/snapshots";

/// Set by Git itself when it runs a program. They would point our commands at
/// some other repository.
const FOREIGN_SETTINGS: [&str; 8] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_PREFIX",
];

/// One line of `git ls-tree`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub mode: String,
    /// blob (a file), tree (a folder) or commit (another repository).
    pub kind: String,
    pub id: String,
    pub name: String,
}

impl Entry {
    pub fn folder(name: &str, id: &str) -> Self {
        Self::new("040000", "tree", name, id)
    }

    pub fn file(name: &str, id: &str) -> Self {
        Self::new("100644", "blob", name, id)
    }

    fn new(mode: &str, kind: &str, name: &str, id: &str) -> Self {
        let [mode, kind, name, id] = [mode, kind, name, id].map(str::to_string);
        Self { mode, kind, id, name }
    }
}

pub struct Commit {
    pub id: String,
    pub at: String,
    pub device: String,
    pub message: String,
}

pub enum Pushed {
    Done,
    /// Another computer was faster. Fetch and merge again.
    Rejected,
}

pub struct Git {
    /// Holds the repository and our temporary folders.
    folder: PathBuf,
    proxy: Option<String>,
}

/// What one command needs besides its arguments.
#[derive(Default)]
struct Extra<'a> {
    input: &'a [u8],
    index: Option<&'a Path>,
    work_tree: Option<&'a Path>,
    device: Option<&'a str>,
    network: bool,
}

struct Answer {
    ok: bool,
    output: Vec<u8>,
    problem: String,
}

impl Git {
    /// Opens our repository and creates it the first time.
    pub fn open(app: &App) -> Result<Self> {
        let folder = app.data.join("backup");
        fs::create_dir_all(&folder).map_err(|error| Error::io(&folder, error))?;
        let proxy = app.setting("proxy")?.filter(|proxy| !proxy.is_empty());
        let git = Self { folder, proxy };
        if !git.repository().join("HEAD").exists() {
            git.run(&["init", "--quiet", "--bare"])?;
        }
        // Files must stay byte for byte, whatever .gitattributes says. This
        // place wins over every .gitattributes file in a skill.
        let attributes = git.repository().join("info/attributes");
        let rule = b"* -text -eol -ident -filter -working-tree-encoding\n";
        crate::files::write_file(&attributes, rule)?;
        Ok(git)
    }

    fn repository(&self) -> PathBuf {
        self.folder.join("repo.git")
    }

    /// A temporary folder on the same disk as the repository.
    pub fn temporary_folder(&self) -> Result<tempfile::TempDir> {
        tempfile::Builder::new()
            .prefix("work-")
            .tempdir_in(&self.folder)
            .map_err(|error| Error::io(&self.folder, error))
    }

    /// Clears our temporary folders after a crash. Call it only while holding
    /// the backup lock, so no other backup is using them.
    pub fn remove_leftovers(&self) -> Result<()> {
        for path in crate::files::entries(&self.folder)? {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name.starts_with("work-") && path.is_dir() && !crate::files::is_link(&path) {
                fs::remove_dir_all(&path).map_err(|error| Error::io(&path, error))?;
            }
        }
        Ok(())
    }

    /// Checks that the repository can be reached. Returns its main branch.
    pub fn main_branch(&self, url: &str) -> Result<Option<String>> {
        let answer = self.ask_network(&["ls-remote", "--symref", "--", url, "HEAD"])?;
        let line = answer.lines().find_map(|line| line.strip_prefix("ref: refs/heads/"));
        Ok(line.and_then(|line| line.split('\t').next()).map(str::to_string))
    }

    /// Downloads the branch and returns its newest commit. `None` when the
    /// repository does not have the branch yet.
    pub fn fetch(&self, url: &str, branch: &str) -> Result<Option<String>> {
        let branch = format!("refs/heads/{branch}");
        if self.ask_network(&["ls-remote", "--", url, &branch])?.trim().is_empty() {
            self.forget_tip()?;
            return Ok(None);
        }
        let change = format!("+{branch}:{TIP}");
        self.ask_network(&[
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            "--",
            url,
            &change,
        ])?;
        self.tip()
    }

    /// Never forces, so it cannot remove another computer's backup.
    pub fn push(&self, url: &str, branch: &str, commit: &str) -> Result<Pushed> {
        let change = format!("{commit}:refs/heads/{branch}");
        let args = ["push", "--porcelain", "--no-verify", "--", url, &change];
        let answer = self.start(&args, &Extra { network: true, ..Extra::default() })?;
        if answer.ok {
            self.run(&["update-ref", TIP, commit])?;
            return Ok(Pushed::Done);
        }
        let output = String::from_utf8_lossy(&answer.output);
        let details = format!("{output}\n{}", answer.problem);
        let behind = ["[rejected]", "fetch first", "non-fast-forward", "cannot lock ref"];
        if behind.iter().any(|text| details.contains(text)) {
            return Ok(Pushed::Rejected);
        }
        Err(explain(&answer.problem))
    }

    /// The newest commit we know without asking the network.
    pub fn tip(&self) -> Result<Option<String>> {
        let args = ["rev-parse", "--verify", "--quiet", TIP];
        let answer = self.start(&args, &Extra::default())?;
        let id = String::from_utf8_lossy(&answer.output).trim().to_string();
        Ok(Some(id).filter(|id| answer.ok && !id.is_empty()))
    }

    pub fn forget_tip(&self) -> Result<()> {
        self.run(&["update-ref", "-d", TIP]).map(drop)
    }

    /// True when `new` has `old` in its history, so everything that is missing
    /// in `new` was removed on purpose.
    pub fn continues(&self, old: Option<&str>, new: Option<&str>) -> Result<bool> {
        let (Some(old), Some(new)) = (old, new) else { return Ok(false) };
        // Also fails when we do not have the old commit, which means no as well.
        let args = ["merge-base", "--is-ancestor", old, new];
        Ok(self.start(&args, &Extra::default())?.ok)
    }

    /// Lists one folder. `place` is a commit or tree id, or `id:path`.
    pub fn list(&self, place: &str) -> Result<Vec<Entry>> {
        let output = self.run(&["ls-tree", "-z", place])?;
        let output = text(output)?;
        output.split_terminator('\0').map(read_entry).collect()
    }

    /// Every file in a tree with its mode, kind and size.
    pub fn list_files(&self, tree: &str) -> Result<Vec<(Entry, u64)>> {
        let output = text(self.run(&["ls-tree", "-r", "-l", "-z", tree])?)?;
        let read = |line: &str| {
            let mut entry = read_entry(line)?;
            // With -l the size is a fourth column.
            let (id, size) = entry.id.split_once(' ').ok_or_else(strange_answer)?;
            let size = size.trim().parse().unwrap_or(0);
            entry.id = id.to_string();
            Ok((entry, size))
        };
        output.split_terminator('\0').map(read).collect()
    }

    /// Makes a folder in the repository from its entries.
    pub fn make_tree(&self, entries: &[Entry]) -> Result<String> {
        let mut input = String::new();
        for Entry { mode, kind, id, name } in entries {
            input.push_str(&format!("{mode} {kind} {id}\t{name}\0"));
        }
        let extra = Extra { input: input.as_bytes(), ..Extra::default() };
        self.id(&["mktree", "-z"], &extra)
    }

    pub fn store_file(&self, content: &[u8]) -> Result<String> {
        self.id(&["hash-object", "-w", "--stdin"], &Extra { input: content, ..Extra::default() })
    }

    /// The content of a small file, or an error when it is bigger than `limit`.
    pub fn read_file(&self, id: &str, limit: usize) -> Result<Vec<u8>> {
        let size = text(self.run(&["cat-file", "-s", id])?)?;
        if size.trim().parse::<usize>().map_or(true, |size| size > limit) {
            return Err(Error::new(Code::Git, "A file in the backup is too big to read."));
        }
        self.run(&["cat-file", "blob", id])
    }

    /// Stores a folder. `like` is an older version of it: on Windows, Git takes
    /// from there which files are programs.
    pub fn store_folder(&self, folder: &Path, like: Option<&str>) -> Result<String> {
        let temporary = self.temporary_folder()?;
        let index = temporary.path().join("index");
        let extra = || Extra { index: Some(&index), work_tree: Some(folder), ..Extra::default() };
        self.run_with(&["read-tree", like.unwrap_or("--empty")], &extra())?;
        // --force also stores files that a skill's .gitignore names.
        self.run_with(&["add", "--all", "--force", "--", "."], &extra())?;
        self.id(&["write-tree"], &extra())
    }

    /// Writes a tree's files into the empty folder `to`.
    pub fn unpack(&self, tree: &str, to: &Path) -> Result<()> {
        let temporary = self.temporary_folder()?;
        let index = temporary.path().join("index");
        let extra = || Extra { index: Some(&index), work_tree: Some(to), ..Extra::default() };
        self.run_with(&["read-tree", tree], &extra())?;
        self.run_with(&["checkout-index", "--all", "--quiet"], &extra())?;
        Ok(())
    }

    pub fn commit(
        &self,
        tree: &str,
        parent: Option<&str>,
        device: &str,
        message: &str,
    ) -> Result<String> {
        let mut args = vec!["commit-tree", "--no-gpg-sign", "-m", message];
        if let Some(parent) = parent {
            args.extend(["-p", parent]);
        }
        args.push(tree);
        self.id(&args, &Extra { device: Some(device), ..Extra::default() })
    }

    /// Keeps a commit that is only for this computer.
    pub fn keep_snapshot(&self, commit: &str) -> Result<()> {
        self.run(&["update-ref", &format!("{SNAPSHOTS}/{commit}"), commit]).map(drop)
    }

    /// The newest commits first, together with the copies made by `restore`.
    pub fn history(&self) -> Result<Vec<Commit>> {
        let refs = text(self.run(&["for-each-ref", "--format=%(refname)", TIP, SNAPSHOTS])?)?;
        if refs.trim().is_empty() {
            return Ok(Vec::new());
        }
        let mut args = vec![
            "log",
            "--max-count=200",
            "--date-order",
            "--no-show-signature",
            "--format=%H%x1f%cI%x1f%an%x1f%s%x1e",
        ];
        args.extend(refs.lines());
        args.push("--");
        let output = self.run(&args)?;
        // Another program may have written a commit in an old text encoding.
        let output = String::from_utf8_lossy(&output);
        let read = |line: &str| {
            let mut fields = line.trim().splitn(4, '\x1f').map(str::to_string);
            Some(Commit {
                id: fields.next().filter(|id| !id.is_empty())?,
                at: fields.next()?,
                device: fields.next()?,
                message: fields.next()?,
            })
        };
        Ok(output.split('\x1e').filter_map(read).collect())
    }

    fn id(&self, args: &[&str], extra: &Extra) -> Result<String> {
        Ok(text(self.run_with(args, extra)?)?.trim().to_string())
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        self.run_with(args, &Extra::default())
    }

    fn ask_network(&self, args: &[&str]) -> Result<String> {
        text(self.run_with(args, &Extra { network: true, ..Extra::default() })?)
    }

    fn run_with(&self, args: &[&str], extra: &Extra) -> Result<Vec<u8>> {
        let answer = self.start(args, extra)?;
        if answer.ok { Ok(answer.output) } else { Err(explain(&answer.problem)) }
    }

    fn start(&self, args: &[&str], extra: &Extra) -> Result<Answer> {
        let mut command = self.command(extra);
        command.args(args);
        if extra.network && self.uses_plain_ssh() {
            // Without this, SSH would wait for a password that nobody can type.
            command.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
        }
        run_with_limit(command, extra.input, TIME_LIMIT)
    }

    /// `git` with settings that keep it from running or changing anything else.
    fn command(&self, extra: &Extra) -> Command {
        let mut command = Command::new("git");
        for name in FOREIGN_SETTINGS {
            command.env_remove(name);
        }
        command
            .env("GIT_DIR", self.repository())
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_LITERAL_PATHSPECS", "1")
            // English messages, so `explain` can recognize them.
            .env("LC_ALL", "C")
            .current_dir(&self.folder);
        let no_hooks = self.folder.join("no-hooks");
        let mut hooks = OsString::from("core.hooksPath=");
        hooks.push(&no_hooks);
        command.arg("-c").arg(hooks);
        for setting in [
            "core.autocrlf=false",
            "core.safecrlf=false",
            "core.fsmonitor=false",
            "core.protectNTFS=true",
            "core.protectHFS=true",
            "core.quotePath=false",
            "core.longPaths=true",
            "gc.auto=0",
            "maintenance.auto=false",
            "push.gpgSign=false",
            "push.recurseSubmodules=no",
            "log.showSignature=false",
            "transfer.fsckObjects=true",
            "protocol.allow=never",
            "protocol.https.allow=always",
            "protocol.ssh.allow=always",
            // Tests use folders as repositories.
            #[cfg(test)]
            "protocol.file.allow=always",
        ] {
            command.args(["-c", setting]);
        }
        if let Some(index) = extra.index {
            command.env("GIT_INDEX_FILE", index);
        }
        if let Some(work_tree) = extra.work_tree {
            command.env("GIT_WORK_TREE", work_tree).current_dir(work_tree);
        }
        if let Some(device) = extra.device {
            for who in ["AUTHOR", "COMMITTER"] {
                command.env(format!("GIT_{who}_NAME"), device);
                command.env(format!("GIT_{who}_EMAIL"), "backup@skill-difference.invalid");
            }
        }
        // In the environment, because everyone can see a program's arguments.
        if let Some(proxy) = &self.proxy {
            command.env("https_proxy", proxy);
        }
        command
    }

    /// False when the person set up their own SSH command. We leave that alone.
    fn uses_plain_ssh(&self) -> bool {
        let own =
            ["GIT_SSH_COMMAND", "GIT_SSH"].iter().any(|name| std::env::var_os(name).is_some());
        let mut command = self.command(&Extra::default());
        command.args(["config", "--get", "core.sshCommand"]);
        let set = run_with_limit(command, &[], TIME_LIMIT).is_ok_and(|answer| answer.ok);
        !own && !set
    }
}

fn read_entry(line: &str) -> Result<Entry> {
    let (about, name) = line.split_once('\t').ok_or_else(strange_answer)?;
    let mut fields = about.splitn(3, ' ');
    match (fields.next(), fields.next(), fields.next()) {
        (Some(mode), Some(kind), Some(id)) => Ok(Entry::new(mode, kind, name, id)),
        _ => Err(strange_answer()),
    }
}

fn text(bytes: Vec<u8>) -> Result<String> {
    String::from_utf8(bytes)
        .map_err(|_| Error::new(Code::Git, "The backup has a file name that is not normal text."))
}

fn strange_answer() -> Error {
    Error::new(Code::Git, "Git gave an answer that could not be understood.")
}

/// Turns Git's words into a sentence for the person. Git's own first line is
/// added as a detail, without passwords.
fn explain(problem: &str) -> Error {
    let lower = problem.to_lowercase();
    let has = |texts: &[&str]| texts.iter().any(|text| lower.contains(text));
    let (code, message) = if has(&[
        "authentication failed",
        "could not read username",
        "could not read password",
        "permission denied",
        "terminal prompts disabled",
        "error: 403",
    ]) {
        (Code::Git, "Git could not sign in. Check that `git push` works for this repository.")
    } else if has(&["not found", "does not exist", "does not appear to be a git repository"]) {
        (Code::Git, "Git could not find this repository. Check the address and your access.")
    } else if has(&["host key verification failed"]) {
        (Code::Git, "SSH does not know this server yet. Connect to it once in a terminal.")
    } else if has(&["could not resolve", "unable to access", "failed to connect", "timed out"]) {
        (Code::Network, "Git could not reach the server. Check your internet connection.")
    } else {
        (Code::Git, "Git could not finish the backup.")
    };
    let first = problem.lines().map(str::trim).find(|line| !line.is_empty());
    let detail = first.map(|line| mask_text(line, None).chars().take(300).collect::<String>());
    Error::new(code, message).with_details(detail)
}

/// Runs a command and stops it when it takes too long.
fn run_with_limit(mut command: Command, input: &[u8], limit: Duration) -> Result<Answer> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| match error.kind() {
        ErrorKind::NotFound => Error::new(
            Code::Unsupported,
            "Backup needs Git. Install it from https://git-scm.com and try again.",
        ),
        _ => Error::new(Code::Git, format!("Git could not start: {error}")),
    })?;

    // Reading and writing at the same time, or a full pipe would block Git.
    let output = read_in_background(child.stdout.take());
    let problem = read_in_background(child.stderr.take());
    if let Some(mut stdin) = child.stdin.take() {
        let input = input.to_vec();
        // Git may stop reading early. Its own message says why.
        thread::spawn(move || drop(stdin.write_all(&input)));
    }

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() < limit => thread::sleep(Duration::from_millis(5)),
            _ => {
                stop(&mut child);
                return Err(Error::new(Code::Network, "Git took too long and was stopped."));
            }
        }
    };
    // A helper that Git left running could keep the pipe open.
    let patience = Duration::from_secs(10);
    let output = output.recv_timeout(patience).map_err(|_| strange_answer())?;
    let problem = problem.recv_timeout(patience).unwrap_or_default();
    let problem = String::from_utf8_lossy(&problem).into_owned();
    Ok(Answer { ok: status.success(), output, problem })
}

fn read_in_background<R: Read + Send + 'static>(pipe: Option<R>) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(pipe) = pipe {
            // On an error we keep what we have. Git's exit status tells the rest.
            let _ = pipe.take(MAX_ANSWER).read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    receiver
}

/// Stops Git itself. The programs it started, such as `ssh`, notice that Git is
/// gone and end on their own. We do not use the `kill` program to stop them:
/// some versions misread a process group and stop every program instead.
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_slow_program_is_stopped() {
        let mut command = Command::new("sleep");
        command.arg("30");
        let start = Instant::now();
        let error = run_with_limit(command, &[], Duration::from_millis(100)).err().unwrap();
        assert!(error.message.contains("too long") && start.elapsed().as_secs() < 10);
    }

    #[test]
    fn errors_are_plain_and_hide_passwords() {
        let error = explain("fatal: Authentication failed for 'https://me:pw@a.b/c'\nmore");
        assert!(error.message.contains("sign in"));
        assert!(!error.to_string().contains("pw@"), "{error}");
    }
}
