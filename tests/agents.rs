//! Changes agents in made-up home folders.

use std::fs;

use skill_difference::agents::{self, Agent, AgentChange, AgentRow};
use skill_difference::app::App;
use skill_difference::error::Code;
use tempfile::TempDir;

fn setup() -> (TempDir, App) {
    let home = TempDir::new().unwrap();
    let app = App::open(home.path()).unwrap();
    (home, app)
}

/// Reads the change from JSON, the way the page sends it.
fn change(json: serde_json::Value) -> AgentChange {
    serde_json::from_value(json).unwrap()
}

fn save(app: &App, json: serde_json::Value) -> Result<(), Code> {
    agents::save(app, change(json)).map_err(|error| error.code)
}

fn active(app: &App, id: &str) -> Option<Agent> {
    agents::active(app).unwrap().into_iter().find(|agent| agent.id == id)
}

fn row(app: &App, id: &str) -> AgentRow {
    agents::rows(app).unwrap().into_iter().find(|row| row.id == id).unwrap()
}

fn add_deployment(app: &App, slug: &str, agent: &str, project: &str) {
    let db = app.db();
    if !project.is_empty() {
        db.execute(
            "INSERT INTO projects (id, name, path, kind, position) VALUES (?1, 'x', '/x', 'project', 0)",
            [project],
        )
        .unwrap();
    }
    db.execute(
        "INSERT OR IGNORE INTO library (slug, content_hash, source_kind, created_at, updated_at)
         VALUES (?1, 'h', 'local', '', '')",
        [slug],
    )
    .unwrap();
    db.execute(
        "INSERT INTO deployments (slug, agent_id, project_id, path, mode, content_hash)
         VALUES (?1, ?2, ?3, '/somewhere', 'link', 'h')",
        [slug, agent, project],
    )
    .unwrap();
}

#[test]
fn without_changes_every_built_in_agent_is_active() {
    let (_home, app) = setup();
    let ids = |agents: Vec<Agent>| agents.into_iter().map(|agent| agent.id).collect::<Vec<_>>();
    assert_eq!(ids(agents::active(&app).unwrap()), ids(agents::built_in()));
    let row = row(&app, "cursor");
    assert!(row.enabled && !row.installed && !row.custom);
    assert_eq!(row.default_skills_dir.as_deref(), Some(".cursor/skills"));
}

#[test]
fn a_changed_folder_is_used_until_it_is_reset() {
    let (home, app) = setup();
    let outside = TempDir::new().unwrap();
    let folder = outside.path().join("skills");
    save(&app, serde_json::json!({"id": "cursor", "skills_dir": folder, "icon": "star"})).unwrap();

    let agent = active(&app, "cursor").unwrap();
    assert_eq!(agent.skill_roots(&app.home), [folder]);
    assert!(agent.is_installed(home.path()));
    assert_eq!(row(&app, "cursor").default_skills_dir.as_deref(), Some(".cursor/skills"));

    // A change that leaves the folder out keeps it.
    save(&app, serde_json::json!({"id": "cursor", "enabled": true})).unwrap();
    assert!(active(&app, "cursor").unwrap().chosen_folder);

    save(&app, serde_json::json!({"id": "cursor", "skills_dir": null})).unwrap();
    let row = row(&app, "cursor");
    assert_eq!((row.skills_dir.as_str(), row.installed), (".cursor/skills", false));
    assert_eq!(row.icon.as_deref(), Some("star"));
}

#[test]
fn a_plain_folder_name_means_inside_home() {
    let (_home, app) = setup();
    save(&app, serde_json::json!({"id": "goose", "skills_dir": ".config/mine"})).unwrap();
    let agent = active(&app, "goose").unwrap();
    assert_eq!(agent.skills_dir, "~/.config/mine");
    assert_eq!(agent.skill_roots(&app.home), [app.home.join(".config/mine")]);
}

#[test]
fn a_disabled_agent_is_listed_but_not_active() {
    let (_home, app) = setup();
    save(&app, serde_json::json!({"id": "cursor", "enabled": false})).unwrap();
    assert!(active(&app, "cursor").is_none());
    assert!(!row(&app, "cursor").enabled);
}

#[test]
fn dangerous_folders_are_refused() {
    let (_home, app) = setup();
    fs::write(app.home.join("file"), "x").unwrap();
    let home = app.home.to_str().unwrap().to_string();
    let around_home = app.home.parent().unwrap().to_str().unwrap().to_string();
    let top = app.home.ancestors().last().unwrap().to_str().unwrap().to_string();
    let bad = [
        "",
        "  ",
        "~",
        "~/",
        ".",
        "~/x/..",
        "~/.skill-difference",
        "~/.skill-difference/library/x",
        "~/file",
        &home,
        &around_home,
        &top,
    ];
    for folder in bad {
        let result = save(&app, serde_json::json!({"id": "cursor", "skills_dir": folder}));
        assert_eq!(result, Err(Code::Invalid), "{folder:?} was accepted");
    }
    let result = save(&app, serde_json::json!({"id": "cursor", "project_dir": "../x"}));
    assert_eq!(result, Err(Code::Invalid));
    assert!(!row(&app, "cursor").installed);
}

#[cfg(unix)]
#[test]
fn a_link_to_home_is_refused_too() {
    let (_home, app) = setup();
    std::os::unix::fs::symlink(&app.home, app.home.join("loop")).unwrap();
    let result = save(&app, serde_json::json!({"id": "cursor", "skills_dir": "~/loop"}));
    assert_eq!(result, Err(Code::Invalid));
    let inside = "~/loop/.skill-difference/new";
    let result = save(&app, serde_json::json!({"id": "cursor", "skills_dir": inside}));
    assert_eq!(result, Err(Code::Invalid));
}

#[test]
fn custom_agents_can_be_added_changed_and_deleted() {
    let (_home, app) = setup();
    let mine = serde_json::json!({
        "id": "my-tool", "custom_name": " My Tool ", "skills_dir": "~/tool", "project_dir": ".tool/skills"
    });
    save(&app, mine).unwrap();
    let agent = active(&app, "my-tool").unwrap();
    assert_eq!(
        (agent.name.as_str(), agent.project_dir.as_deref()),
        ("My Tool", Some(".tool/skills"))
    );
    let shown = row(&app, "my-tool");
    assert!(shown.custom && shown.installed && shown.default_skills_dir.is_none());

    save(&app, serde_json::json!({"id": "my-tool", "project_dir": null})).unwrap();
    assert_eq!(active(&app, "my-tool").unwrap().project_dir, None);
    let no_folder = serde_json::json!({"id": "my-tool", "skills_dir": null});
    assert_eq!(save(&app, no_folder), Err(Code::Invalid));

    agents::delete(&app, "my-tool").unwrap();
    assert!(active(&app, "my-tool").is_none());
    assert_eq!(agents::delete(&app, "my-tool").unwrap_err().code, Code::NotFound);
    assert_eq!(agents::delete(&app, "cursor").unwrap_err().code, Code::Invalid);
}

#[test]
fn custom_agents_need_a_good_id_name_and_folder() {
    let (_home, app) = setup();
    let add = |id: &str| {
        save(&app, serde_json::json!({"id": id, "custom_name": "X", "skills_dir": "~/x"}))
    };
    for bad in ["", "My Tool", "../x", "UPPER"] {
        assert_eq!(add(bad), Err(Code::Invalid), "{bad:?} was accepted");
    }
    assert_eq!(add("cursor"), Err(Code::Conflict));
    assert_eq!(save(&app, serde_json::json!({"id": "new", "enabled": true})), Err(Code::Invalid));
    assert_eq!(agents::rows(&app).unwrap().len(), 59);
}

#[test]
fn a_folder_with_our_skills_cannot_be_changed() {
    let (_home, app) = setup();
    add_deployment(&app, "pdf", "cursor", "");
    add_deployment(&app, "docs", "cursor", "some-project");

    let error =
        agents::save(&app, change(serde_json::json!({"id": "cursor", "skills_dir": "~/new"})))
            .unwrap_err();
    assert_eq!((error.code, error.details), (Code::Conflict, vec!["pdf".to_string()]));
    let error =
        agents::save(&app, change(serde_json::json!({"id": "cursor", "project_dir": "new"})))
            .unwrap_err();
    assert_eq!((error.code, error.details), (Code::Conflict, vec!["docs".to_string()]));

    // The same folder written differently, and other changes, are fine.
    let same = serde_json::json!({"id": "cursor", "skills_dir": "~/.cursor/skills", "icon": "x"});
    save(&app, same).unwrap();
}

#[test]
fn a_custom_agent_with_skills_cannot_be_deleted() {
    let (_home, app) = setup();
    save(&app, serde_json::json!({"id": "mine", "custom_name": "X", "skills_dir": "~/x"})).unwrap();
    add_deployment(&app, "pdf", "mine", "some-project");
    assert_eq!(agents::delete(&app, "mine").unwrap_err().code, Code::Conflict);
    assert!(active(&app, "mine").is_some());
}

#[test]
fn the_order_is_kept_and_changes_nothing_else() {
    let (_home, app) = setup();
    save(&app, serde_json::json!({"id": "codex", "enabled": false})).unwrap();
    agents::order(&app, &["warp".into(), "codex".into()]).unwrap();
    let rows = agents::rows(&app).unwrap();
    let first: Vec<_> = rows.iter().take(3).map(|row| row.id.as_str()).collect();
    assert_eq!(first, ["warp", "codex", "cursor"]);
    assert_eq!(rows.len(), 59);
    assert!(!rows[1].enabled);
    assert_eq!(agents::order(&app, &["nope".into()]).unwrap_err().code, Code::NotFound);

    // An agent added later goes last.
    save(&app, serde_json::json!({"id": "mine", "custom_name": "X", "skills_dir": "~/x"})).unwrap();
    assert_eq!(agents::rows(&app).unwrap().last().unwrap().id, "mine");
}
