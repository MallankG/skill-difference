//! Projects and their skills, in made-up home folders.

use std::fs;
use std::path::{Path, PathBuf};

use skill_difference::app::App;
use skill_difference::error::Code;
use skill_difference::library::Confirm;
use skill_difference::projects::{self, Kind, Project, ProjectSkill, Status};
use skill_difference::{files, parked};
use tempfile::TempDir;

const YES: Confirm = Confirm { shared: true, edited: true, danger: true };
const NO: Confirm = Confirm { shared: false, edited: false, danger: false };

struct Setup {
    _home: TempDir,
    app: App,
    /// A project folder that is already in the list.
    folder: PathBuf,
    id: String,
}

/// Claude Code is installed, and there is one empty project.
fn setup() -> Setup {
    let home = TempDir::new().unwrap();
    let app = App::open(home.path()).unwrap();
    fs::create_dir(app.home.join(".claude")).unwrap();
    let folder = files::join(&app.home, "work/site");
    fs::create_dir_all(&folder).unwrap();
    let id = projects::add(&app, &folder, Kind::Project, None).unwrap();
    Setup { _home: home, app, folder, id }
}

fn write_skill(folder: &Path, text: &str) {
    fs::create_dir_all(folder).unwrap();
    fs::write(folder.join("SKILL.md"), format!("---\nname: Shown\n---\n{text}")).unwrap();
}

fn read(folder: &Path) -> String {
    fs::read_to_string(folder.join("SKILL.md")).unwrap()
}

impl Setup {
    fn in_library(&self, slug: &str) -> PathBuf {
        self.app.library().unwrap().join(slug)
    }

    fn in_project(&self, slug: &str) -> PathBuf {
        files::join(&self.folder, ".claude/skills").join(slug)
    }

    fn add_to_library(&self, slug: &str, text: &str) {
        write_skill(&self.in_library(slug), text);
        self.app
            .db()
            .execute(
                "INSERT INTO library (slug, content_hash, source_kind, created_at, updated_at)
                 VALUES (?1, 'h', 'local', '', '')",
                [slug],
            )
            .unwrap();
    }

    /// Puts the library's skill in the project, the way the library does it.
    fn deploy(&self, slug: &str) {
        let path = self.in_project(slug);
        files::copy_folder(&self.in_library(slug), &path).unwrap();
        self.app
            .db()
            .execute(
                "INSERT INTO deployments (slug, agent_id, project_id, path, mode, content_hash)
                 VALUES (?1, 'claude-code', ?2, ?3, 'copy', ?4)",
                [slug, &self.id, path.to_str().unwrap(), &files::hash_folder(&path).unwrap()],
            )
            .unwrap();
    }

    fn project(&self) -> Project {
        projects::list(&self.app).unwrap().into_iter().find(|p| p.id == self.id).unwrap()
    }

    fn skill(&self) -> ProjectSkill {
        let mut skills = self.project().skills;
        assert_eq!(skills.len(), 1);
        skills.remove(0)
    }

    fn placed(&self) -> Vec<(String, String)> {
        let db = self.app.db();
        let mut query = db.prepare("SELECT agent_id, content_hash FROM deployments").unwrap();
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?))).unwrap();
        rows.collect::<rusqlite::Result<_>>().unwrap()
    }
}

#[test]
fn a_project_can_be_added_once() {
    let s = setup();
    let project = s.project();
    assert_eq!((project.name.as_str(), &project.path), ("site", &s.folder));
    assert!(project.exists && project.skills.is_empty());

    let code = |path: &Path| projects::add(&s.app, path, Kind::Project, None).unwrap_err().code;
    assert_eq!(code(&s.folder.join("../site")), Code::Conflict);
    assert_eq!(code(&s.app.home), Code::Invalid);
    assert_eq!(code(s.app.home.parent().unwrap()), Code::Invalid);
    assert_eq!(code(&s.app.data), Code::Invalid);
    assert_eq!(code(&s.app.home.join("nope")), Code::Io);
    fs::write(s.app.home.join("file"), "x").unwrap();
    assert_eq!(code(&s.app.home.join("file")), Code::Invalid);
}

#[test]
fn skills_are_compared_with_the_library() {
    let s = setup();
    write_skill(&s.in_project("pdf"), "one");
    let skill = s.skill();
    assert_eq!((skill.name.as_str(), skill.status), ("Shown", Status::ProjectOnly));
    assert_eq!((skill.agents, skill.slug), (vec!["claude-code".to_string()], None));

    s.add_to_library("pdf", "one");
    assert_eq!(s.skill().status, Status::Same);
    assert_eq!(s.skill().slug.as_deref(), Some("pdf"));
    write_skill(&s.in_library("pdf"), "two");
    assert_eq!(s.skill().status, Status::BothChanged);
}

#[test]
fn the_recorded_hash_tells_which_side_changed() {
    let s = setup();
    s.add_to_library("pdf", "one");
    s.deploy("pdf");
    assert_eq!(s.skill().status, Status::Same);
    write_skill(&s.in_project("pdf"), "two");
    assert_eq!(s.skill().status, Status::ProjectNewer);
    write_skill(&s.in_library("pdf"), "three");
    assert_eq!(s.skill().status, Status::BothChanged);
    write_skill(&s.in_project("pdf"), "one");
    assert_eq!(s.skill().status, Status::LibraryNewer);
}

#[test]
fn a_link_into_the_library_is_the_same_and_stays_a_link() {
    let s = setup();
    s.add_to_library("pdf", "one");
    // Another folder name shows that the link decides, not the name.
    let link = s.in_project("other-name");
    files::link_folder(&s.in_library("pdf"), &link).unwrap();
    let skill = s.skill();
    assert_eq!((skill.status, skill.slug.as_deref()), (Status::Same, Some("pdf")));

    projects::push(&s.app, &s.id, &link, NO).unwrap();
    projects::pull(&s.app, &s.id, &link, NO).unwrap();
    assert!(files::is_link(&link));
    assert!(s.placed().is_empty());
}

#[test]
fn shared_and_grouped_folders_list_each_skill_once() {
    let s = setup();
    fs::create_dir(s.app.home.join(".warp")).unwrap();
    fs::create_dir(s.app.home.join(".cline")).unwrap();
    write_skill(&s.folder.join(".agents/skills/shared"), "x");
    write_skill(&s.folder.join(".claude/skills/group/inside"), "x");
    let skills = s.project().skills;
    assert_eq!(skills.len(), 2);
    assert_eq!(skills[0].agents, ["cline", "warp"]);
    assert_eq!(skills[1].path, s.folder.join(".claude/skills/group/inside"));
}

#[test]
fn a_linked_folder_holds_skills_directly() {
    let s = setup();
    let folder = s.app.home.join("my-skills");
    write_skill(&folder.join("pdf"), "x");
    projects::add(&s.app, &folder, Kind::Linked, Some("Mine")).unwrap();
    let linked = projects::list(&s.app).unwrap().remove(1);
    assert_eq!((linked.kind, linked.name.as_str()), (Kind::Linked, "Mine"));
    assert_eq!(linked.skills[0].path, folder.join("pdf"));
}

#[test]
fn a_missing_project_is_reported_and_never_created_again() {
    let s = setup();
    s.add_to_library("pdf", "one");
    s.deploy("pdf");
    let path = s.in_project("pdf");
    fs::remove_dir_all(&s.folder).unwrap();
    assert!(!s.project().exists && s.project().skills.is_empty());
    assert_eq!(projects::push(&s.app, &s.id, &path, YES).unwrap_err().code, Code::NotFound);
    assert_eq!(projects::pull(&s.app, &s.id, &path, YES).unwrap_err().code, Code::NotFound);
    assert!(!s.folder.exists());
}

#[test]
fn push_replaces_an_unchanged_copy_and_keeps_the_old_one() {
    let s = setup();
    s.add_to_library("pdf", "one");
    s.deploy("pdf");
    write_skill(&s.in_library("pdf"), "two");
    projects::push(&s.app, &s.id, &s.in_project("pdf"), NO).unwrap();

    assert!(read(&s.in_project("pdf")).ends_with("two"));
    assert_eq!(s.skill().status, Status::Same);
    let hash = files::hash_folder(&s.in_library("pdf")).unwrap();
    assert_eq!(s.placed(), [("claude-code".to_string(), hash)]);
    let trash = parked::list(&s.app, parked::Kind::Trash).unwrap();
    assert!(read(&parked::stored_path(&s.app, &trash[0].id, 0)).ends_with("one"));
}

#[test]
fn push_asks_before_it_discards_project_changes() {
    let s = setup();
    s.add_to_library("pdf", "library");
    write_skill(&s.in_project("pdf"), "mine");
    let path = s.in_project("pdf");
    let error = projects::push(&s.app, &s.id, &path, NO).unwrap_err();
    assert_eq!(error.code, Code::NeedsConfirmation);
    assert!(read(&path).ends_with("mine"));
    assert!(parked::list(&s.app, parked::Kind::Trash).unwrap().is_empty());

    projects::push(&s.app, &s.id, &path, YES).unwrap();
    assert!(read(&path).ends_with("library"));
    // The new row lets the next comparison tell who changed.
    assert_eq!(s.placed().len(), 1);
    write_skill(&path, "again");
    assert_eq!(s.skill().status, Status::ProjectNewer);
}

#[cfg(unix)]
#[test]
fn a_failed_push_brings_the_old_copy_back() {
    let s = setup();
    s.add_to_library("pdf", "one");
    s.deploy("pdf");
    // Copying refuses a link that leaves the skill.
    std::os::unix::fs::symlink("/etc", s.in_library("pdf").join("outside")).unwrap();
    let path = s.in_project("pdf");
    assert!(projects::push(&s.app, &s.id, &path, YES).is_err());
    assert!(read(&path).ends_with("one"));
    assert!(parked::list(&s.app, parked::Kind::Trash).unwrap().is_empty());
    assert_eq!(s.skill().status, Status::LibraryNewer);
}

#[test]
fn only_listed_skills_can_be_copied() {
    let s = setup();
    write_skill(&s.app.home.join("secret"), "x");
    write_skill(&s.in_project("pdf"), "x");
    let outside = s.folder.join("../../secret");
    assert_eq!(projects::pull(&s.app, &s.id, &outside, YES).unwrap_err().code, Code::NotFound);
    assert_eq!(projects::push(&s.app, &s.id, &outside, YES).unwrap_err().code, Code::NotFound);
    // Listed, but the library has nothing to push.
    let path = s.in_project("pdf");
    assert_eq!(projects::push(&s.app, &s.id, &path, YES).unwrap_err().code, Code::NotFound);
}

#[test]
fn pull_asks_before_it_changes_the_library_or_other_places() {
    let s = setup();
    s.add_to_library("pdf", "one");
    s.deploy("pdf");
    let path = s.in_project("pdf");
    write_skill(&path, "mine");
    s.app
        .db()
        .execute(
            "INSERT INTO deployments (slug, agent_id, path, mode, content_hash)
             VALUES ('pdf', 'codex', '/other/pdf', 'link', 'h')",
            [],
        )
        .unwrap();
    let error = projects::pull(&s.app, &s.id, &path, NO).unwrap_err();
    assert_eq!((error.code, error.details), (Code::NeedsConfirmation, vec!["/other/pdf".into()]));

    write_skill(&s.in_library("pdf"), "two");
    let only_shared = Confirm { shared: true, edited: false, danger: false };
    let error = projects::pull(&s.app, &s.id, &path, only_shared).unwrap_err();
    assert_eq!((error.code, error.details), (Code::NeedsConfirmation, vec!["pdf".into()]));
    assert!(read(&s.in_library("pdf")).ends_with("two"));
}

#[test]
fn removing_a_project_only_forgets_it() {
    let s = setup();
    s.add_to_library("pdf", "one");
    s.deploy("pdf");
    projects::remove(&s.app, &s.id).unwrap();
    assert!(projects::list(&s.app).unwrap().is_empty());
    assert!(s.placed().is_empty());
    assert!(s.in_project("pdf").join("SKILL.md").exists());
    assert_eq!(projects::remove(&s.app, &s.id).unwrap_err().code, Code::NotFound);
}

#[test]
fn projects_can_be_renamed_and_ordered() {
    let s = setup();
    let other = s.app.home.join("other");
    fs::create_dir(&other).unwrap();
    let other = projects::add(&s.app, &other, Kind::Project, None).unwrap();
    projects::rename(&s.app, &s.id, " Shop ").unwrap();
    projects::order(&s.app, &[other]).unwrap();
    let names: Vec<_> = projects::list(&s.app).unwrap().into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["other", "Shop"]);
    assert_eq!(projects::rename(&s.app, &s.id, " ").unwrap_err().code, Code::Invalid);
    assert_eq!(projects::rename(&s.app, "nope", "x").unwrap_err().code, Code::NotFound);
}

#[test]
fn find_looks_a_few_levels_deep_and_skips_big_folders() {
    let s = setup();
    let home = &s.app.home;
    for project in [
        "work/site",
        "code/a",
        "code/x/y/deep",
        "code/x/y/z/too-deep",
        "code/node_modules/pkg",
        "code/target/build",
        "Library/thing",
        ".hidden/thing",
    ] {
        fs::create_dir_all(home.join(project).join(".claude/skills")).unwrap();
    }
    // Home has global skills, but it is not a project.
    fs::create_dir_all(home.join(".claude/skills")).unwrap();
    files::link_folder(&home.join("code/a"), &home.join("code/link")).unwrap();

    let found = projects::find(&s.app, home).unwrap();
    assert_eq!(found, [home.join("code/a"), home.join("code/x/y/deep")]);
    assert_eq!(projects::find(&s.app, &home.join("nope")).unwrap_err().code, Code::Io);
}
