//! Runs whole backups between two made-up computers and a local repository.
//!
//! These tests live here and not in `tests/`, because only code compiled for
//! unit tests accepts a folder as a repository address.

use std::process::Command;

use rusqlite::params;
use tempfile::TempDir;

use super::*;

/// One computer with a simple library: a folder and its database rows.
struct Computer {
    _home: TempDir,
    app: App,
}

impl Shelf for Computer {
    fn skills(&self) -> Result<Vec<(String, PathBuf)>> {
        let slugs = Labels::read(&self.app)?.skills.into_keys();
        Ok(slugs.map(|slug| (slug.clone(), self.path(&slug))).collect())
    }

    fn add(&self, slug: &str, from: &Path, source: Source) -> Result<()> {
        // The real library takes this lock too. A backup that still held it
        // would wait forever here.
        let _lock = self.app.write_lock()?;
        files::copy_folder(from, &self.path(slug))?;
        self.app.db().execute(
            "INSERT INTO library (slug, content_hash, source_kind, source_url, created_at, updated_at)
             VALUES (?1, '', 'git', ?2, '', '')",
            params![slug, source.url],
        )?;
        Ok(())
    }

    fn replace(&self, slug: &str, from: &Path, _source: Source) -> Result<()> {
        let _lock = self.app.write_lock()?;
        fs::remove_dir_all(self.path(slug)).unwrap();
        files::copy_folder(from, &self.path(slug))
    }

    fn remove(&self, slug: &str) -> Result<()> {
        let _lock = self.app.write_lock()?;
        fs::remove_dir_all(self.path(slug)).unwrap();
        self.app.db().execute("DELETE FROM library WHERE slug = ?1", [slug])?;
        Ok(())
    }
}

impl Computer {
    fn new(name: &str) -> Self {
        let home = TempDir::new().unwrap();
        let app = App::open(home.path()).unwrap();
        app.set_setting("device", Some(name)).unwrap();
        Self { _home: home, app }
    }

    fn connected(name: &str, remote: &TempDir) -> Self {
        let computer = Self::new(name);
        connect(&computer.app, remote.path().to_str().unwrap(), Some("main"), false).unwrap();
        computer
    }

    fn path(&self, slug: &str) -> PathBuf {
        self.app.data.join("library").join(slug)
    }

    /// Adds or changes a skill.
    fn write(&self, slug: &str, text: &str) {
        let new = !self.path(slug).exists();
        fs::create_dir_all(self.path(slug)).unwrap();
        fs::write(self.path(slug).join("SKILL.md"), text).unwrap();
        if new {
            let sql = "INSERT INTO library (slug, content_hash, source_kind, source_url,
                       created_at, updated_at) VALUES (?1, '', 'git', 'https://a.b/c', '', '')";
            self.app.db().execute(sql, [slug]).unwrap();
        }
    }

    fn read(&self, slug: &str) -> Option<String> {
        fs::read_to_string(self.path(slug).join("SKILL.md")).ok()
    }

    fn run(&self) -> Report {
        run_with(&self.app, self).unwrap()
    }

    fn shelf_is_empty(&self) -> bool {
        self.skills().unwrap().is_empty()
    }

    fn status(&self) -> Status {
        status_of(&self.app, self).unwrap()
    }
}

fn remote() -> TempDir {
    let folder = TempDir::new().unwrap();
    git_in(folder.path(), &["init", "--quiet", "--bare", "--initial-branch=main"]);
    folder
}

fn git_in(folder: &Path, args: &[&str]) -> String {
    let who = ["-c", "user.name=Test", "-c", "user.email=test@example.com"];
    let output = Command::new("git").current_dir(folder).args(who).args(args).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

/// Two computers that both have the skills `a` and `b`.
fn two_computers() -> (TempDir, Computer, Computer) {
    let remote = remote();
    let one = Computer::connected("one", &remote);
    one.write("a", "a1");
    one.write("b", "b1");
    assert_eq!(one.run().pushed, ["a", "b"]);
    let two = Computer::connected("two", &remote);
    assert_eq!(two.run().pulled, ["a", "b"]);
    (remote, one, two)
}

#[test]
fn a_new_computer_gets_everything_and_deletes_nothing() {
    let (remote, one, two) = two_computers();
    assert_eq!(two.read("a").as_deref(), Some("a1"));
    let again = two.run();
    assert!(again.pushed.is_empty() && again.pulled.is_empty());
    assert_eq!(git_in(remote.path(), &["rev-list", "--count", "main"]), "1");
    assert_eq!(one.status().pending, 0);
    assert_eq!(two.status().pending, 0);
}

#[test]
fn changes_and_deletions_travel_both_ways() {
    let (_remote, one, two) = two_computers();
    one.write("a", "a2");
    assert_eq!(one.status().pending, 1);
    one.run();
    two.write("c", "c1");
    let report = two.run();
    assert_eq!((report.pushed, report.pulled), (vec!["c".to_string()], vec!["a".to_string()]));
    assert_eq!(two.read("a").as_deref(), Some("a2"));

    two.remove("b").unwrap();
    assert_eq!(two.run().pushed, ["b"]);
    assert_eq!(one.run().pulled, ["b", "c"]);
    assert!(one.read("b").is_none() && one.read("c").is_some());
}

#[test]
fn a_conflict_stays_until_it_is_decided() {
    for keep in [Keep::Mine, Keep::Theirs, Keep::Both] {
        let (_remote, one, two) = two_computers();
        one.write("a", "from one");
        one.run();
        two.write("a", "from two");
        for _ in 0..2 {
            assert_eq!(two.run().conflicts, ["a"]);
            assert_eq!(two.read("a").as_deref(), Some("from two"));
            assert_eq!(two.status().conflicts.len(), 1);
        }
        assert!(one.run().pulled.is_empty());

        resolve_with(&two.app, &two, "a", keep).unwrap();
        assert!(two.status().conflicts.is_empty());
        let report = two.run();
        assert!(report.conflicts.is_empty());
        one.run();
        let winner = if keep == Keep::Theirs { "from one" } else { "from two" };
        for computer in [&one, &two] {
            assert_eq!(computer.read("a").as_deref(), Some(winner));
            let copy = computer.read("a-from-backup");
            assert_eq!(copy.as_deref(), (keep == Keep::Both).then_some("from one"));
        }
    }
}

#[test]
fn a_skill_deleted_there_and_changed_here_is_a_conflict() {
    for keep in [Keep::Mine, Keep::Theirs] {
        let (_remote, one, two) = two_computers();
        one.remove("a").unwrap();
        one.run();
        two.write("a", "a2");
        assert_eq!(two.run().conflicts, ["a"]);
        let both = resolve_with(&two.app, &two, "a", Keep::Both).unwrap_err();
        assert_eq!(both.code, Code::Invalid);
        resolve_with(&two.app, &two, "a", keep).unwrap();
        two.run();
        one.run();
        let expected = (keep == Keep::Mine).then_some("a2");
        assert_eq!(one.read("a").as_deref(), expected);
        assert_eq!(two.read("a").as_deref(), expected);
    }
}

#[test]
fn deleting_every_skill_is_followed_and_nothing_comes_back() {
    let (_remote, one, two) = two_computers();
    one.remove("a").unwrap();
    one.remove("b").unwrap();
    assert_eq!(one.run().pushed, ["a", "b"]);
    assert_eq!(two.run().pulled, ["a", "b"]);
    for computer in [&one, &two, &one] {
        let report = computer.run();
        assert!(report.pushed.is_empty() && report.pulled.is_empty());
        assert!(computer.shelf_is_empty());
    }
    // A skill that is added later is a new one, not a deleted one.
    two.write("a", "again");
    two.run();
    one.run();
    assert_eq!(one.read("a").as_deref(), Some("again"));
}

/// Someone deleted the repository's branch, or made the repository again and
/// connected an empty computer first. That is not a wish to delete everything.
#[test]
fn a_repository_that_starts_again_deletes_nothing() {
    for with_new_computer in [false, true] {
        let (remote, one, two) = two_computers();
        let preset = "INSERT INTO presets VALUES ('p1', 'Daily', 'text', NULL, 1);
                      INSERT INTO skill_tags VALUES ('lib:a', 'work');";
        one.app.db().execute_batch(preset).unwrap();
        one.run();
        two.run();
        git_in(remote.path(), &["update-ref", "-d", "refs/heads/main"]);
        if with_new_computer {
            Computer::connected("three", &remote).run();
        }
        assert_eq!(one.run().pushed, ["a", "b"]);
        assert!(two.run().pulled.is_empty());
        for computer in [&one, &two] {
            assert!(computer.read("a").is_some() && computer.read("b").is_some());
            let labels = Labels::read(&computer.app).unwrap();
            assert!(labels.presets.contains_key("Daily"));
            assert!(labels.skills["a"].tags.contains("work"));
        }
    }
}

/// Uses the real library and not the simple one of these tests.
#[test]
fn the_real_library_follows_deletions_and_never_forgets_edits() {
    let (remote, one, _two) = two_computers();
    let real = Computer::connected("real", &remote);
    let shelf = Library(&real.app);
    assert_eq!(run_with(&real.app, &shelf).unwrap().pulled, ["a", "b"]);
    // Whether these files hold edits is not known, so an update has to look.
    let hash = |slug| crate::library::get(&real.app, slug).unwrap().content_hash;
    assert_eq!(hash("a"), "");

    one.write("a", "a2");
    one.remove("b").unwrap();
    one.run();
    assert_eq!(run_with(&real.app, &shelf).unwrap().pulled, ["a", "b"]);
    assert_eq!(real.read("a").as_deref(), Some("a2"));
    let versions = crate::library::versions(&real.app, "a").unwrap();
    assert_eq!(versions[0].reason, "restore");
    assert!(real.read("b").is_none());
    let trash = crate::parked::list(&real.app, crate::parked::Kind::Trash).unwrap();
    assert_eq!(trash[0].label, "b");
    assert!(run_with(&real.app, &shelf).unwrap().pushed.is_empty());
}

#[test]
fn labels_travel_without_paths_or_secrets() {
    let (remote, one, two) = two_computers();
    let app = &one.app;
    app.db()
        .execute_batch(
            "INSERT INTO skill_labels VALUES ('lib:a', 'my note', 1), ('disk:1', 'private', 0);
             INSERT INTO skill_tags VALUES ('lib:a', 'work');
             INSERT INTO presets VALUES ('p1', 'Daily', 'text', NULL, 1);
             INSERT INTO preset_skills VALUES ('p1', 'b', 1), ('p1', 'a', 2);
             UPDATE library SET source_kind = 'local', source_url = '/Users/me/x' WHERE slug = 'b';",
        )
        .unwrap();
    assert_eq!(one.status().pending, 1);
    one.run();
    let file = git_in(remote.path(), &["show", "main:skill-difference.json"]);
    assert!(file.contains("my note") && !file.contains("/Users/me") && !file.contains("private"));

    two.run();
    let labels = Labels::read(&two.app).unwrap();
    assert!(labels.skills["a"].starred && labels.skills["a"].tags.contains("work"));
    assert_eq!(labels.presets["Daily"].slugs, ["b", "a"]);
    assert!(two.run().pushed.is_empty());
    assert_eq!(git_in(remote.path(), &["rev-list", "--count", "main"]), "2");
}

#[test]
fn files_stay_byte_for_byte_and_nested_repositories_stay_out() {
    let (remote, one, two) = two_computers();
    one.write("odd", "line\r\nline\n");
    let folder = one.path("odd");
    fs::write(folder.join(".gitattributes"), "* text eol=lf ident\n").unwrap();
    fs::write(folder.join(".gitignore"), "*.log\n").unwrap();
    fs::write(folder.join("kept.log"), "$Id$\r\n").unwrap();
    git_in(&folder, &["init", "--quiet"]);
    assert!(one.run().skipped.is_empty());
    let names = git_in(remote.path(), &["ls-tree", "-r", "--name-only", "main"]);
    assert!(names.contains("skills/odd/kept.log") && !names.contains(".git/"), "{names}");

    two.run();
    let same = |file: &str| {
        assert_eq!(
            fs::read(folder.join(file)).unwrap(),
            fs::read(two.path("odd").join(file)).unwrap()
        );
    };
    ["SKILL.md", ".gitattributes", ".gitignore", "kept.log"].iter().for_each(|file| same(file));
}

#[test]
fn a_faster_computer_leads_to_another_merge() {
    let (_remote, one, two) = two_computers();
    let git = Git::open(&two.app).unwrap();
    let connection = connection(&two.app).unwrap();
    let old = read_backup(&git, git.tip().unwrap()).unwrap();
    one.write("c", "c1");
    one.run();

    two.write("d", "d1");
    let mine = read_library(&two.app, &two, &git, &old).unwrap();
    let actions = BTreeMap::from([("d".to_string(), Action::PushMine)]);
    let commit = commit_merge(&git, &mine, &old, &actions, &mine.labels, "two").unwrap().unwrap();
    let pushed = git.push(&connection.url, &connection.branch, &commit).unwrap();
    assert!(matches!(pushed, Pushed::Rejected));

    assert_eq!(two.run().pushed, ["d"]);
    assert_eq!(one.run().pulled, ["d"]);
    assert!(two.read("c").is_some());
}

#[cfg(unix)]
#[test]
fn dangerous_things_are_skipped_in_both_directions() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (remote, one, two) = two_computers();
    symlink("/etc/passwd", one.path("a").join("link")).unwrap();
    one.write("tool", "t");
    fs::write(one.path("tool").join("run.sh"), "x").unwrap();
    let program = fs::Permissions::from_mode(0o755);
    fs::set_permissions(one.path("tool").join("run.sh"), program).unwrap();
    let report = one.run();
    assert_eq!(report.skipped[0].slug, "a");
    assert_eq!(report.pushed, ["tool"]);

    // Somebody with access to the repository adds bad skills by hand.
    let work = TempDir::new().unwrap();
    git_in(work.path(), &["clone", "--quiet", remote.path().to_str().unwrap(), "."]);
    for name in ["escape", "Bad Name", "no-document"] {
        fs::create_dir(work.path().join("skills").join(name)).unwrap();
        fs::write(work.path().join("skills").join(name).join("x"), "x").unwrap();
    }
    symlink("../../../data.sqlite", work.path().join("skills/escape/SKILL.md")).unwrap();
    fs::write(work.path().join("README.md"), "hello").unwrap();
    git_in(work.path(), &["add", "--all"]);
    git_in(work.path(), &["commit", "--quiet", "-m", "bad"]);
    git_in(work.path(), &["push", "--quiet", "origin", "HEAD:main"]);

    let report = two.run();
    assert_eq!(report.pulled, ["tool"]);
    let skipped: Vec<&str> = report.skipped.iter().map(|skipped| &*skipped.slug).collect();
    assert_eq!(skipped, ["escape", "no-document"]);
    assert!(!two.path("escape").exists() && !two.path("Bad Name").exists());
    let mode = fs::metadata(two.path("tool").join("run.sh")).unwrap().permissions().mode();
    assert_eq!(mode & 0o111, 0o111);

    two.write("a", "a2");
    two.run();
    let names = git_in(remote.path(), &["ls-tree", "-r", "--name-only", "main"]);
    assert!(names.contains("README.md") && names.contains("Bad Name"));
}

#[test]
fn restore_goes_back_and_can_itself_be_undone() {
    let (_remote, one, _two) = two_computers();
    one.write("a", "a2");
    one.write("later", "new");
    one.run();
    let history = history(&one.app).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].device, "one");

    restore_with(&one.app, &one, &history[1].id).unwrap();
    assert_eq!(one.read("a").as_deref(), Some("a1"));
    assert_eq!(one.read("later").as_deref(), Some("new"));

    let history = super::history(&one.app).unwrap();
    let before = history.iter().find(|moment| moment.message.starts_with("Before")).unwrap();
    restore_with(&one.app, &one, &before.id).unwrap();
    assert_eq!(one.read("a").as_deref(), Some("a2"));

    let error = restore_with(&one.app, &one, "--help").unwrap_err();
    assert_eq!(error.code, Code::NotFound);
}

#[test]
fn a_repository_that_is_gone_gives_a_plain_error() {
    let (remote, one, _two) = two_computers();
    drop(remote);
    let error = run_with(&one.app, &one).unwrap_err();
    assert_eq!(error.code, Code::Git);
    assert_eq!(one.status().error.as_deref(), Some(&*error.message));
    assert!(one.read("a").is_some());
}

#[test]
fn hooks_and_temporary_files_do_nothing() {
    let (_remote, one, _two) = two_computers();
    let backup = one.app.data.join("backup");
    let hooks = backup.join("repo.git/hooks");
    fs::create_dir_all(&hooks).unwrap();
    for hook in ["pre-push", "reference-transaction"] {
        fs::write(hooks.join(hook), "#!/bin/sh\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(hooks.join(hook), fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    fs::create_dir_all(backup.join("work-after-a-crash/x")).unwrap();
    one.write("a", "a2");
    assert_eq!(one.run().pushed, ["a"]);
    let left: Vec<_> =
        fs::read_dir(&backup).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["repo.git"]);
}

#[test]
fn a_password_waits_until_the_person_allows_it() {
    let (remote, one, _two) = two_computers();
    let key = |end: &str| format!("Key: ghp_q7Zt2Lm9Xc4Vb8Nk1Rw6Ys3Pd5Hf0Jg{end}");
    one.write("a", &key("aB1c2D"));
    one.write("c", "c1");

    let status = one.status();
    assert_eq!((status.pending, status.held.len()), (1, 1));
    let report = one.run();
    assert_eq!(report.pushed, ["c"]);
    assert_eq!(report.skipped.len(), 1);
    assert!(report.skipped[0].secret && report.skipped[0].reason.contains("SKILL.md:1"));
    // The old content stays in the backup, and the key is nowhere.
    assert_eq!(git_in(remote.path(), &["show", "main:skills/a/SKILL.md"]), "a1");

    allow(&one.app, "a").unwrap();
    assert!(!one.app.setting("backup_allowed_secrets").unwrap().unwrap().contains("ghp_"));
    assert_eq!((one.status().pending, one.status().held.len()), (1, 0));
    assert_eq!(one.run().pushed, ["a"]);

    // Another kind of secret is asked about again.
    one.write("a", &format!("{}\nnpm_q7Zt2Lm9Xc4Vb8Nk1Rw6Ys3Pd5Hf0JgaB1c2", key("aB1c2D")));
    assert_eq!(one.status().held.len(), 1);
    assert_eq!(allow(&one.app, "nope").unwrap_err().code, Code::NotFound);
}
