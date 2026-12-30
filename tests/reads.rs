//! What the program opens. Linux can tell us with `strace`, and GitHub's Linux
//! computers have it or this test says that it was left out.

#![cfg(target_os = "linux")]

use std::fs;
use std::path::Path;
use std::process::Command;

const PRIVATE: [&str; 6] = [
    "Documents/diary.md",
    "Desktop/plan.txt",
    ".ssh/id_ed25519",
    ".aws/credentials",
    ".claude/projects/-work/talk.jsonl",
    ".codex/sessions/2026/01/01/rollout-1.jsonl",
];

fn write(home: &Path, name: &str, text: &str) {
    let path = home.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

#[test]
fn private_files_and_logs_are_not_opened() {
    if Command::new("strace").arg("-V").output().is_err() {
        eprintln!("left out: strace is not installed");
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("home");
    for name in PRIVATE {
        write(&home, name, "private");
    }
    let skill = "---\nname: pdf\ndescription: Reads PDFs\n---\n";
    write(&home, ".claude/skills/pdf/SKILL.md", skill);

    for command in
        [&["list"][..], &["doctor"], &["agents"], &["usage"], &["unused"], &["duplicates"]]
    {
        let notes = folder.path().join("opened");
        let done = Command::new("strace")
            .args(["-f", "-e", "trace=open,openat,readlink,readlinkat", "-o"])
            .arg(&notes)
            .arg(env!("CARGO_BIN_EXE_skill-difference"))
            .arg("--home")
            .arg(&home)
            .args(command)
            .output()
            .unwrap();
        let opened = fs::read_to_string(&notes).unwrap_or_default();
        if !done.status.success() && !opened.contains("SKILL.md") {
            eprintln!("left out: strace may not watch programs here");
            return;
        }
        for name in PRIVATE {
            let top = name.split('/').next().unwrap();
            let shown = if top == ".claude" { ".claude/projects" } else { top };
            let shown = if top == ".codex" { ".codex/sessions" } else { shown };
            let path = home.join(shown);
            assert!(!opened.contains(path.to_str().unwrap()), "{command:?} opened {shown}");
        }
    }
}
