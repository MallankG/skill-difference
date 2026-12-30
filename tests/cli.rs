//! Runs the finished program on a made-up home folder.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{Value, json};
use tempfile::TempDir;

struct World {
    folder: TempDir,
}

impl World {
    fn new() -> Self {
        let world = Self { folder: TempDir::new().unwrap() };
        world.skill(".claude/skills/pdf");
        world.skill(".codex/skills/chart");
        world
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn write(&self, name: &str, text: &str) {
        fs::create_dir_all(self.path(name).parent().unwrap()).unwrap();
        fs::write(self.path(name), text).unwrap();
    }

    fn skill(&self, folder: &str) {
        let name = folder.rsplit('/').next().unwrap();
        let text = format!("---\nname: {name}\ndescription: Does {name}\n---\nHello\n");
        self.write(&format!("{folder}/SKILL.md"), &text);
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_skill-difference"))
            .arg("--home")
            .arg(self.folder.path())
            .args(args)
            .current_dir(self.folder.path())
            .output()
            .unwrap()
    }

    /// Expects success and returns what people see.
    fn text(&self, args: &[&str]) -> String {
        let output = self.run(args);
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{args:?}: {errors}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.text(&[&["--json"], args].concat())).unwrap()
    }

    /// Expects exit code 1 and returns the error for people and for scripts.
    fn error(&self, args: &[&str]) -> (String, Value) {
        let people = self.run(args);
        let scripts = self.run(&[&["--json"], args].concat());
        assert_eq!((people.status.code(), scripts.status.code()), (Some(1), Some(1)), "{args:?}");
        let error: Value = serde_json::from_slice(&scripts.stderr).unwrap();
        (String::from_utf8(people.stderr).unwrap(), error["error"].clone())
    }
}

#[test]
fn a_skill_from_install_to_undo() {
    let world = World::new();
    world.skill("new/one");
    world.skill("new/two");
    let (text, error) = world.error(&["install", "./new"]);
    assert!(text.contains("--skill") && text.contains("two"), "{text}");
    assert_eq!(error["code"], "invalid");

    let install = ["install", "./new", "--skill", "one", "--agent", "Claude Code"];
    assert!(world.text(&[&install[..], &["--dry-run"]].concat()).contains("Would install one"));
    assert!(!world.path(".claude/skills/one").exists());
    assert_eq!(world.json(&install), json!({"slugs": ["one"]}));
    assert!(world.path(".claude/skills/one/SKILL.md").is_file());

    let plan = world.json(&["add", "one", "--agent", "codex", "--dry-run"]);
    assert_eq!(plan["paths"].as_array().unwrap().len(), 1);
    assert!(!world.path(".codex/skills/one").exists());
    world.text(&["add", "one", "--agent", "codex", "--copy"]);
    assert!(world.path(".codex/skills/one/SKILL.md").is_file());

    world.write(".codex/skills/one/SKILL.md", "my own");
    let (text, error) = world.error(&["remove", "one", "--agent", "codex"]);
    assert!(text.contains("add --edited"), "{text}");
    assert_eq!(error["needs"], json!(["edited"]));
    assert!(world.text(&["remove", "one", "-a", "codex", "--dry-run"]).contains("--edited"));
    assert!(world.text(&["doctor"]).contains("changed by hand"));
    world.text(&["remove", "one", "--agent", "codex", "--edited"]);
    assert!(!world.path(".codex/skills/one").exists());
    world.text(&["undo"]);
    assert_eq!(fs::read_to_string(world.path(".codex/skills/one/SKILL.md")).unwrap(), "my own");

    world.text(&["off", "one", "--edited"]);
    assert!(world.text(&["list"]).contains("one  [switched off]"));
    world.text(&["on", "one"]);
    let plan = world.json(&["delete", "one", "--dry-run"]);
    assert_eq!(plan["paths"].as_array().unwrap().len(), 3);
    let undo = world.json(&["delete", "one", "--edited"])["undo_id"].clone();
    assert!(!world.path(".claude/skills/one").exists());
    assert!(world.text(&["trash"]).contains("one"));
    world.text(&["undo", undo.as_str().unwrap()]);
    assert!(world.path(".claude/skills/one/SKILL.md").is_file());
}

#[test]
fn names_must_be_clear() {
    let world = World::new();
    world.skill(".codex/skills/pdf");
    let (text, error) = world.error(&["show", "pdf"]);
    assert!(text.contains("more than one"));
    let ids = error["details"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    let id = ids[0].as_str().unwrap().split(' ').next().unwrap().to_string();
    assert_eq!(world.json(&["show", &id])["id"], id.as_str());
    assert_eq!(world.error(&["show", "nope"]).1["code"], "not_found");
    assert_eq!(world.error(&["add", "chart", "--agent", "nope"]).1["code"], "not_found");
    assert_eq!(world.error(&["add", "chart"]).1["code"], "invalid");
    assert_eq!(world.run(&["no-such-command"]).status.code(), Some(2));
    assert!(world.text(&["duplicates"]).contains("pdf"));
}

#[test]
fn a_dangerous_skill_needs_a_yes() {
    let world = World::new();
    world.skill("bad");
    world.write("bad/setup.sh", "rm -rf ~/\n");
    assert!(world.text(&["check", "bad"]).contains("danger"));
    let (text, error) = world.error(&["install", "./bad"]);
    assert!(text.contains("add --danger"), "{text}");
    assert_eq!(error["needs"], json!(["danger"]));
    assert_eq!(world.json(&["install", "./bad", "--danger"]), json!({"slugs": ["bad"]}));
}

#[test]
fn lists_work_for_people_and_scripts() {
    let world = World::new();
    assert!(world.text(&["scan"]).contains("2 skills"));
    let list = world.json(&["list", "--agent", "codex"]);
    assert_eq!(list["skills"].as_array().unwrap().len(), 1);
    assert!(world.text(&["show", "pdf"]).contains("Hello"));
    assert!(world.text(&["show", "pdf", "--file", "SKILL.md"]).contains("Hello"));
    assert!(world.text(&["agents"]).contains("Claude Code (claude-code)"));
    world.text(&["agents", "off", "codex"]);
    world.text(&["agents", "on", "codex"]);

    world.text(&["adopt", "pdf"]);
    world.text(&["presets", "save", "Work", "pdf"]);
    world.text(&["presets", "add", "Work", "--agent", "codex"]);
    assert!(world.path(".codex/skills/pdf/SKILL.md").is_file());
    world.text(&["presets", "remove", "Work", "--agent", "codex"]);
    assert!(world.text(&["presets"]).contains("Work: pdf"));
    world.text(&["presets", "delete", "Work"]);

    world.text(&["tags", "add", "office", "pdf"]);
    world.text(&["tags", "rename", "office", "work"]);
    assert_eq!(world.json(&["tags"]), json!({"work": 1}));
    assert_eq!(world.json(&["list", "--tag", "work"])["skills"].as_array().unwrap().len(), 1);

    world.skill("code/app/.claude/skills/deploy");
    world.text(&["projects", "add", "code/app"]);
    world.text(&["projects", "pull", "app", "deploy"]);
    assert!(world.text(&["projects"]).contains("deploy: same"));
    world.text(&["add", "pdf", "--agent", "claude-code", "--project", "code/app"]);
    assert!(world.path("code/app/.claude/skills/pdf/SKILL.md").is_file());
    world.text(&["projects", "remove", "app"]);

    let add = ["mcp", "add", "files", "--agent", "claude-code", "--env", "KEY=hidden-value"];
    world.text(&[&add[..], &["--", "npx", "-y", "files"]].concat());
    let servers = world.text(&["mcp"]);
    assert!(servers.contains("files (on): npx") && !servers.contains("hidden-value"));
    let undo = world.json(&["mcp", "remove", "files", "--agent", "claude-code"]);
    world.text(&["mcp", "undo", undo["undo_id"].as_str().unwrap()]);

    fs::create_dir_all(world.path("out")).unwrap();
    world.text(&["export", "pdf", "out"]);
    assert!(world.path("out/pdf/SKILL.md").is_file());
    world.text(&["agent-skill", "install", "--agent", "codex"]);
    assert!(world.path(".codex/skills/manage-skills/SKILL.md").is_file());
    world.write("mine/hello/SKILL.md", "---\nname: hello\ndescription: Says hello\n---\n");
    let folder = world.path("mine");
    let folder = folder.to_str().unwrap();
    world.json(&["folders", "add", folder]);
    assert!(world.text(&["list"]).contains("hello"));
    assert_eq!(world.json(&["folders", "remove", folder])["look_in"], serde_json::json!([]));
    assert!(!world.text(&["list"]).contains("hello") && world.path("mine/hello").exists());
    let store = world.path("store");
    world.json(&["folders", "store", store.to_str().unwrap()]);
    assert!(store.join("pdf/SKILL.md").is_file());

    for command in [
        &["logs"][..],
        &["usage"],
        &["unused"],
        &["logs", "allow"],
        &["usage"],
        &["logs", "forget"],
        &["logs", "stop"],
        &["doctor"],
        &["update"],
        &["update", "--dry-run"],
        &["backup"],
        &["backup", "history"],
        &["service", "status"],
        &["trash"],
        &["update", "--apply"],
    ] {
        world.text(command);
        world.json(command);
    }
}

#[test]
fn the_background_job_does_only_what_is_due() {
    let world = World::new();
    // 0 hours means never, so nothing here uses the network.
    let app = skill_difference::app::App::open(world.folder.path()).unwrap();
    app.set_setting("check_every_hours", Some("0")).unwrap();
    let steps = world.json(&["background"]);
    let names: Vec<_> = steps.as_array().unwrap().iter().map(|step| &step["step"]).collect();
    assert_eq!(names, ["usage", "release"]);
    assert!(steps.as_array().unwrap().iter().all(|step| step["error"].is_null()));
}

#[test]
fn terminal_codes_in_names_are_harmless() {
    let world = World::new();
    world.write(".claude/skills/odd/SKILL.md", "---\nname: \"a\\e[2Jb\"\ndescription: x\n---\n");
    let list = world.text(&["list"]);
    assert!(!list.contains('\u{1b}') && list.contains("[2Jb"), "{list}");
}

#[test]
fn a_new_skill_a_password_and_the_activity() {
    let world = World::new();
    let made =
        world.json(&["new", "Release Notes", "-d", "Use when: releasing", "-a", "claude-code"]);
    assert_eq!(made["slug"], "release-notes");
    assert!(world.path(".claude/skills/release-notes/SKILL.md").is_file());
    assert!(PathBuf::from(made["file"].as_str().unwrap()).is_file());
    let (_, error) = world.error(&["new", "release-notes", "-d", "Again"]);
    assert_eq!(error["code"], "conflict");
    assert!(world.text(&["activity"]).contains("install  release-notes"));
    assert_eq!(world.json(&["activity", "--limit", "1"]).as_array().unwrap().len(), 1);

    assert_eq!(world.text(&["doctor"]).trim(), "Everything looks fine.");
    let key = format!("ghp_{}", "q7Zt2Lm9Xc4Vb8Nk1Rw6Ys3Pd5Hf0JgaB1c2D");
    world.write(".codex/skills/chart/notes.md", &format!("Token: {key}\n"));
    let doctor = world.text(&["doctor"]);
    assert!(doctor.contains("notes.md:1, GitHub key") && !doctor.contains(&key), "{doctor}");
    let check = world.text(&["check", ".codex/skills/chart"]);
    assert!(check.contains("GitHub key (notes.md:1)"), "{check}");
}

#[test]
fn ideas_need_a_known_project() {
    let world = World::new();
    world.write("shop/readme.md", "Nothing special");
    world.text(&["projects", "add", "shop"]);
    let ideas = world.json(&["projects", "ideas", "shop"]);
    assert_eq!((&ideas["uses"], &ideas["skills"]), (&json!([]), &json!([])));
    assert_eq!(world.error(&["projects", "ideas", "nope"]).1["code"], "not_found");
    assert_eq!(world.error(&["find", "help", "me"]).1["code"], "invalid");
}
