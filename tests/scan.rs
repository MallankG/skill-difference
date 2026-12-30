//! Runs the scanner on made-up home folders.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use skill_difference::agents::built_in;
use skill_difference::metadata::Problem;
use skill_difference::scan::{Origin, Report, Skill, disk_id, scan, scan_projects};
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

#[test]
fn ids_are_stable_and_different_for_each_folder() {
    let home = TempDir::new().unwrap();
    add_skill(home.path(), ".claude/skills/pdf");
    add_skill(home.path(), ".codex/skills/pdf");
    let ids = |report: Report| report.skills.into_iter().map(|skill| skill.id).collect::<Vec<_>>();
    let first = ids(scan(home.path(), &built_in()));
    assert_eq!(first, ids(scan(home.path(), &built_in())));
    assert_ne!(first[0], first[1]);
    assert!(first.contains(&disk_id(&home.path().join(".claude/skills/pdf"))));
    let digits = first[0].strip_prefix("disk:").unwrap();
    assert!(digits.len() == 16 && digits.chars().all(|c| c.is_ascii_hexdigit()));
}

mod plugins {
    use serde_json::{Value, json};

    use super::*;

    fn write_json(home: &Path, file: &str, value: &Value) {
        let path = home.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, value.to_string()).unwrap();
    }

    /// Two versions are in the cache, but only `2.0` is installed.
    fn home_with_plugin() -> (TempDir, PathBuf) {
        let home = TempDir::new().unwrap();
        let plugin = ".claude/plugins/cache/market/docs-kit";
        add_skill(home.path(), &format!("{plugin}/1.0/skills/review"));
        add_skill(home.path(), &format!("{plugin}/2.0/skills/review"));
        let install = home.path().join(plugin).join("2.0");
        (home, install)
    }

    #[test]
    fn accepts_the_known_shapes_of_the_list() {
        let (home, install) = home_with_plugin();
        let entry = json!({ "scope": "user", "installPath": install, "version": "2.0" });
        for list in [
            json!({ "version": 2, "plugins": { "docs@market": [entry, entry] } }),
            json!({ "version": 1, "plugins": { "docs@market": entry } }),
            json!({ "docs@market": [entry] }),
        ] {
            write_json(home.path(), ".claude/plugins/installed_plugins.json", &list);
            let report = scan(home.path(), &built_in());
            let skill = find(&report, "review");
            assert_eq!(skill.agents, ["claude-code"]);
            assert_eq!(skill.locations.len(), 1);
            assert_eq!(skill.locations[0].origin, Origin::Plugin);
            assert_eq!(skill.locations[0].plugin.as_deref(), Some("docs"));
            assert!(skill.path.ends_with("2.0/skills/review"));
        }
    }

    #[test]
    fn uses_the_name_in_the_plugin_and_skips_switched_off_plugins() {
        let (home, install) = home_with_plugin();
        let list = json!({ "plugins": { "docs@market": [{ "installPath": install }] } });
        write_json(home.path(), ".claude/plugins/installed_plugins.json", &list);
        write_json(&install, ".claude-plugin/plugin.json", &json!({ "name": "real-name" }));
        let report = scan(home.path(), &built_in());
        let place = &find(&report, "review").locations[0];
        assert_eq!(place.plugin.as_deref(), Some("real-name"));

        let off = json!({ "enabledPlugins": { "docs@market": false } });
        write_json(home.path(), ".claude/settings.json", &off);
        assert!(scan(home.path(), &built_in()).skills.is_empty());
    }

    #[test]
    fn unknown_shapes_are_ignored() {
        let (home, _) = home_with_plugin();
        for list in [
            json!([1, 2]),
            json!({ "plugins": 7 }),
            json!({ "plugins": { "a": null, "b": [3], "c": { "installPath": 1 } } }),
            json!({ "plugins": { "a": { "installPath": "relative/path" } } }),
        ] {
            write_json(home.path(), ".claude/plugins/installed_plugins.json", &list);
            assert!(scan(home.path(), &built_in()).skills.is_empty());
        }
        fs::write(home.path().join(".claude/plugins/installed_plugins.json"), "{ half").unwrap();
        assert!(scan(home.path(), &built_in()).skills.is_empty());
    }
}

mod projects {
    use super::*;

    #[test]
    fn lists_project_and_linked_folders() {
        let folder = TempDir::new().unwrap();
        add_skill(folder.path(), "site/.claude/skills/deploy");
        add_skill(folder.path(), "shared/notes");
        let projects = [
            ("p1".to_string(), folder.path().join("site"), false),
            ("p2".to_string(), folder.path().join("shared"), true),
            ("p3".to_string(), folder.path().join("missing"), false),
        ];
        let report = scan_projects(&projects, &built_in());
        assert_eq!(report.skills.len(), 2);

        let deploy = find(&report, "deploy");
        assert_eq!(deploy.agents, ["claude-code"]);
        assert_eq!(deploy.locations[0].origin, Origin::Project);
        assert_eq!(deploy.locations[0].project_id.as_deref(), Some("p1"));

        let notes = find(&report, "notes");
        assert!(notes.agents.is_empty());
        assert_eq!(notes.locations[0].project_id.as_deref(), Some("p2"));
    }

    #[test]
    fn a_home_that_is_also_a_project_lists_nothing_twice() {
        let home = TempDir::new().unwrap();
        add_skill(home.path(), ".claude/skills/pdf");
        let mut report = scan(home.path(), &built_in());
        let project = [("p1".to_string(), home.path().to_path_buf(), false)];
        report.add(scan_projects(&project, &built_in()));
        let skill = find(&report, "pdf");
        assert_eq!(skill.locations.len(), 1);
        assert_eq!(skill.locations[0].origin, Origin::Global);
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

/// Another tool can make a skills folder for every agent it knows.
#[test]
fn a_leftover_skills_folder_is_not_an_installed_agent() {
    let home = TempDir::new().unwrap();
    for folder in [".cursor/skills", ".omp/agent/skills", ".roo/skills", ".kiro/skills"] {
        fs::create_dir_all(home.path().join(folder)).unwrap();
    }
    add_skill(home.path(), ".roo/skills/example");
    fs::write(home.path().join(".kiro/settings.json"), "{}").unwrap();
    let report = scan(home.path(), &built_in());
    assert_eq!(report.installed_agents, ["roo-code", "kiro"]);
}

#[test]
fn finds_what_claude_code_gets_from_the_account() {
    let home = TempDir::new().unwrap();
    add_skill(home.path(), ".claude/skills/mine");
    add_skill(home.path(), ".claude/skills/synced/me_1/docx");
    add_skill(home.path(), ".claude/skills/synced/.staging/half");
    let plugin = ".claude/plugins/synced/me_1/2b26";
    add_skill(home.path(), &format!("{plugin}/skills/review"));
    fs::create_dir_all(home.path().join(plugin).join(".claude-plugin")).unwrap();
    let manifest = home.path().join(plugin).join(".claude-plugin/plugin.json");
    fs::write(manifest, r#"{"name":"helper"}"#).unwrap();

    let report = scan(home.path(), &built_in());
    let names: Vec<&str> = report.skills.iter().map(|skill| skill.name.as_str()).collect();
    assert_eq!(names, ["docx", "mine", "review"]);
    for (name, plugin) in [("docx", "anthropic-skills"), ("review", "helper")] {
        let skill = find(&report, name);
        assert_eq!(skill.agents, ["claude-code"]);
        assert_eq!(skill.locations.len(), 1);
        assert_eq!(skill.locations[0].origin, Origin::Plugin);
        assert_eq!(skill.locations[0].plugin.as_deref(), Some(plugin));
    }
}
