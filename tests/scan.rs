//! Runs the scanner on made-up home folders.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use skill_difference::agents::built_in;
use skill_difference::metadata::Problem;
use skill_difference::scan::{Report, Skill, scan};
use tempfile::TempDir;

fn add_skill(home: &Path, folder: &str) {
    let folder = home.join(folder);
    let name = folder.file_name().unwrap().to_str().unwrap().to_string();
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Test skill\n---\n"),
    )
    .unwrap();
}

fn find<'a>(report: &'a Report, name: &str) -> &'a Skill {
    let matches: Vec<_> = report.skills.iter().filter(|skill| skill.name == name).collect();
    assert_eq!(matches.len(), 1, "expected one skill called {name}");
    matches[0]
}

#[test]
fn an_empty_home_has_no_skills() {
    let home = TempDir::new().unwrap();
    let report = scan(home.path(), &built_in());
    assert!(report.skills.is_empty());
    assert!(report.installed_agents.is_empty());
    assert!(report.unreadable_folders.is_empty());
}

#[test]
fn finds_a_skill_for_each_of_the_59_agents() {
    for agent in built_in() {
        let home = TempDir::new().unwrap();
        fs::create_dir_all(home.path().join(&agent.detect[0])).unwrap();
        add_skill(home.path(), &format!("{}/example", agent.skills_dir));

        let report = scan(home.path(), &built_in());
        let skill = find(&report, "example");
        assert!(skill.agents.contains(&agent.id), "{} was not matched", agent.id);
        assert!(skill.problems.is_empty());
    }
}

#[test]
fn a_shared_folder_names_every_installed_agent_that_reads_it() {
    let home = TempDir::new().unwrap();
    for folder in [".codex", ".warp", ".claude"] {
        fs::create_dir(home.path().join(folder)).unwrap();
    }
    add_skill(home.path(), ".agents/skills/shared");

    let report = scan(home.path(), &built_in());
    let skill = find(&report, "shared");
    assert_eq!(skill.agents, ["codex", "warp"]);
    assert_eq!(skill.locations.len(), 1);
}

#[test]
fn skills_left_by_an_uninstalled_agent_are_still_listed() {
    let home = TempDir::new().unwrap();
    add_skill(home.path(), ".agents/skills/orphan");
    let report = scan(home.path(), &built_in());
    assert!(find(&report, "orphan").agents.is_empty());
}

#[test]
fn looks_inside_groups_but_not_inside_skills() {
    let home = TempDir::new().unwrap();
    add_skill(home.path(), ".claude/skills/synced/from-account");
    add_skill(home.path(), ".claude/skills/outer");
    add_skill(home.path(), ".claude/skills/outer/examples/inner");
    add_skill(home.path(), ".claude/skills/a/b/too-deep");
    add_skill(home.path(), ".hermes/skills/a/b/deep");

    let report = scan(home.path(), &built_in());
    let names: Vec<_> = report.skills.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["deep", "from-account", "outer"]);
}

#[test]
fn copies_are_listed_separately() {
    let home = TempDir::new().unwrap();
    add_skill(home.path(), ".claude/skills/pdf");
    add_skill(home.path(), ".codex/skills/pdf");
    let report = scan(home.path(), &built_in());
    assert_eq!(report.skills.len(), 2);
}

#[test]
fn a_skill_with_no_header_uses_its_folder_name() {
    let home = TempDir::new().unwrap();
    let folder = home.path().join(".claude/skills/plain");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("SKILL.md"), "# Hello").unwrap();
    let report = scan(home.path(), &built_in());
    assert_eq!(find(&report, "plain").problems, [Problem::MissingHeader]);
}

#[cfg(unix)]
mod links {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_linked_skill_is_listed_once_with_both_places() {
        let home = TempDir::new().unwrap();
        add_skill(home.path(), ".claude/skills/pdf");
        fs::create_dir_all(home.path().join(".codex/skills")).unwrap();
        symlink(home.path().join(".claude/skills/pdf"), home.path().join(".codex/skills/pdf"))
            .unwrap();

        let report = scan(home.path(), &built_in());
        let skill = find(&report, "pdf");
        assert_eq!(skill.agents, ["claude-code", "codex"]);
        assert_eq!(skill.locations.len(), 2);
        assert_eq!(skill.locations.iter().filter(|place| place.is_link).count(), 1);
    }

    #[test]
    fn broken_links_and_loops_do_not_stop_the_scan() {
        let home = TempDir::new().unwrap();
        add_skill(home.path(), ".hermes/skills/good");
        let skills = home.path().join(".hermes/skills");
        symlink("/nowhere/at/all", skills.join("gone")).unwrap();
        symlink(&skills, skills.join("loop")).unwrap();

        let report = scan(home.path(), &built_in());
        assert_eq!(report.skills.len(), 2);
        assert_eq!(find(&report, "gone").problems, [Problem::BrokenLink]);
        assert!(find(&report, "good").problems.is_empty());
    }
}

/// Every file and folder with its content, to compare before and after.
fn snapshot(folder: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(snapshot(&path));
            found.insert(path, None);
        } else {
            let content = fs::read(&path).unwrap();
            found.insert(path, Some(content));
        }
    }
    found
}

#[test]
fn scanning_changes_nothing() {
    let home = TempDir::new().unwrap();
    add_skill(home.path(), ".claude/skills/pdf");
    add_skill(home.path(), ".agents/skills/shared");
    let before = snapshot(home.path());
    scan(home.path(), &built_in());
    assert_eq!(before, snapshot(home.path()));
}
