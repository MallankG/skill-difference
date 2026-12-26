//! Labels and presets, in made-up home folders.

use skill_difference::app::App;
use skill_difference::error::Code;
use skill_difference::library::Confirm;
use skill_difference::organize::presets::{self, PresetDraft};
use skill_difference::organize::{self, LabelChange};
use tempfile::TempDir;

fn setup() -> (TempDir, App) {
    let home = TempDir::new().unwrap();
    let app = App::open(home.path()).unwrap();
    (home, app)
}

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

fn add_tags(app: &App, ids: &[&str], tags: &[&str]) {
    let change = LabelChange { add_tags: list(tags), ..Default::default() };
    organize::label(app, &list(ids), &change).unwrap();
}

fn tags(app: &App, id: &str) -> Vec<String> {
    organize::labels(app).unwrap().remove(id).unwrap_or_default().tags
}

fn add_to_library(app: &App, slugs: &[&str]) {
    for slug in slugs {
        app.db()
            .execute(
                "INSERT INTO library (slug, content_hash, source_kind, created_at, updated_at)
                 VALUES (?1, 'h', 'local', '', '')",
                [slug],
            )
            .unwrap();
    }
}

fn draft(name: &str, slugs: &[&str]) -> PresetDraft {
    PresetDraft { name: name.into(), slugs: list(slugs), ..Default::default() }
}

#[test]
fn a_label_changes_only_what_is_given() {
    let (_home, app) = setup();
    let ids = list(&["lib:pdf", "disk:0123456789abcdef"]);
    let change = LabelChange {
        note: Some("For work".into()),
        starred: Some(true),
        add_tags: list(&["office", "Work"]),
        ..Default::default()
    };
    organize::label(&app, &ids, &change).unwrap();
    let change =
        LabelChange { starred: Some(false), remove_tags: list(&["WORK"]), ..Default::default() };
    organize::label(&app, &ids[..1], &change).unwrap();

    let labels = organize::labels(&app).unwrap();
    let pdf = &labels["lib:pdf"];
    assert_eq!((pdf.note.as_str(), pdf.starred), ("For work", false));
    assert_eq!(pdf.tags, ["office"]);
    assert!(labels[&ids[1]].starred);
    assert_eq!(labels[&ids[1]].tags, ["office", "Work"]);
}

#[test]
fn a_bad_tag_changes_nothing() {
    let (_home, app) = setup();
    for bad in ["", "  ", "a\tb", &"x".repeat(41)] {
        let change = LabelChange {
            note: Some("x".into()),
            add_tags: list(&["good", bad]),
            ..Default::default()
        };
        let error = organize::label(&app, &list(&["lib:pdf"]), &change).unwrap_err();
        assert_eq!(error.code, Code::Invalid);
    }
    let error = organize::label(&app, &list(&["pdf"]), &LabelChange::default()).unwrap_err();
    assert_eq!(error.code, Code::Invalid);
    assert!(organize::labels(&app).unwrap().is_empty());
}

#[test]
fn the_same_tag_in_other_letters_is_one_tag() {
    let (_home, app) = setup();
    add_tags(&app, &["lib:a"], &["PDF"]);
    add_tags(&app, &["lib:a", "lib:b"], &[" pdf "]);
    assert_eq!(tags(&app, "lib:a"), ["PDF"]);
    assert_eq!(tags(&app, "lib:b"), ["PDF"]);
}

#[test]
fn renaming_to_an_existing_tag_merges_them() {
    let (_home, app) = setup();
    add_tags(&app, &["lib:a"], &["old", "new"]);
    add_tags(&app, &["lib:b"], &["old"]);
    organize::rename_tag(&app, "OLD", "New").unwrap();
    assert_eq!(tags(&app, "lib:a"), ["new"]);
    assert_eq!(tags(&app, "lib:b"), ["new"]);

    organize::rename_tag(&app, "new", "NEW").unwrap();
    assert_eq!(tags(&app, "lib:a"), ["NEW"]);
    organize::rename_tag(&app, "NEW", "NEW").unwrap();
    assert_eq!(tags(&app, "lib:b"), ["NEW"]);
    assert_eq!(organize::rename_tag(&app, "old", "x").unwrap_err().code, Code::NotFound);
}

#[test]
fn a_deleted_tag_leaves_every_skill() {
    let (_home, app) = setup();
    add_tags(&app, &["lib:a", "lib:b"], &["one", "two"]);
    organize::delete_tag(&app, "One").unwrap();
    assert_eq!(tags(&app, "lib:a"), ["two"]);
    assert_eq!(tags(&app, "lib:b"), ["two"]);
    assert_eq!(organize::delete_tag(&app, "one").unwrap_err().code, Code::NotFound);
}

#[test]
fn presets_keep_their_skills_in_order() {
    let (_home, app) = setup();
    add_to_library(&app, &["a", "b", "c"]);
    let mut preset = draft(" Writing ", &["c", "a", "c"]);
    preset.description = Some("For texts".into());
    preset.icon = Some("pen".into());
    let id = presets::save(&app, &preset).unwrap();

    let saved = presets::list(&app).unwrap().remove(0);
    assert_eq!((saved.name.as_str(), saved.slugs), ("Writing", list(&["c", "a"])));

    let update = PresetDraft {
        id: Some(id.clone()),
        icon: Some(String::new()),
        ..draft("Texts", &["b", "c"])
    };
    assert_eq!(presets::save(&app, &update).unwrap(), id);
    let saved = presets::list(&app).unwrap().remove(0);
    assert_eq!((saved.name.as_str(), saved.slugs), ("Texts", list(&["b", "c"])));
    assert_eq!((saved.description.as_str(), saved.icon), ("For texts", None));
}

#[test]
fn a_refused_preset_changes_nothing() {
    let (_home, app) = setup();
    add_to_library(&app, &["a"]);
    let id = presets::save(&app, &draft("One", &["a"])).unwrap();
    let before = presets::list(&app).unwrap();

    let taken = presets::save(&app, &draft("one", &[])).unwrap_err();
    assert_eq!(taken.code, Code::Conflict);
    let unknown = PresetDraft { id: Some(id), ..draft("New", &["a", "nope"]) };
    let unknown = presets::save(&app, &unknown).unwrap_err();
    assert_eq!((unknown.code, unknown.details), (Code::NotFound, list(&["nope"])));
    let missing = PresetDraft { id: Some("nope".into()), ..draft("New", &[]) };
    assert_eq!(presets::save(&app, &missing).unwrap_err().code, Code::NotFound);
    assert_eq!(presets::list(&app).unwrap(), before);
}

#[test]
fn presets_can_be_ordered_and_deleted() {
    let (_home, app) = setup();
    let ids: Vec<String> = ["A", "B", "C"]
        .iter()
        .map(|name| presets::save(&app, &draft(name, &[])).unwrap())
        .collect();
    presets::order(&app, &[ids[2].clone(), ids[0].clone()]).unwrap();
    let names = |app: &App| {
        presets::list(app).unwrap().into_iter().map(|preset| preset.name).collect::<Vec<_>>()
    };
    assert_eq!(names(&app), ["C", "A", "B"]);
    presets::delete(&app, &ids[0]).unwrap();
    assert_eq!(names(&app), ["C", "B"]);
    assert_eq!(presets::delete(&app, &ids[0]).unwrap_err().code, Code::NotFound);
}

#[test]
fn a_preset_without_skills_has_nothing_to_add_or_remove() {
    let (_home, app) = setup();
    let id = presets::save(&app, &draft("Empty", &[])).unwrap();
    assert_eq!(presets::add_to(&app, &id, &[], None).unwrap_err().code, Code::Invalid);
    assert!(presets::remove_from(&app, &id, &[], Confirm::default()).unwrap().is_empty());
    let missing = presets::add_to(&app, "nope", &[], None).unwrap_err();
    assert_eq!(missing.code, Code::NotFound);
}
