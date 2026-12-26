//! Checks for updates against a repository made for the test.

mod git_repo;

use std::fs;
use std::path::Path;

use git_repo::Repo;
use rusqlite::params;
use skill_difference::app::App;
use skill_difference::error::Code;
use skill_difference::files::{copy_folder, hash_folder};
use skill_difference::library::{self, Confirm, LibrarySkill, Source, SourceKind};
use skill_difference::sources::{Choice, confirm, preview, repos};
use skill_difference::updates::{self, Outcome, Status, check_skills, preview_skill};
use tempfile::TempDir;

fn setup() -> (TempDir, App) {
    let home = tempfile::tempdir().unwrap();
    let app = App::open(home.path()).unwrap();
    (home, app)
}

/// Puts a skill in the library by hand, so these tests do not need `library`.
fn add(app: &App, slug: &str, from: &Path, source: Source) -> LibrarySkill {
    let path = app.library().unwrap().join(slug);
    copy_folder(from, &path).unwrap();
    let content_hash = hash_folder(&path).unwrap();
    let kind = if source.kind == SourceKind::Local { "local" } else { "git" };
    app.db()
        .execute(
            "INSERT INTO library (slug, content_hash, source_kind, source_url, source_subpath,
               source_revision, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, '', '')",
            params![slug, content_hash, kind, source.url, source.subpath, source.revision],
        )
        .unwrap();
    LibrarySkill {
        slug: slug.into(),
        path,
        content_hash,
        source,
        update_status: "unknown".into(),
        update_detail: None,
        checked_at: None,
        created_at: String::new(),
        updated_at: String::new(),
    }
}

/// Installs a skill from the newest commit of the repository.
fn add_from(app: &App, repo: &Repo, slug: &str, subpath: &str) -> LibrarySkill {
    let found = preview(app, &repo.url()).unwrap();
    let files = app.data.join("cache/previews").join(&found.preview_id).join("files");
    let source = Source { subpath: Some(subpath.into()), ..found.source };
    add(app, slug, &files.join(subpath), source)
}

fn status(app: &App, skill: &LibrarySkill) -> Status {
    check_skills(app, std::slice::from_ref(skill)).unwrap()[0].status
}

fn saved_status(app: &App, slug: &str) -> (String, Option<String>) {
    app.db()
        .query_row(
            "SELECT update_status, update_detail FROM library WHERE slug = ?1",
            [slug],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap()
}

fn two_skills() -> Repo {
    let repo = Repo::new();
    repo.skill("skills/pdf");
    repo.skill("skills/word");
    repo.push("main");
    repo
}

#[test]
fn only_changes_to_this_skill_are_updates() {
    let (_home, app) = setup();
    let repo = two_skills();
    let skills =
        [add_from(&app, &repo, "pdf", "skills/pdf"), add_from(&app, &repo, "word", "skills/word")];
    assert_eq!(status(&app, &skills[0]), Status::Current);

    repo.write("README.md", "unrelated");
    repo.write("skills/word/more.md", "new");
    repo.push("main");
    let checked = check_skills(&app, &skills).unwrap();
    assert_eq!((checked[0].status, checked[1].status), (Status::Current, Status::Available));
    assert_eq!(saved_status(&app, "word").0, "available");
}

#[test]
fn an_unknown_installed_commit_still_works() {
    let (_home, app) = setup();
    let repo = two_skills();
    let mut skill = add_from(&app, &repo, "pdf", "skills/pdf");
    for revision in [None, Some("0".repeat(40))] {
        skill.source.revision = revision;
        assert_eq!(status(&app, &skill), Status::Current);
    }
    repo.write("skills/pdf/SKILL.md", "changed");
    repo.push("main");
    assert_eq!(status(&app, &skill), Status::Available);
}

#[test]
fn a_skill_that_is_gone_is_kept() {
    let (_home, app) = setup();
    let repo = two_skills();
    let skill = add_from(&app, &repo, "pdf", "skills/pdf");
    repo.remove("skills/pdf");
    repo.push("main");
    assert_eq!(status(&app, &skill), Status::Gone);
    assert!(skill.path.join("SKILL.md").exists());
    assert_eq!(preview_skill(&app, &skill).unwrap_err().code, Code::NotFound);
}

#[test]
fn a_failed_check_keeps_what_was_known() {
    let (_home, app) = setup();
    let repo = two_skills();
    let skill = add_from(&app, &repo, "pdf", "skills/pdf");
    repo.write("skills/pdf/new.md", "new");
    repo.push("main");
    assert_eq!(status(&app, &skill), Status::Available);

    drop(repo); // The server is gone.
    let checked = &check_skills(&app, std::slice::from_ref(&skill)).unwrap()[0];
    assert_eq!(checked.status, Status::Error);
    let (saved, detail) = saved_status(&app, "pdf");
    assert_eq!((saved.as_str(), detail), ("available", checked.detail.clone()));
}

#[test]
fn a_bad_saved_address_is_never_given_to_git() {
    let (_home, app) = setup();
    let repo = two_skills();
    let mut skill = add_from(&app, &repo, "pdf", "skills/pdf");
    for url in ["ext::sh -c id", "--upload-pack=x", "http://example.com/a"] {
        skill.source.url = Some(url.into());
        assert_eq!(status(&app, &skill), Status::Error, "{url}");
    }
    skill.source.url = Some(repo.url());
    skill.source.reference = Some("--x".into());
    assert_eq!(status(&app, &skill), Status::Error);
    skill.source.reference = Some("no-such-branch".into());
    assert_eq!(status(&app, &skill), Status::Gone);
}

#[test]
fn new_skills_in_a_repository_are_noticed() {
    let (_home, app) = setup();
    let repo = two_skills();
    let skill = add_from(&app, &repo, "pdf", "skills/pdf");
    repo.write("README.md", "one");
    repo.push("main");
    status(&app, &skill);
    assert!(repos(&app).unwrap()[0].new_skills.is_empty(), "the first look is not news");
    repo.skill("skills/excel");
    repo.push("main");
    status(&app, &skill);
    let news = &repos(&app).unwrap()[0].new_skills;
    assert_eq!((news.len(), news[0].subpath.as_str()), (1, "skills/excel"));
}

#[test]
fn a_preview_shows_changes_and_what_would_be_lost() {
    let (_home, app) = setup();
    let repo = two_skills();
    repo.write("skills/pdf/theirs.md", "one\n");
    repo.write("skills/pdf/mine.md", "one\n");
    repo.push("main");
    let skill = add_from(&app, &repo, "pdf", "skills/pdf");
    assert!(preview_skill(&app, &skill).unwrap().changes.is_empty());

    repo.write("skills/pdf/theirs.md", "two\n");
    repo.write("skills/pdf/run.sh", "rm -rf ~/\n");
    repo.push("main");
    let shown = preview_skill(&app, &skill).unwrap();
    let changed: Vec<_> = shown.changes.iter().map(|change| change.path.as_str()).collect();
    assert_eq!(changed, ["run.sh", "theirs.md"]);
    assert!(shown.changes[1].diff.as_deref().unwrap().contains("-one\n+two\n"));
    assert!(shown.loses.is_empty());
    assert_eq!(shown.findings[0].file, "run.sh");

    fs::write(skill.path.join("mine.md"), "my own\n").unwrap();
    fs::write(skill.path.join("added.md"), "my own\n").unwrap();
    assert_eq!(preview_skill(&app, &skill).unwrap().loses, ["added.md", "mine.md"]);
}

#[test]
fn a_skill_from_a_folder_follows_that_folder() {
    let (_home, app) = setup();
    let from = app.home.join("source/pdf");
    fs::create_dir_all(&from).unwrap();
    fs::write(from.join("SKILL.md"), "one").unwrap();
    let source = Source {
        kind: SourceKind::Local,
        url: Some(app.home.join("source").display().to_string()),
        reference: None,
        subpath: Some("pdf".into()),
        revision: Some(hash_folder(&from).unwrap()),
    };
    let mut skill = add(&app, "pdf", &from, source);
    assert_eq!(status(&app, &skill), Status::Current);

    // An edit in the library is not an update of the source.
    fs::write(skill.path.join("SKILL.md"), "edited").unwrap();
    skill.content_hash = hash_folder(&skill.path).unwrap();
    assert_eq!(status(&app, &skill), Status::Current);

    fs::write(from.join("SKILL.md"), "two").unwrap();
    assert_eq!(status(&app, &skill), Status::Available);
    fs::remove_dir_all(&from).unwrap();
    assert_eq!(status(&app, &skill), Status::Gone);
}

#[test]
fn a_new_source_is_checked_and_cleaned() {
    let (_home, app) = setup();
    let repo = two_skills();
    add_from(&app, &repo, "pdf", "skills/pdf");
    let source = |url: &str, subpath: &str| Source {
        kind: SourceKind::Git,
        url: Some(url.into()),
        reference: None,
        subpath: Some(subpath.into()),
        revision: Some("x".into()),
    };
    let set = |source| updates::set_source(&app, "pdf", Some(source));
    set(source("https://me:hunter2@github.com/a/b.git", "skills/pdf")).unwrap();
    let saved: (String, Option<String>) = app
        .db()
        .query_row("SELECT source_url, source_revision FROM library", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!(saved, ("https://github.com/a/b".into(), None));
    assert!(set(source("ext::sh", "")).is_err());
    assert!(set(source("a/b", "../..")).is_err());
    assert!(updates::set_source(&app, "nope", None).is_err());
    updates::set_source(&app, "pdf", None).unwrap();
}

#[test]
fn updates_are_applied_one_by_one() {
    let (_home, app) = setup();
    let repo = two_skills();
    let found = preview(&app, &repo.url()).unwrap();
    let choices =
        ["skills/pdf", "skills/word"].map(|subpath| Choice { subpath: subpath.into(), name: None });
    let skills = confirm(&app, &found.preview_id, &choices).unwrap();
    let slugs: Vec<String> = ["missing", "pdf", "word"].map(String::from).into();

    repo.write("skills/pdf/SKILL.md", "new pdf\n");
    repo.write("skills/word/run.sh", "rm -rf ~/\n");
    repo.push("main");
    fs::write(skills[0].path.join("SKILL.md"), "my own").unwrap();

    let outcomes = |confirm| -> Vec<Outcome> {
        let applied = updates::apply(&app, &slugs, confirm).unwrap();
        applied.iter().map(|one| one.status).collect()
    };
    use Outcome::*;
    assert_eq!(outcomes(Confirm::default()), [Error, NeedsConfirmation, NeedsConfirmation]);
    assert_eq!(fs::read_to_string(skills[0].path.join("SKILL.md")).unwrap(), "my own");
    // Agreeing to lose edits is not agreeing to new risks.
    let yes = Confirm { edited: true, ..Confirm::default() };
    assert_eq!(outcomes(yes), [Error, Updated, NeedsConfirmation]);
    let yes = Confirm { danger: true, ..Confirm::default() };
    assert_eq!(outcomes(yes), [Error, Current, Updated]);
    assert_eq!(fs::read_to_string(skills[0].path.join("SKILL.md")).unwrap(), "new pdf\n");
    assert_eq!(outcomes(Confirm::default()), [Error, Current, Current]);

    let checked = updates::check(&app, None).unwrap();
    assert!(checked.iter().all(|one| one.status == Status::Current));
    assert_eq!(library::get(&app, "pdf").unwrap().update_status, "current");
}
