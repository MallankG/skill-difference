//! Checks costs, duplicates and unused skills.

use std::fs;

use serde_json::json;
use skill_difference::agents::built_in;
use skill_difference::app::App;
use skill_difference::insights::{Cost, DuplicateKind, cost, duplicates, unused};
use skill_difference::scan::{Skill, disk_id, scan};
use skill_difference::usage;
use tempfile::TempDir;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

fn home() -> (TempDir, App) {
    let folder = TempDir::new().unwrap();
    let app = App::open(folder.path()).unwrap();
    usage::allow(&app, true).unwrap();
    (folder, app)
}

fn add_skill(app: &App, folder: &str, name: &str, body: &str) -> String {
    let folder = app.home.join(folder);
    fs::create_dir_all(&folder).unwrap();
    let text = format!("---\nname: {name}\ndescription: Test\n---\n{body}");
    fs::write(folder.join("SKILL.md"), text).unwrap();
    disk_id(&folder)
}

fn skills(app: &App) -> Vec<Skill> {
    scan(&app.home, &built_in()).skills
}

/// A Claude Code log that starts and uses `skill` this many days ago.
fn add_log(app: &App, file: &str, days: i64, skill: &str) {
    let time = (OffsetDateTime::now_utc() - Duration::days(days)).format(&Rfc3339).unwrap();
    let line = json!({ "type": "assistant", "timestamp": time, "cwd": "/work", "message": {
        "content": [{ "type": "tool_use", "id": file, "name": "Skill",
            "input": { "skill": skill } }] } });
    let folder = app.home.join(".claude/projects/-work");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{file}.jsonl")), format!("{line}\n")).unwrap();
}

#[test]
fn cost_counts_the_description_and_the_text() {
    let file = "---\nname: pdf\ndescription: ignored here\n---\n12345678";
    // "pdf" and "hello" are 8 characters.
    assert_eq!(cost(Some("hello"), file), Cost { always: 2, on_use: 2 });
    assert_eq!(cost(Some("hello!"), file).always, 3);
    // Three Japanese characters are about two tokens.
    assert_eq!(cost(None, "日本語"), Cost { always: 0, on_use: 2 });
    assert_eq!(cost(None, ""), Cost::default());
}

#[test]
fn tells_identical_copies_from_skills_with_the_same_name() {
    let (_folder, app) = home();
    let first = add_skill(&app, ".claude/skills/pdf", "pdf", "one");
    let copy = add_skill(&app, ".codex/skills/pdf", "pdf", "one");
    // The same size, but other text.
    let other = add_skill(&app, ".cursor/skills/pdf", "PDF", "two");
    add_skill(&app, ".claude/skills/alone", "alone", "one");
    fs::write(app.home.join(".codex/skills/pdf/.DS_Store"), "system file").unwrap();

    let sorted = |mut ids: Vec<String>| {
        ids.sort();
        ids
    };
    let groups = duplicates(&skills(&app));
    assert_eq!(groups.len(), 2);
    for group in groups {
        let expected = match group.kind {
            DuplicateKind::Identical => vec![first.clone(), copy.clone()],
            DuplicateKind::SameName => vec![first.clone(), copy.clone(), other.clone()],
        };
        assert_eq!(sorted(group.ids), sorted(expected));
    }
}

#[test]
fn nothing_is_unused_without_data() {
    let (_folder, app) = home();
    let id = add_skill(&app, ".claude/skills/pdf", "pdf", "");
    let result = unused(&app, &skills(&app), 30).unwrap();
    assert_eq!((result.ids.len(), result.unknown_ids), (0, vec![id.clone()]));
    assert_eq!(result.tracked_since, None);

    // The logs start yesterday, so they say nothing about a month.
    add_log(&app, "a", 1, "other");
    usage::refresh(&app).unwrap();
    let result = unused(&app, &skills(&app), 30).unwrap();
    assert_eq!((result.ids.len(), result.unknown_ids), (0, vec![id]));
    assert!(result.tracked_since.is_some());
}

#[test]
fn finds_unused_skills_when_the_logs_cover_the_period() {
    let (_folder, app) = home();
    let old = add_skill(&app, ".claude/skills/old", "old", "");
    add_skill(&app, ".claude/skills/fresh", "fresh", "");
    let no_log = add_skill(&app, ".cursor/skills/no-log", "no-log", "");
    add_log(&app, "a", 40, "old");
    add_log(&app, "b", 2, "fresh");
    usage::refresh(&app).unwrap();

    let result = unused(&app, &skills(&app), 30).unwrap();
    assert_eq!(result.ids, [old]);
    assert_eq!(result.unknown_ids, [no_log]);

    // Claude Code deletes logs after 30 days, so a log from 40 days ago does
    // not show what else happened then.
    assert!(unused(&app, &skills(&app), 35).unwrap().ids.is_empty());
}

#[test]
fn a_gap_in_reading_or_old_counts_make_it_unknown() {
    let (_folder, app) = home();
    add_skill(&app, ".claude/skills/old", "old", "");
    add_log(&app, "a", 40, "other");
    usage::refresh(&app).unwrap();
    assert_eq!(unused(&app, &skills(&app), 7).unwrap().ids.len(), 1);

    // Nobody read the logs for two months. The last 30 days are still there.
    let long_ago = (OffsetDateTime::now_utc() - Duration::days(60)).format(&Rfc3339).unwrap();
    app.set_setting("usage_since:claude-code", Some("2020-01-01T00:00:00Z")).unwrap();
    app.set_setting("usage_checked:claude-code", Some(&long_ago)).unwrap();
    assert!(unused(&app, &skills(&app), 7).unwrap().ids.is_empty());
    usage::refresh(&app).unwrap();
    assert_eq!(unused(&app, &skills(&app), 7).unwrap().ids.len(), 1);
    assert!(unused(&app, &skills(&app), 45).unwrap().ids.is_empty());
}
