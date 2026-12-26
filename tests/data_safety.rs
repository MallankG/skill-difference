//! Situations in which files were lost, the tool got stuck or it said something
//! wrong. They must never come back.

use std::fs;
use std::path::{Path, PathBuf};

use skill_difference::agents;
use skill_difference::app::App;
use skill_difference::error::Code;
use skill_difference::files::{hash_folder, is_link, link_folder, occupied};
use skill_difference::library::{self, Confirm, Mode, Source, SourceKind, Target};
use skill_difference::projects::{self, Kind};
use skill_difference::{parked, updates};
use tempfile::TempDir;

const NO: Confirm = Confirm { shared: false, edited: false, danger: false };
const YES: Confirm = Confirm { shared: true, edited: true, danger: false };

/// Claude Code and Codex are installed.
fn setup() -> (TempDir, App) {
    let home = TempDir::new().unwrap();
    for folder in [".claude", ".codex", "work/site"] {
        fs::create_dir_all(home.path().join(folder)).unwrap();
    }
    let app = App::open(home.path()).unwrap();
    (home, app)
}

fn write_skill(folder: &Path, text: &str) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("SKILL.md"), text).unwrap();
}

fn install(app: &App, name: &str) -> PathBuf {
    let from = app.home.join("downloads").join(name);
    write_skill(&from, "one");
    let source = Source {
        kind: SourceKind::Local,
        url: None,
        reference: None,
        subpath: None,
        revision: None,
    };
    library::install(app, &from, None, source).unwrap().path
}

fn target(agent: &str, project: Option<&str>) -> Vec<Target> {
    vec![Target { agent_id: agent.into(), project_id: project.map(str::to_string) }]
}

fn ids(slug: &str) -> Vec<String> {
    vec![format!("lib:{slug}")]
}

#[test]
fn a_repository_inside_a_skill_survives_an_edit() {
    let (_home, app) = setup();
    let folder = install(&app, "pdf");
    for place in ["vendor/tool/.git", "gone/.git", ".git"] {
        fs::create_dir_all(folder.join(place)).unwrap();
        fs::write(folder.join(place).join("HEAD"), "history").unwrap();
    }
    let hash = hash_folder(&folder).unwrap();
    library::edit_file(&app, "lib:pdf", "SKILL.md", "two", &hash).unwrap();
    // The next version does not have the folder at all.
    let next = app.home.join("next");
    write_skill(&next, "three");
    let source = library::get(&app, "pdf").unwrap().source;
    library::replace(&app, "pdf", &next, source, "update").unwrap();
    for place in ["vendor/tool/.git", "gone/.git", ".git"] {
        let head = folder.join(place).join("HEAD");
        assert_eq!(fs::read_to_string(&head).unwrap(), "history", "{place}");
    }
}

#[test]
fn a_skill_with_a_long_japanese_name_can_be_edited() {
    let (_home, app) = setup();
    // Too long for a folder name, so the name comes from the person.
    let from = app.home.join("downloads/x");
    write_skill(&from, "one");
    let source = Source {
        kind: SourceKind::Local,
        url: None,
        reference: None,
        subpath: None,
        revision: None,
    };
    let skill = library::install(&app, &from, Some(&"語".repeat(80)), source).unwrap();
    let id = library::library_id(&skill.slug);
    library::edit_file(&app, &id, "SKILL.md", "two", &skill.content_hash).unwrap();
}

#[test]
fn a_projects_old_copy_comes_back_from_the_trash() {
    let (_home, app) = setup();
    install(&app, "pdf");
    let copy = app.home.join("work/site/.claude/skills/pdf");
    write_skill(&copy, "my own changes");
    let id = projects::add(&app, &app.home.join("work/site"), Kind::Project, None).unwrap();
    projects::push(&app, &id, &copy, YES).unwrap();
    let old = parked::list(&app, parked::Kind::Trash).unwrap().remove(0);
    assert_eq!(library::undo(&app, &old.id).unwrap_err().code, Code::Conflict);
    fs::remove_dir_all(&copy).unwrap();
    library::undo(&app, &old.id).unwrap();
    assert_eq!(fs::read_to_string(copy.join("SKILL.md")).unwrap(), "my own changes");
}

#[test]
fn emptying_our_trash_by_hand_does_not_block_everything() {
    let (_home, app) = setup();
    install(&app, "pdf");
    install(&app, "word");
    library::deploy(&app, &["pdf".into()], &target("claude-code", None), Some(Mode::Link)).unwrap();
    library::switch_off(&app, "lib:pdf", NO).unwrap();
    fs::remove_dir_all(app.data.join("parked")).unwrap();
    library::deploy(&app, &["word".into()], &target("claude-code", None), None).unwrap();
    library::delete(&app, &ids("word"), NO).unwrap();
}

#[test]
fn deleting_a_skill_also_takes_its_links_out_of_forgotten_projects() {
    let (_home, app) = setup();
    install(&app, "pdf");
    let folder = app.home.join("work/site");
    let id = projects::add(&app, &folder, Kind::Project, None).unwrap();
    let project = target("claude-code", Some(&id));
    library::deploy(&app, &["pdf".into()], &project, Some(Mode::Link)).unwrap();
    projects::remove(&app, &id).unwrap();
    let link = folder.join(".claude/skills/pdf");
    assert!(is_link(&link));

    // The person cannot take skills out of a project that is not in the list,
    // so it must not stop other changes.
    let change = serde_json::json!({"id": "claude-code", "project_dir": "other/skills"});
    agents::save(&app, serde_json::from_value(change).unwrap()).unwrap();
    let change = serde_json::json!({"id": "claude-code", "project_dir": null});
    agents::save(&app, serde_json::from_value(change).unwrap()).unwrap();

    let parked = library::delete(&app, &ids("pdf"), NO).unwrap();
    assert!(!occupied(&link), "a broken link was left behind");
    library::undo(&app, &parked.id).unwrap();
    assert!(link.join("SKILL.md").exists());

    // Added again, it is the same project, and nobody else is affected.
    assert_eq!(projects::add(&app, &folder, Kind::Project, None).unwrap(), id);
    library::undeploy(&app, &["pdf".into()], &project, NO).unwrap();
    assert!(!occupied(&link));
}

#[test]
fn an_edit_in_the_library_is_not_an_update_from_the_project() {
    let (_home, app) = setup();
    // No installed agent reads this folder, so we do not keep the copy new.
    let copy = app.home.join("work/site/.kiro/skills/pdf");
    write_skill(&copy, "one");
    let id = projects::add(&app, &app.home.join("work/site"), Kind::Project, None).unwrap();
    projects::pull(&app, &id, &copy, NO).unwrap();
    let status = || updates::check(&app, None).unwrap()[0].status;
    let hash = hash_folder(&copy).unwrap();
    library::edit_file(&app, "lib:pdf", "SKILL.md", "two", &hash).unwrap();
    assert_eq!(status(), updates::Status::Current);
    // Both sides have the new files now.
    projects::push(&app, &id, &copy, YES).unwrap();
    assert_eq!(status(), updates::Status::Current);
    write_skill(&copy, "three");
    assert_eq!(status(), updates::Status::Available);
}

/// Codex reads the same folder as Claude Code, through a link. Many people set
/// their computer up like this.
#[test]
fn one_agents_folder_can_be_a_link_to_anothers() {
    let (_home, app) = setup();
    let real = app.home.join(".claude/skills");
    write_skill(&real.join("own"), "own");
    link_folder(&real, &app.home.join(".codex/skills")).unwrap();
    install(&app, "pdf");
    for mode in [Mode::Link, Mode::Copy] {
        let both = [target("claude-code", None), target("codex", None)].concat();
        library::deploy(&app, &["pdf".into()], &both, Some(mode)).unwrap();
        let before = library::deployments(&app).unwrap();
        assert_eq!(before.len(), 2);

        let error = library::undeploy(&app, &["pdf".into()], &both[1..], NO).unwrap_err();
        assert_eq!(error.code, Code::NeedsConfirmation);
        assert!(error.details.contains(&"Claude Code".to_string()), "{error}");

        let parked = library::delete(&app, &ids("pdf"), NO).unwrap();
        assert!(!occupied(&real.join("pdf")) && real.join("own/SKILL.md").exists());
        library::undo(&app, &parked.id).unwrap();
        assert_eq!(library::deployments(&app).unwrap(), before);
        library::undeploy(&app, &["pdf".into()], &both, NO).unwrap();
    }
    // Moving the real folder away through the link moves it once.
    let id = library::disk_id(&real.join("own"));
    let parked = library::delete(&app, &[id], YES).unwrap();
    assert!(!occupied(&real.join("own")) && is_link(&app.home.join(".codex/skills")));
    library::undo(&app, &parked.id).unwrap();
    assert_eq!(fs::read_to_string(real.join("own/SKILL.md")).unwrap(), "own");
}

/// Treated as a skill on disk, its links could come back after the library
/// skill itself was deleted.
#[test]
fn a_library_skill_has_only_its_library_id() {
    let (_home, app) = setup();
    let folder = install(&app, "pdf");
    library::deploy(&app, &["pdf".into()], &target("codex", None), Some(Mode::Link)).unwrap();
    let error = library::delete(&app, &[library::disk_id(&folder)], YES).unwrap_err();
    assert_eq!((error.code, error.details), (Code::Invalid, ids("pdf")));
    assert!(is_link(&app.home.join(".codex/skills/pdf")));
}
