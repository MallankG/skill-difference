//! A small Git repository in a temporary folder, used instead of a real server.

use std::fs;
use std::path::Path;
use std::process::Command;

use skill_difference::sources::allow_local_repositories_for_tests;
use tempfile::TempDir;

pub struct Repo {
    work: TempDir,
}

impl Repo {
    pub fn new() -> Self {
        allow_local_repositories_for_tests();
        let repo = Self { work: tempfile::tempdir().unwrap() };
        repo.git(&["init", "--quiet", "--initial-branch=main", "work"], repo.work.path());
        repo.git(
            &["init", "--quiet", "--bare", "--initial-branch=main", "server"],
            repo.work.path(),
        );
        repo
    }

    /// The address of the server side.
    pub fn url(&self) -> String {
        let path = self.work.path().join("server").display().to_string().replace('\\', "/");
        format!("file:///{}", path.trim_start_matches('/'))
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.work.path().join("work").join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn skill(&self, folder: &str) {
        let name = folder.rsplit('/').next().unwrap();
        self.write(
            &format!("{folder}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: Test\n---\nHello\n"),
        );
    }

    #[allow(dead_code)]
    pub fn remove(&self, name: &str) {
        fs::remove_dir_all(self.work.path().join("work").join(name)).unwrap();
    }

    /// Commits everything, sends it to the server and returns the commit.
    pub fn push(&self, branch: &str) -> String {
        let work = self.work.path().join("work");
        self.git(&["checkout", "--quiet", "-B", branch], &work);
        self.git(&["add", "--all"], &work);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", "test"], &work);
        self.git(&["push", "--quiet", "../server", branch], &work);
        self.git(&["rev-parse", "HEAD"], &work)
    }

    fn git(&self, arguments: &[&str], folder: &Path) -> String {
        let output = Command::new("git")
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .args(arguments)
            .current_dir(folder)
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }
}
