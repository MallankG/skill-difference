//! Tests the library on made-up home folders. Most tests compare every file and
//! every row before and after, because losing data is the worst possible bug.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::types::Value;
use serde_json::json;
use skill_difference::app::App;
use skill_difference::error::{Code, Error};
use skill_difference::files::{self, hash_folder, is_link, link_folder, link_target, occupied};
use skill_difference::library::{self, Confirm, Mode, Source, SourceKind, Target, disk_id};
use skill_difference::parked::{self, Kind};
use tempfile::TempDir;

const NO: Confirm = Confirm { shared: false, edited: false, danger: false };
const YES: Confirm = Confirm { shared: true, edited: true, danger: true };

struct World {
    app: App,
    _home: TempDir,
}

impl World {
    /// A home folder with these agents installed.
    fn new(agent_folders: &[&str]) -> Self {
        let home = TempDir::new().unwrap();
        for folder in agent_folders {
            fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        World { app: App::open(home.path()).unwrap(), _home: home }
    }

    fn path(&self, relative: &str) -> PathBuf {
        files::join(&self.app.home, relative)
    }

    /// Writes a skill folder with two files.
    fn write_skill(&self, relative: &str, text: &str) -> PathBuf {
        let folder = self.path(relative);
        fs::create_dir_all(folder.join("scripts")).unwrap();
        fs::write(folder.join("SKILL.md"), text).unwrap();
        fs::write(folder.join("scripts/run.sh"), "echo hi").unwrap();
        folder
    }

    fn install(&self, name: &str) -> String {
        let from = self.write_skill(&format!("downloads/{name}"), &format!("{name} one"));
        library::install(&self.app, &from, None, local()).unwrap().slug
    }

    fn deploy(&self, slug: &str, agents: &[&str], mode: Mode) {
        library::deploy(&self.app, &[slug.into()], &targets(agents), Some(mode)).unwrap();
    }

    /// Installs version two of a skill.
    fn update(&self, slug: &str) -> library::Replaced {
        let from = self.write_skill("downloads/next", &format!("{slug} two"));
        library::replace(&self.app, slug, &from, local(), "update").unwrap()
    }

    fn sql(&self, sql: &str) {
        self.app.db().execute_batch(sql).unwrap();
    }

    /// Makes the database refuse one kind of change, to test failures.
    fn break_table(&self, change: &str, table: &str) {
        self.sql(&format!(
            "CREATE TRIGGER broken BEFORE {change} ON {table}
             BEGIN SELECT RAISE(ABORT, 'broken for a test'); END;"
        ));
    }

    fn repair_table(&self) {
        self.sql("DROP TRIGGER broken");
    }

    /// Every file, folder and link, with its content.
    fn files(&self) -> BTreeMap<PathBuf, String> {
        let mut found = BTreeMap::new();
        let mut waiting = vec![self.app.home.clone()];
        while let Some(folder) = waiting.pop() {
            for entry in fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if name.starts_with("data.sqlite") || name == "write.lock" {
                    continue;
                }
                let content = if is_link(&path) {
                    format!("link to {}", link_target(&path).unwrap().display())
                } else if path.is_dir() {
                    waiting.push(path.clone());
                    "folder".to_string()
                } else {
                    String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned()
                };
                found.insert(path, content);
            }
        }
        // These exist or not depending on what ran before. They hold no skills.
        for empty in ["parked", "versions", "library"] {
            let folder = self.app.data.join(empty);
            if folder.is_dir() && fs::read_dir(&folder).unwrap().next().is_none() {
                found.remove(&folder);
            }
        }
        found
    }

    /// Every row that describes skills.
    fn rows(&self) -> Vec<String> {
        let db = self.app.db();
        let mut found = Vec::new();
        for table in
            ["library", "deployments", "skill_labels", "skill_tags", "preset_skills", "versions"]
        {
            let mut query = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
            let columns = query.column_count();
            let mut rows = query.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                let values: Vec<_> =
                    (0..columns).map(|i| row.get::<_, Value>(i).unwrap()).collect();
                found.push(format!("{table}: {values:?}"));
            }
        }
        found.sort();
        found
    }

    fn state(&self) -> (BTreeMap<PathBuf, String>, Vec<String>) {
        (self.files(), self.rows())
    }

    fn text(&self, relative: &str) -> String {
        fs::read_to_string(self.path(relative).join("SKILL.md")).unwrap()
    }

    fn deployed_agents(&self) -> Vec<String> {
        library::deployments(&self.app).unwrap().into_iter().map(|row| row.agent_id).collect()
    }
}

fn local() -> Source {
    Source { kind: SourceKind::Local, url: None, reference: None, subpath: None, revision: None }
}

fn targets(agents: &[&str]) -> Vec<Target> {
    agents.iter().map(|agent| Target { agent_id: agent.to_string(), project_id: None }).collect()
}

fn in_project(agent: &str) -> Vec<Target> {
    vec![Target { agent_id: agent.to_string(), project_id: Some("p1".to_string()) }]
}

#[track_caller]
fn fails<T>(result: Result<T, Error>, code: Code) -> Error {
    match result {
        Ok(_) => panic!("expected {code:?}, but it worked"),
        Err(error) => {
            assert_eq!(error.code, code, "{error}");
            error
        }
    }
}

// Installing

#[test]
fn install_copies_the_skill_and_refuses_a_second_one() {
    let world = World::new(&[]);
    let from = world.write_skill("downloads/PDF Tools", "hello");
    let skill = library::install(&world.app, &from, None, local()).unwrap();
    assert_eq!(skill.slug, "pdf-tools");
    assert_eq!(hash_folder(&skill.path).unwrap(), hash_folder(&from).unwrap());
    assert_eq!(library::list(&world.app).unwrap().len(), 1);

    let before = world.state();
    fails(library::install(&world.app, &from, None, local()), Code::Conflict);
    assert_eq!(world.state(), before);
    library::install(&world.app, &from, Some("Other"), local()).unwrap();
    assert_eq!(library::get(&world.app, "other").unwrap().slug, "other");
    fails(library::get(&world.app, "nope"), Code::NotFound);
}

#[test]
fn install_refuses_folders_that_are_not_skills() {
    let world = World::new(&[]);
    let empty = world.path("empty");
    fs::create_dir(&empty).unwrap();
    fails(library::install(&world.app, &empty, None, local()), Code::Invalid);
    // The home folder contains the library, so copying it would never end.
    fs::write(world.path("SKILL.md"), "home").unwrap();
    fails(library::install(&world.app, &world.app.home, Some("home"), local()), Code::Invalid);
}

#[test]
fn a_failed_install_leaves_nothing() {
    let world = World::new(&[]);
    let from = world.write_skill("downloads/pdf", "hello");
    let before = world.state();
    world.break_table("INSERT", "library");
    fails(library::install(&world.app, &from, None, local()), Code::Database);
    assert_eq!(world.state(), before);
    world.repair_table();
    library::install(&world.app, &from, None, local()).unwrap();
}

// Deploying

#[test]
fn deploy_links_by_default_and_twice_is_harmless() {
    let world = World::new(&[".claude", ".cursor"]);
    let slug = world.install("pdf");
    let both = targets(&["claude-code", "cursor"]);
    library::deploy(&world.app, std::slice::from_ref(&slug), &both, None).unwrap();
    assert!(is_link(&world.path(".claude/skills/pdf")));
    assert_eq!(world.text(".cursor/skills/pdf"), "pdf one");
    let before = world.state();
    library::deploy(&world.app, &[slug], &both, Some(Mode::Copy)).unwrap();
    assert_eq!(world.state(), before);
    assert!(library::deployments(&world.app).unwrap().iter().all(|row| row.present));
}

#[test]
fn a_conflict_at_the_second_target_changes_nothing() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    let slug = world.install("pdf");
    world.write_skill(".cursor/skills/pdf", "someone else's");
    world.write_skill(".codex/skills/pdf", "another one");
    let before = world.state();
    let all = targets(&["claude-code", "cursor", "codex"]);
    let error = fails(library::deploy(&world.app, &[slug], &all, None), Code::Conflict);
    assert_eq!(error.details.len(), 2);
    assert_eq!(world.state(), before);
}

#[test]
fn a_failure_at_the_second_target_undoes_the_first() {
    let world = World::new(&[".cursor"]);
    let slug = world.install("pdf");
    // A file where the folder should be makes writing fail.
    fs::write(world.path(".cursor/skills"), "").unwrap();
    let before = world.state();
    let both = targets(&["claude-code", "cursor"]);
    for mode in [Mode::Link, Mode::Copy] {
        fails(
            library::deploy(&world.app, std::slice::from_ref(&slug), &both, Some(mode)),
            Code::Io,
        );
        // `.claude` must not stay behind: Claude Code would look installed.
        assert_eq!(world.state(), before);
    }
    world.break_table("INSERT", "deployments");
    let claude = targets(&["claude-code"]);
    fails(library::deploy(&world.app, &[slug], &claude, None), Code::Database);
    assert_eq!(world.state(), before);
}

#[test]
fn identical_folders_become_our_copies() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.write_skill(".claude/skills/pdf", "pdf one");
    world.deploy(&slug, &["claude-code"], Mode::Link);
    let rows = library::deployments(&world.app).unwrap();
    assert_eq!(rows[0].mode, Mode::Copy);
    world.update(&slug);
    assert_eq!(world.text(".claude/skills/pdf"), "pdf two");
}

#[test]
fn unknown_agents_and_missing_project_folders_are_explained() {
    let world = World::new(&[]);
    let slug = [world.install("pdf")];
    fails(library::deploy(&world.app, &slug, &targets(&["nope"]), None), Code::NotFound);
    fails(library::deploy(&world.app, &slug, &in_project("cursor"), None), Code::NotFound);
    let project = world.path("code/app");
    fs::create_dir_all(&project).unwrap();
    world.sql(&format!(
        "INSERT INTO projects VALUES ('p1', 'app', '{}', 'project', 1)",
        project.display()
    ));
    fails(library::deploy(&world.app, &slug, &in_project("rovo"), None), Code::Unsupported);

    library::deploy(&world.app, &slug, &in_project("cursor"), None).unwrap();
    assert!(is_link(&project.join(".cursor/skills/pdf")));
    // Antigravity is reported not to follow links.
    library::deploy(&world.app, &slug, &in_project("antigravity"), None).unwrap();
    assert!(!is_link(&project.join(".agents/skills/pdf")));
    library::undeploy(&world.app, &slug, &in_project("antigravity"), YES).unwrap();
    assert!(!occupied(&project.join(".agents/skills/pdf")));

    world.sql("UPDATE projects SET kind = 'linked'");
    library::deploy(&world.app, &slug, &in_project("claude-code"), None).unwrap();
    assert!(is_link(&project.join("pdf")));
}

#[test]
fn an_agent_folder_that_is_the_library_is_refused() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    let library = world.app.library().unwrap();
    link_folder(&library, &world.path(".claude/skills")).unwrap();
    let before = world.state();
    let result = library::deploy(&world.app, &[slug], &targets(&["claude-code"]), None);
    fails(result, Code::Invalid);
    assert_eq!(world.state(), before);
}

// Shared folders

#[test]
fn a_shared_folder_gets_one_link_and_two_rows() {
    // Cline and Warp both use `.agents/skills`.
    let world = World::new(&[".cline", ".warp"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["cline"], Mode::Link);
    let files = world.files();
    world.deploy(&slug, &["warp"], Mode::Link);
    assert_eq!(world.files(), files);
    assert_eq!(world.deployed_agents(), ["cline", "warp"]);

    let before = world.state();
    let cline = targets(&["cline"]);
    let error = fails(
        library::undeploy(&world.app, std::slice::from_ref(&slug), &cline, NO),
        Code::NeedsConfirmation,
    );
    assert_eq!(error.details, ["Warp"]);
    assert_eq!(world.state(), before);

    let shared = Confirm { shared: true, edited: false, danger: false };
    let parked =
        library::undeploy(&world.app, std::slice::from_ref(&slug), &cline, shared).unwrap();
    assert_eq!(parked.len(), 1);
    assert!(world.deployed_agents().is_empty());
    library::undo(&world.app, &parked[0].id).unwrap();
    assert_eq!(world.state(), before);

    // Nobody else is surprised when both are named.
    library::undeploy(&world.app, &[slug], &targets(&["cline", "warp"]), NO).unwrap();
}

#[test]
fn folders_shared_through_a_link_are_noticed() {
    let world = World::new(&[".claude", ".cursor/skills"]);
    link_folder(&world.path(".cursor/skills"), &world.path(".claude/skills")).unwrap();
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code", "cursor"], Mode::Copy);
    assert_eq!(world.deployed_agents().len(), 2);
    let error = fails(
        library::undeploy(&world.app, std::slice::from_ref(&slug), &targets(&["claude-code"]), NO),
        Code::NeedsConfirmation,
    );
    assert_eq!(error.details.len(), 1);
    let before = world.state();
    let parked = library::delete(&world.app, &[format!("lib:{slug}")], NO).unwrap();
    library::undo(&world.app, &parked.id).unwrap();
    assert_eq!(world.state(), before);
}

// Removing from agents

#[test]
fn undeploy_asks_about_edited_copies_and_undo_brings_the_edits_back() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Copy);
    fs::write(world.path(".claude/skills/pdf/SKILL.md"), "my edit").unwrap();
    let before = world.state();
    let claude = targets(&["claude-code"]);
    fails(
        library::undeploy(&world.app, std::slice::from_ref(&slug), &claude, NO),
        Code::NeedsConfirmation,
    );
    assert_eq!(world.state(), before);

    let edited = Confirm { shared: false, edited: true, danger: false };
    let parked = library::undeploy(&world.app, &[slug], &claude, edited).unwrap();
    assert!(!occupied(&world.path(".claude/skills/pdf")));
    library::undo(&world.app, &parked[0].id).unwrap();
    assert_eq!(world.state(), before);
    fails(library::undo(&world.app, &parked[0].id), Code::NotFound);
    assert_eq!(world.state(), before);
}

#[test]
fn undeploy_puts_everything_back_when_saving_fails() {
    let world = World::new(&[".claude", ".cursor"]);
    let slugs = [world.install("pdf"), world.install("docx")];
    let both = targets(&["claude-code", "cursor"]);
    library::deploy(&world.app, &slugs, &both, None).unwrap();
    let before = world.state();
    world.break_table("DELETE", "deployments");
    fails(library::undeploy(&world.app, &slugs, &both, NO), Code::Database);
    assert_eq!(world.state(), before);
    world.repair_table();
    assert_eq!(library::undeploy(&world.app, &slugs, &both, NO).unwrap().len(), 2);
    assert!(library::undeploy(&world.app, &slugs, &both, NO).unwrap().is_empty());
}

#[test]
fn a_deployment_removed_by_hand_is_just_forgotten() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Copy);
    fs::remove_dir_all(world.path(".claude/skills/pdf")).unwrap();
    assert!(!library::deployments(&world.app).unwrap()[0].present);
    let result = library::undeploy(&world.app, &[slug], &targets(&["claude-code"]), NO).unwrap();
    assert!(result.is_empty());
    assert!(world.deployed_agents().is_empty());
}

// Replacing, versions and edits

#[test]
fn replace_refreshes_clean_copies_and_keeps_edited_ones() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Link);
    world.deploy(&slug, &["cursor", "codex"], Mode::Copy);
    fs::write(world.path(".codex/skills/pdf/SKILL.md"), "my edit").unwrap();

    let replaced = world.update(&slug);
    assert_eq!(replaced.kept_copies, [world.path(".codex/skills/pdf")]);
    assert_eq!(world.text(".claude/skills/pdf"), "pdf two");
    assert_eq!(world.text(".cursor/skills/pdf"), "pdf two");
    assert_eq!(world.text(".codex/skills/pdf"), "my edit");

    let versions = library::versions(&world.app, &slug).unwrap();
    assert_eq!(versions.len(), 1);
    library::restore_version(&world.app, &slug, &versions[0].id).unwrap();
    assert_eq!(world.text(".cursor/skills/pdf"), "pdf one");
    assert_eq!(library::versions(&world.app, &slug).unwrap().len(), 2);
    fails(library::restore_version(&world.app, &slug, "../.."), Code::NotFound);
    assert!(!world.files().keys().any(|path| path.to_string_lossy().contains("-old-")));
}

#[test]
fn a_failed_replace_keeps_the_old_skill() {
    let world = World::new(&[".cursor"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["cursor"], Mode::Copy);
    let from = world.write_skill("downloads/next", "two");
    let before_files = world.text(".skill-difference/library/pdf");
    world.break_table("UPDATE", "library");
    fails(library::replace(&world.app, &slug, &from, local(), "update"), Code::Database);
    assert_eq!(world.text(".skill-difference/library/pdf"), before_files);
    assert_eq!(world.text(".cursor/skills/pdf"), "pdf one");
    world.repair_table();

    let before = world.state();
    let empty = world.path("empty");
    fs::create_dir(&empty).unwrap();
    fails(library::replace(&world.app, &slug, &empty, local(), "update"), Code::Invalid);
    fs::remove_dir(&empty).unwrap();
    assert_eq!(world.state(), before);
}

#[test]
fn replace_survives_a_crash_between_the_renames() {
    let world = World::new(&[]);
    let slug = world.install("pdf");
    let place = world.app.library().unwrap().join(&slug);
    let before = world.state();
    // What the disk looks like when the power fails after the first rename.
    fs::rename(&place, place.with_file_name(".skill-difference-old-pdf")).unwrap();
    world.write_skill(".skill-difference/library/.skill-difference-new-pdf", "half");
    world.app.set_setting("unfinished", Some(&json!({ "swap": place }).to_string())).unwrap();

    assert_eq!(library::list(&world.app).unwrap().len(), 1);
    assert_eq!(world.state(), before);
    assert_eq!(world.app.setting("unfinished").unwrap(), None);

    // After the second rename the new files are complete, so they stay.
    world.write_skill(".skill-difference/library/.skill-difference-old-pdf", "older");
    world.app.set_setting("unfinished", Some(&json!({ "swap": place }).to_string())).unwrap();
    library::get(&world.app, &slug).unwrap();
    assert_eq!(world.state(), before);
}

#[test]
fn reading_never_waits_for_the_write_lock() {
    let world = World::new(&[]);
    world.install("pdf");
    world.app.set_setting("unfinished", Some(r#"{"swap":"/nowhere"}"#)).unwrap();
    let _lock = world.app.write_lock().unwrap();
    assert_eq!(library::list(&world.app).unwrap().len(), 1);
}

#[test]
fn only_the_newest_twenty_versions_are_kept() {
    let world = World::new(&[]);
    let slug = world.install("pdf");
    let id = format!("lib:{slug}");
    let path = library::get(&world.app, &slug).unwrap().path;
    for number in 0..23 {
        let hash = hash_folder(&path).unwrap();
        library::edit_file(&world.app, &id, "SKILL.md", &format!("edit {number}"), &hash).unwrap();
    }
    let versions = library::versions(&world.app, &slug).unwrap();
    assert_eq!(versions.len(), 20);
    let stored = world.app.data.join("versions/pdf");
    assert_eq!(fs::read_dir(&stored).unwrap().count(), 20);
    // The oldest one can be restored, although this pushes it out of the list.
    library::restore_version(&world.app, &slug, &versions[19].id).unwrap();
    assert_eq!(fs::read_to_string(path.join("SKILL.md")).unwrap(), "edit 2");
}

#[test]
fn a_git_folder_survives_an_edit() {
    let world = World::new(&[".claude"]);
    let folder = world.write_skill(".claude/skills/pdf", "one");
    fs::create_dir(folder.join(".git")).unwrap();
    fs::write(folder.join(".git/HEAD"), "history").unwrap();
    let skill = library::adopt(&world.app, &folder).unwrap();
    let hash = &skill.content_hash;
    library::edit_file(&world.app, "lib:pdf", "SKILL.md", "two", hash).unwrap();
    assert_eq!(fs::read_to_string(skill.path.join(".git/HEAD")).unwrap(), "history");
}

#[test]
fn stale_edits_and_paths_that_leave_the_skill_are_refused() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    let on_disk = world.write_skill(".claude/skills/notes", "notes");
    for id in [format!("lib:{slug}"), disk_id(&on_disk)] {
        let path = library::locate(&world.app, &id).unwrap().path;
        let hash = hash_folder(&path).unwrap();
        let before = world.state();
        let edit =
            |file: &str, hash: &str| library::edit_file(&world.app, &id, file, "changed", hash);
        fails(edit("SKILL.md", "old hash"), Code::Conflict);
        let absolute = world.path("secret").display().to_string();
        for bad in ["", "..", "../x", "scripts/../../x", ".git/config", "scripts", &absolute] {
            fails(edit(bad, &hash), Code::Invalid);
        }
        assert_eq!(world.state(), before);

        let (new_hash, kept) = edit("SKILL.md", &hash).unwrap();
        assert_eq!(new_hash, hash_folder(&path).unwrap());
        assert_ne!(new_hash, hash);
        assert!(kept.is_empty());
        let (_, _) = edit("docs/new.md", &new_hash).unwrap();
        assert!(path.join("docs/new.md").is_file());
        let versions = library::versions(&world.app, &id).unwrap();
        assert_eq!(versions.len(), 2);
        library::restore_version(&world.app, &id, &versions[1].id).unwrap();
        assert_eq!(hash_folder(&path).unwrap(), hash);
    }
}

#[cfg(unix)]
#[test]
fn edits_do_not_follow_links_out_of_the_skill() {
    let world = World::new(&[".claude"]);
    let folder = world.write_skill(".claude/skills/notes", "notes");
    fs::write(world.path("secret"), "secret").unwrap();
    let link = |target: &str, name: &str| {
        std::os::unix::fs::symlink(target, folder.join(name)).unwrap();
    };
    link("../../../secret", "out");
    link("../../../missing", "broken");
    link("../..", "up");
    let id = disk_id(&folder);
    let hash = hash_folder(&folder).unwrap();
    let before = world.state();
    for file in ["out", "broken", "up/new"] {
        fails(library::edit_file(&world.app, &id, file, "x", &hash), Code::Invalid);
    }
    assert_eq!(world.state(), before);
    // Moving it would break the links, so it is not adopted either.
    fails(library::adopt(&world.app, &folder), Code::Invalid);
    assert_eq!(world.state(), before);
}

// Adopting

#[test]
fn adopt_keeps_every_agent_working_and_moves_the_labels() {
    let world = World::new(&[".claude", ".cursor", ".cline", ".warp"]);
    let folder = world.write_skill(".agents/skills/My Notes", "notes");
    let link = world.path(".claude/skills/notes");
    link_folder(&folder, &link).unwrap();
    let id = disk_id(&folder);
    world.sql(&format!(
        "INSERT INTO skill_labels VALUES ('{id}', 'my note', 1);
         INSERT INTO skill_tags VALUES ('{id}', 'work');"
    ));
    let hash = hash_folder(&folder).unwrap();
    library::edit_file(&world.app, &id, "SKILL.md", "notes 2", &hash).unwrap();

    let skill = library::adopt(&world.app, &folder).unwrap();
    assert_eq!(skill.slug, "my-notes");
    assert!(is_link(&folder));
    assert_eq!(link_target(&link).unwrap(), skill.path);
    assert_eq!(fs::read_to_string(link.join("SKILL.md")).unwrap(), "notes 2");
    let agents = world.deployed_agents();
    for agent in ["claude-code", "cline", "warp", "codex"] {
        assert!(agents.iter().any(|known| known == agent), "{agent} has no row");
    }
    let rows = world.rows().join("\n");
    assert!(rows.contains("lib:my-notes") && !rows.contains(&id));
    let versions = library::versions(&world.app, "my-notes").unwrap();
    library::restore_version(&world.app, "my-notes", &versions[0].id).unwrap();
    assert_eq!(fs::read_to_string(link.join("SKILL.md")).unwrap(), "notes");

    fails(library::adopt(&world.app, &folder), Code::Invalid);
    // An agent that has it already needs nothing new.
    let before = world.state();
    world.deploy("my-notes", &["warp", "codex"], Mode::Link);
    assert_eq!(world.state(), before);
    let both = targets(&["claude-code"]);
    library::undeploy(&world.app, &["my-notes".into()], &both, NO).unwrap();
    assert!(is_link(&folder));
}

#[test]
fn a_failed_adoption_puts_everything_back() {
    let world = World::new(&[".claude", ".cursor"]);
    let folder = world.write_skill(".claude/skills/notes", "notes");
    link_folder(&folder, &world.path(".cursor/skills/notes")).unwrap();
    let hash = hash_folder(&folder).unwrap();
    library::edit_file(&world.app, &disk_id(&folder), "SKILL.md", "two", &hash).unwrap();
    let before = world.state();
    world.break_table("INSERT", "deployments");
    for mode in ["link", "copy"] {
        world.app.set_setting("mode", Some(mode)).unwrap();
        fails(library::adopt(&world.app, &folder), Code::Database);
        assert_eq!(world.state(), before);
    }
}

#[test]
fn an_adoption_that_crashed_is_taken_back() {
    let world = World::new(&[".claude"]);
    let folder = world.write_skill(".claude/skills/notes", "notes");
    fs::create_dir_all(world.app.library().unwrap()).unwrap();
    let before = world.state();
    let home = world.app.library().unwrap().join("notes");
    fs::rename(&folder, &home).unwrap();
    let work = json!({ "adopt": {
        "slug": "notes", "old_id": "disk:0", "place": folder, "folder": home, "links": [],
    }});
    world.app.set_setting("unfinished", Some(&work.to_string())).unwrap();
    assert!(library::list(&world.app).unwrap().is_empty());
    assert_eq!(world.state(), before);
}

#[test]
fn some_folders_cannot_be_adopted() {
    let world = World::new(&[".claude", ".cursor"]);
    let folder = world.write_skill(".claude/skills/notes", "notes");
    let link = world.path(".cursor/skills/notes");
    link_folder(&folder, &link).unwrap();
    let plugin = world.write_skill(".claude/plugins/x/skills/p", "p");
    let elsewhere = world.write_skill("code/thing", "t");
    world.install("notes");
    let before = world.state();
    fails(library::adopt(&world.app, &link), Code::Invalid);
    fails(library::adopt(&world.app, &plugin), Code::Unsupported);
    fails(library::adopt(&world.app, &elsewhere), Code::Invalid);
    fails(library::adopt(&world.app, &folder), Code::Conflict);
    fails(library::adopt(&world.app, &world.path("nope")), Code::NotFound);
    assert_eq!(world.state(), before);
}

// Deleting and undoing

/// A library skill with one of everything.
fn full_skill(world: &World) -> String {
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Link);
    world.deploy(&slug, &["cursor"], Mode::Copy);
    // A link the person made, which we have no row for.
    let library = world.app.library().unwrap().join(&slug);
    link_folder(&library, &world.path(".codex/skills/my-pdf")).unwrap();
    world.update(&slug);
    world.sql(
        "INSERT INTO skill_labels VALUES ('lib:pdf', 'note', 1);
         INSERT INTO skill_tags VALUES ('lib:pdf', 'work'), ('lib:pdf', 'daily');
         INSERT INTO presets VALUES ('a', 'Office', '', NULL, 1);
         INSERT INTO preset_skills VALUES ('a', 'pdf', 3);",
    );
    slug
}

#[test]
fn delete_removes_every_trace_and_undo_restores_it_exactly() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    full_skill(&world);
    let on_disk = world.write_skill(".claude/skills/notes", "notes");
    let before = world.state();
    let ids = ["lib:pdf".to_string(), disk_id(&on_disk)];
    let parked = library::delete(&world.app, &ids, NO).unwrap();
    assert!(world.rows().is_empty());
    for path in [".claude/skills/pdf", ".cursor/skills/pdf", ".codex/skills/my-pdf"] {
        assert!(!occupied(&world.path(path)), "{path} is still there");
    }
    assert!(!on_disk.exists());
    assert_eq!(library::skill_ids(&parked), ids);
    assert_eq!(parked::list(&world.app, Kind::Trash).unwrap().len(), 1);

    library::undo(&world.app, &parked.id).unwrap();
    assert_eq!(world.state(), before);
    fails(library::undo(&world.app, &parked.id), Code::NotFound);
    assert_eq!(world.state(), before);
}

#[test]
fn undo_refuses_without_changes_when_a_place_is_taken() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    full_skill(&world);
    let parked = library::delete(&world.app, &["lib:pdf".into()], NO).unwrap();
    world.write_skill(".cursor/skills/pdf", "new one");
    let before = world.state();
    let error = fails(library::undo(&world.app, &parked.id), Code::Conflict);
    assert_eq!(error.details, [world.path(".cursor/skills/pdf").display().to_string()]);
    assert_eq!(world.state(), before);
}

#[test]
fn undo_that_fails_halfway_changes_nothing() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    full_skill(&world);
    let complete = world.state();
    let parked = library::delete(&world.app, &["lib:pdf".into()], NO).unwrap();
    // The skills folder of Cursor is now a file, so its copy cannot come back.
    fs::remove_dir(world.path(".cursor/skills")).unwrap();
    fs::write(world.path(".cursor/skills"), "").unwrap();
    let before = world.state();
    fails(library::undo(&world.app, &parked.id), Code::Io);
    assert_eq!(world.state(), before);

    fs::remove_file(world.path(".cursor/skills")).unwrap();
    world.break_table("INSERT", "skill_tags");
    fails(library::undo(&world.app, &parked.id), Code::Database);
    assert!(world.rows().is_empty());
    world.repair_table();
    library::undo(&world.app, &parked.id).unwrap();
    assert_eq!(world.state(), complete);
}

#[test]
fn delete_asks_first_and_undoes_itself_when_saving_fails() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    full_skill(&world);
    fs::write(world.path(".cursor/skills/pdf/SKILL.md"), "my edit").unwrap();
    let shared = world.write_skill(".claude/skills/notes", "notes");
    link_folder(&shared, &world.path(".cursor/skills/notes")).unwrap();
    let before = world.state();
    let ids = ["lib:pdf".to_string(), disk_id(&shared)];
    let error = fails(library::delete(&world.app, &ids, NO), Code::NeedsConfirmation);
    // Two agents and one edited copy.
    assert_eq!(error.details.len(), 3);
    for half in [
        Confirm { shared: true, edited: false, danger: false },
        Confirm { shared: false, edited: true, danger: false },
    ] {
        fails(library::delete(&world.app, &ids, half), Code::NeedsConfirmation);
    }
    world.break_table("DELETE", "library");
    fails(library::delete(&world.app, &ids, YES), Code::Database);
    assert_eq!(world.state(), before);
    world.repair_table();
    let parked = library::delete(&world.app, &ids, YES).unwrap();
    library::undo(&world.app, &parked.id).unwrap();
    assert_eq!(world.state(), before);
}

#[test]
fn a_skill_folder_outside_all_agents_is_never_taken() {
    let world = World::new(&[".claude"]);
    let source = world.write_skill("code/my-skill", "source");
    link_folder(&source, &world.path(".claude/skills/my-skill")).unwrap();
    library::delete(&world.app, &[disk_id(&source)], YES).unwrap();
    assert!(source.join("SKILL.md").exists());
    assert!(!occupied(&world.path(".claude/skills/my-skill")));
}

#[test]
fn deleting_a_copy_we_made_also_forgets_its_row() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Copy);
    let before = world.state();
    let copy = disk_id(&world.path(".claude/skills/pdf"));
    // Choosing both the skill and its copy must also work.
    for ids in [vec![copy.clone()], vec![copy, "lib:pdf".to_string()]] {
        let parked = library::delete(&world.app, &ids, NO).unwrap();
        assert!(world.deployed_agents().is_empty());
        library::undo(&world.app, &parked.id).unwrap();
        assert_eq!(world.state(), before);
    }
}

#[test]
fn links_to_a_deleted_skill_wait_for_the_skill() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Link);
    let before = world.state();
    let taken_out = library::undeploy(&world.app, &[slug], &targets(&["claude-code"]), NO).unwrap();
    let deleted = library::delete(&world.app, &["lib:pdf".into()], NO).unwrap();
    fails(library::undo(&world.app, &taken_out[0].id), Code::NotFound);
    library::undo(&world.app, &deleted.id).unwrap();
    library::undo(&world.app, &taken_out[0].id).unwrap();
    assert_eq!(world.state(), before);
}

// Switching off and on

#[test]
fn a_library_skill_can_be_switched_off_and_on() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    let slug = full_skill(&world);
    let before = world.state();
    let off = library::switch_off(&world.app, "lib:pdf", NO).unwrap();
    assert!(world.deployed_agents().is_empty());
    assert!(library::get(&world.app, &slug).unwrap().path.exists());
    assert!(library::locate(&world.app, "lib:pdf").unwrap().locations.is_empty());
    let claude = targets(&["claude-code"]);
    fails(library::deploy(&world.app, std::slice::from_ref(&slug), &claude, None), Code::Conflict);
    fails(library::delete(&world.app, &["lib:pdf".into()], YES), Code::Conflict);
    fails(library::switch_off(&world.app, "lib:pdf", YES), Code::Conflict);

    library::switch_on(&world.app, &off.id).unwrap();
    assert_eq!(world.state(), before);
    fails(library::switch_on(&world.app, &off.id), Code::NotFound);

    // A copy gets the update that it missed.
    let off = library::switch_off(&world.app, "lib:pdf", NO).unwrap();
    let from = world.write_skill("downloads/next", "three");
    library::replace(&world.app, &slug, &from, local(), "update").unwrap();
    library::switch_on(&world.app, &off.id).unwrap();
    assert_eq!(world.text(".cursor/skills/pdf"), "three");
}

#[test]
fn a_disk_skill_can_be_switched_off_and_on() {
    let world = World::new(&[".claude", ".cursor"]);
    let folder = world.write_skill(".claude/skills/notes", "notes");
    link_folder(&folder, &world.path(".cursor/skills/notes")).unwrap();
    let id = disk_id(&folder);
    world.sql(&format!("INSERT INTO skill_labels VALUES ('{id}', 'n', 0)"));
    let before = world.state();
    fails(library::switch_off(&world.app, &id, NO), Code::NeedsConfirmation);
    let off = library::switch_off(&world.app, &id, YES).unwrap();
    assert!(!folder.exists());
    // The label stays, because the skill still exists.
    assert_eq!(world.rows(), before.1);
    let error = fails(library::locate(&world.app, &id), Code::Conflict);
    assert!(error.message.contains("switched off"));
    library::switch_on(&world.app, &off.id).unwrap();
    assert_eq!(world.state(), before);

    let trash = library::delete(&world.app, &[id], YES).unwrap();
    fails(library::switch_on(&world.app, &trash.id), Code::Invalid);
}

// Moving and exporting

#[test]
fn moving_the_library_keeps_links_and_the_trash_working() {
    let world = World::new(&[".claude", ".cursor", ".codex"]);
    full_skill(&world);
    let other = world.install("docx");
    world.deploy(&other, &["claude-code"], Mode::Link);
    let deleted = library::delete(&world.app, &["lib:docx".into()], NO).unwrap();
    let old = world.app.library().unwrap();
    let new = world.path("Synced/skills");
    fs::create_dir_all(&new).unwrap();

    library::move_library(&world.app, &new).unwrap();
    assert!(!old.exists());
    assert_eq!(link_target(&world.path(".claude/skills/pdf")).unwrap(), new.join("pdf"));
    assert_eq!(world.text(".codex/skills/my-pdf"), "pdf two");
    library::undo(&world.app, &deleted.id).unwrap();
    assert_eq!(world.text(".claude/skills/docx"), "docx one");
    assert!(new.join("docx/SKILL.md").exists());
    assert!(library::deployments(&world.app).unwrap().iter().all(|row| row.present));

    library::move_library(&world.app, &old).unwrap();
    assert_eq!(world.text(".claude/skills/pdf"), "pdf two");
}

#[test]
fn bad_places_for_the_library_are_refused() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Link);
    let library = world.app.library().unwrap();
    let before = world.state();
    let bad = [
        library.join("inside"),
        world.app.home.clone(),
        world.path("downloads"),
        world.app.data.join("parked"),
        world.path(".claude/skills/lib"),
        PathBuf::from("relative"),
        library.clone(),
    ];
    for place in &bad {
        assert!(library::move_library(&world.app, place).is_err(), "{}", place.display());
        assert_eq!(world.state(), before);
    }
}

#[test]
fn a_failed_library_move_goes_back() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Link);
    let before = world.state();
    world.sql(
        "CREATE TRIGGER broken BEFORE INSERT ON settings WHEN NEW.value LIKE '%Synced'
         BEGIN SELECT RAISE(ABORT, 'broken for a test'); END;",
    );
    fails(library::move_library(&world.app, &world.path("Synced")), Code::Database);
    assert_eq!(world.state(), before);
    assert_eq!(world.text(".claude/skills/pdf"), "pdf one");
}

#[test]
fn a_library_move_that_crashed_is_finished() {
    let world = World::new(&[".claude"]);
    let slug = world.install("pdf");
    world.deploy(&slug, &["claude-code"], Mode::Link);
    let (old, new) = (world.app.library().unwrap(), world.path("Synced"));
    let link = world.path(".claude/skills/pdf");
    let work = json!({ "move_library": {
        "old": old, "new": new, "links": [{ "path": link, "slug": "pdf" }],
    }});
    world.app.set_setting("unfinished", Some(&work.to_string())).unwrap();
    fs::rename(&old, &new).unwrap();
    assert_eq!(library::list(&world.app).unwrap()[0].path, new.join("pdf"));
    assert_eq!(link_target(&link).unwrap(), new.join("pdf"));
}

/// `/dev/shm` is another disk on most Linux systems, where a rename fails.
#[cfg(target_os = "linux")]
#[test]
fn the_library_can_move_to_another_disk() {
    let Ok(disk) = TempDir::new_in("/dev/shm") else { return };
    let world = World::new(&[".claude"]);
    let folder = world.write_skill(".claude/skills/notes", "notes");
    fs::create_dir(folder.join(".git")).unwrap();
    fs::write(folder.join(".git/HEAD"), "history").unwrap();
    library::adopt(&world.app, &folder).unwrap();
    let before = world.state();
    let new = disk.path().join("skills");
    library::move_library(&world.app, &new).unwrap();
    assert_eq!(fs::read_to_string(folder.join(".git/HEAD")).unwrap(), "history");
    let parked = library::delete(&world.app, &["lib:notes".into()], NO).unwrap();
    assert!(!new.join("notes").exists());
    library::undo(&world.app, &parked.id).unwrap();
    assert_eq!(fs::read_to_string(new.join("notes/.git/HEAD")).unwrap(), "history");
    let old = world.app.data.join("library");
    library::move_library(&world.app, &old).unwrap();
    assert_eq!(world.state(), before);
}

#[test]
fn export_makes_a_copy_and_never_overwrites() {
    let world = World::new(&[]);
    let slug = world.install("pdf");
    let out = world.path("Desktop");
    let made = library::export(&world.app, "lib:pdf", &out).unwrap();
    assert_eq!(made, out.join("pdf"));
    let library = library::get(&world.app, &slug).unwrap();
    assert_eq!(hash_folder(&made).unwrap(), library.content_hash);
    fails(library::export(&world.app, "lib:pdf", &out), Code::Conflict);
    fails(library::export(&world.app, "lib:pdf", &library.path.join("x")), Code::Invalid);
}

#[test]
fn the_source_can_change_and_be_removed() {
    let world = World::new(&[]);
    let slug = world.install("pdf");
    let git = Source {
        kind: SourceKind::Git,
        url: Some("https://example.com/skills".into()),
        reference: Some("main".into()),
        subpath: Some("pdf".into()),
        revision: Some("abc".into()),
    };
    library::set_source(&world.app, &slug, Some(git.clone())).unwrap();
    assert_eq!(library::get(&world.app, &slug).unwrap().source, git);
    library::set_source(&world.app, &slug, None).unwrap();
    assert_eq!(library::get(&world.app, &slug).unwrap().source, local());
}

#[test]
fn ids_depend_only_on_the_real_path() {
    let world = World::new(&[".claude", ".cursor"]);
    let folder = world.write_skill(".claude/skills/notes", "notes");
    let link = world.path(".cursor/skills/notes");
    link_folder(&folder, &link).unwrap();
    assert_eq!(disk_id(&folder), disk_id(&link));
    assert_eq!(disk_id(&folder).len(), "disk:".len() + 16);
    assert_ne!(disk_id(&folder), disk_id(Path::new("elsewhere")));
}

#[cfg(unix)]
#[test]
fn broken_links_go_together_and_come_back_together() {
    let world = World::new(&[".claude", ".cursor", ".roo"]);
    world.write_skill(".claude/skills/good", "good");
    let link = |place: &str| {
        let place = world.path(place);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink("/nowhere/at/all", place).unwrap();
    };
    for agent in [".claude", ".cursor", ".roo", ".agents"] {
        link(&format!("{agent}/skills/old"));
        link(&format!("{agent}/skills/older"));
    }
    let before = world.state();
    assert_eq!(library::broken_links(&world.app).unwrap().len(), 8);
    let parked = library::remove_broken_links(&world.app).unwrap();
    assert_eq!((parked.items.len(), parked.label.as_str()), (8, "8 broken links"));
    assert!(world.path(".claude/skills/good/SKILL.md").is_file());
    assert!(!files::occupied(&world.path(".cursor/skills/old")));
    fails(library::remove_broken_links(&world.app), Code::NotFound);
    library::undo(&world.app, &parked.id).unwrap();
    assert_eq!(world.state(), before);
}
