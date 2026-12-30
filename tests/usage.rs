//! Counts skill use in made-up logs.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::{Value, json};
use skill_difference::agents::built_in;
use skill_difference::app::App;
use skill_difference::catalog;
use skill_difference::metadata::Problem;
use skill_difference::scan::scan;
use skill_difference::usage::{self, By, Quality, SkillUsage};
use tempfile::TempDir;
use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};

const SESSION: &str = ".claude/projects/-work/one.jsonl";
/// Stands for private text. It must never reach our database.
const SECRET: &str = "purple-elephant-password";

struct Home {
    _folder: TempDir,
    app: App,
}

impl Home {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let app = App::open(folder.path()).unwrap();
        Self { _folder: folder, app }
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.app.home.join(relative)
    }

    fn write(&self, relative: &str, text: &str) {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn append(&self, relative: &str, text: &str) {
        let mut file = OpenOptions::new().append(true).open(self.path(relative)).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    fn add_skill(&self, folder: &str, name: &str) {
        let text = format!("---\nname: {name}\ndescription: Test\n---\n");
        self.write(&format!("{folder}/SKILL.md"), &text);
    }

    /// Reads the logs, then gives the total runs of the skill called `name`.
    fn runs(&self, name: &str) -> i64 {
        usage::refresh(&self.app).unwrap();
        self.saved(name).runs
    }

    fn saved(&self, name: &str) -> SkillUsage {
        let found = usage::summary(&self.app).unwrap().remove(name).unwrap_or_default();
        SkillUsage {
            runs: found.iter().map(|usage| usage.runs).sum(),
            runs_30d: found.iter().map(|usage| usage.runs_30d).sum(),
            last_at: found.iter().filter_map(|usage| usage.last_at.clone()).max(),
            agents: found.into_iter().flat_map(|usage| usage.agents).collect(),
        }
    }
}

fn days_ago(days: i64) -> String {
    (OffsetDateTime::now_utc() - Duration::days(days)).format(&Rfc3339).unwrap()
}

fn lines(values: &[Value]) -> String {
    values.iter().map(|value| format!("{value}\n")).collect()
}

fn skill_call(id: &str, skill: &str) -> Value {
    json!({ "type": "assistant", "uuid": format!("line-{id}"), "timestamp": days_ago(1),
        "cwd": "/work", "sessionId": "s1",
        "message": { "role": "assistant", "content": [
            { "type": "text", "text": SECRET },
            { "type": "tool_use", "id": id, "name": "Skill",
              "input": { "skill": skill, "args": SECRET } } ] } })
}

fn prose(id: &str, text: &str) -> Value {
    json!({ "type": "user", "uuid": id, "timestamp": days_ago(1), "cwd": "/work",
        "message": { "role": "user", "content": text } })
}

fn command(id: &str, name: &str) -> Value {
    prose(
        id,
        &format!(
            "<command-message>{name}</command-message>\n<command-name>/{name}</command-name>\n\
             <command-args>{SECRET}</command-args>"
        ),
    )
}

fn tool_result(id: &str) -> Value {
    json!({ "type": "user", "uuid": id, "timestamp": days_ago(1), "cwd": "/work",
        "message": { "role": "user", "content": [
            { "type": "tool_result", "tool_use_id": "x", "content": SECRET }] } })
}

mod claude {
    use super::*;

    #[test]
    fn counts_calls_with_their_project_and_day() {
        let home = Home::new();
        let old_form = json!({ "type": "assistant", "timestamp": days_ago(40), "cwd": "/work",
            "message": { "content": [{ "type": "tool_use", "id": "t3", "name": "Skill",
                "input": { "command": "pdf" } }] } });
        let calls = [skill_call("t1", "pdf"), skill_call("t2", "docs:review"), old_form];
        home.write(SESSION, &lines(&calls));

        assert_eq!(home.runs("pdf"), 2);
        let saved = home.saved("pdf");
        assert_eq!(saved.runs_30d, 1);
        assert_eq!(saved.last_at.unwrap()[..10], days_ago(1)[..10]);
        assert_eq!(saved.agents, ["claude-code"]);
        assert_eq!(home.saved("docs:review").runs, 1);

        let projects = usage::chart(&home.app, 30, By::Project).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!((projects[0].key.as_str(), projects[0].runs), ("/work", 2));
        assert_eq!(usage::chart(&home.app, 60, By::Skill).unwrap().len(), 3);
        assert_eq!(usage::chart(&home.app, 60, By::Agent).unwrap()[0].key, "claude-code");
        assert!(usage::chart(&home.app, 1, By::Agent).unwrap().is_empty());
        usage::chart(&home.app, u32::MAX, By::Agent).unwrap();
    }

    #[test]
    fn typed_commands_count_only_when_they_are_skills() {
        let home = Home::new();
        home.add_skill(".claude/skills/pdf", "pdf");
        let session = [
            command("u1", "clear"),
            command("u2", "pdf"),
            command("u3", "unknown-thing"),
            // Not on this computer any more, but the agent called it as a skill.
            command("u4", "gone"),
            prose("u5", "thanks"),
            skill_call("t1", "gone"),
            prose("u6", "a pasted <command-name>/pdf</command-name>"),
        ];
        home.write(SESSION, &lines(&session));
        assert_eq!(home.runs("pdf"), 1);
        assert_eq!(home.saved("gone").runs, 2);
        assert_eq!(usage::summary(&home.app).unwrap().len(), 2);
    }

    #[test]
    fn a_typed_command_and_its_own_call_are_one_run() {
        let home = Home::new();
        home.add_skill(".claude/skills/pdf", "pdf");
        home.write(SESSION, &lines(&[command("u1", "pdf"), tool_result("u2")]));
        assert_eq!(home.runs("pdf"), 1);
        // The call can come in a later reading.
        home.append(SESSION, &lines(&[skill_call("t1", "pdf")]));
        assert_eq!(home.runs("pdf"), 1);
        // A second call is a new use.
        home.append(SESSION, &lines(&[skill_call("t2", "pdf")]));
        assert_eq!(home.runs("pdf"), 2);
        // So is a call after the person said something else.
        let more = [command("u3", "pdf"), prose("u4", "now do it again"), skill_call("t3", "pdf")];
        home.append(SESSION, &lines(&more));
        assert_eq!(home.runs("pdf"), 4);
    }

    #[test]
    fn a_continued_session_that_copies_lines_is_not_counted_twice() {
        let home = Home::new();
        home.add_skill(".claude/skills/pdf", "pdf");
        let first = [command("u1", "pdf"), prose("u2", "ok"), skill_call("t1", "pdf")];
        home.write(SESSION, &lines(&first));
        assert_eq!(home.runs("pdf"), 2);
        let copy = lines(&first) + &lines(&[skill_call("t2", "pdf")]);
        home.write(".claude/projects/-work/two.jsonl", &copy);
        assert_eq!(home.runs("pdf"), 3);
    }

    #[test]
    fn helpers_are_counted_too() {
        let home = Home::new();
        home.write(SESSION, &lines(&[skill_call("t1", "pdf")]));
        let helper = ".claude/projects/-work/one/subagents/agent-a1.jsonl";
        home.write(helper, &lines(&[skill_call("t1", "pdf"), skill_call("t2", "pdf")]));
        assert_eq!(home.runs("pdf"), 2);
    }

    #[test]
    fn a_half_written_line_is_read_when_it_is_complete() {
        let home = Home::new();
        let second = lines(&[skill_call("t2", "pdf")]);
        let (start, end) = second.split_at(80);
        home.write(SESSION, &(lines(&[skill_call("t1", "pdf")]) + start));
        assert_eq!(home.runs("pdf"), 1);
        assert_eq!(usage::refresh(&home.app).unwrap().logs_read, 0);
        home.append(SESSION, end);
        assert_eq!(home.runs("pdf"), 2);
        home.append(SESSION, &lines(&[skill_call("t3", "pdf")]));
        assert_eq!(home.runs("pdf"), 3);
        assert_eq!(home.runs("pdf"), 3);
    }

    #[test]
    fn a_shorter_or_replaced_file_is_read_again_without_counting_twice() {
        let home = Home::new();
        home.write(SESSION, &lines(&[skill_call("t1", "pdf"), skill_call("t2", "pdf")]));
        assert_eq!(home.runs("pdf"), 2);
        home.write(SESSION, &lines(&[skill_call("t1", "pdf")]));
        assert_eq!(home.runs("pdf"), 2);
        // Longer than before, with other content.
        let ids = ["n1", "n2", "t2", "n3"];
        home.write(SESSION, &lines(&ids.map(|id| skill_call(id, "pdf"))));
        assert_eq!(home.runs("pdf"), 5);
    }

    #[test]
    fn counts_stay_after_the_log_is_deleted() {
        let home = Home::new();
        home.write(SESSION, &lines(&[skill_call("t1", "pdf")]));
        assert_eq!(home.runs("pdf"), 1);
        fs::remove_dir_all(home.path(".claude/projects")).unwrap();
        assert_eq!(home.runs("pdf"), 1);
        // A copy that appears later is still known.
        home.write(".claude/projects/-work/two.jsonl", &lines(&[skill_call("t1", "pdf")]));
        assert_eq!(home.runs("pdf"), 1);
    }

    #[test]
    fn strange_lines_are_skipped() {
        let home = Home::new();
        let strange = [
            json!({ "type": "assistant", "message": { "content": "\"Skill\"" } }),
            json!(["Skill"]),
            json!({ "type": "assistant", "timestamp": "yesterday",
                "message": { "content": [{ "type": "tool_use", "id": "x", "name": "Skill",
                    "input": { "skill": "pdf" } }] } }),
            skill_call("t8", "a whole sentence, which is not the name of any skill at all"),
            skill_call("t9", "pdf"),
        ];
        home.write(SESSION, &format!("not json \"Skill\"\n\n{}", lines(&strange)));
        home.append(SESSION, "\u{0}\n");
        assert_eq!(home.runs("pdf"), 1);
        assert_eq!(usage::summary(&home.app).unwrap().len(), 1);
    }
}

#[test]
fn codex_counts_commands_that_open_a_skill() {
    let home = Home::new();
    let item = |payload: Value| json!({ "type": "response_item", "timestamp": days_ago(2), "payload": payload });
    let run = |id: &str, command: &str| {
        let arguments = json!({ "cmd": command }).to_string();
        item(json!({ "type": "function_call", "name": "exec_command", "call_id": id,
            "arguments": arguments }))
    };
    let log = [
        json!({ "type": "session_meta", "timestamp": days_ago(2),
            "payload": { "cwd": "/codex-work", "base_instructions": "/a/skills/listed/SKILL.md" } }),
        // The list of installed skills is not a use of them.
        item(json!({ "type": "message", "role": "developer", "content": [
            { "type": "input_text", "text": "- listed: (file: /a/skills/listed/SKILL.md)" }] })),
        run("c1", "cat /h/.codex/skills/pdf/SKILL.md && head '/h/.codex/skills/pdf/SKILL.md'"),
        run("c1", "cat /h/.codex/skills/pdf/SKILL.md"),
        run("c2", r"type C:\Users\me\.codex\skills\win\SKILL.md"),
        run("c3", "cat /h/skills/*/SKILL.md; ls SKILL.md ./SKILL.md"),
        item(json!({ "type": "custom_tool_call", "name": "exec", "call_id": "c4",
            "input": "read(\"skills/js/SKILL.md\")" })),
        item(json!({ "type": "custom_tool_call", "name": "apply_patch", "call_id": "c5",
            "input": "*** Begin Patch\n*** Update File: skills/edited/SKILL.md" })),
        item(json!({ "type": "local_shell_call", "call_id": "c6",
            "action": { "type": "exec", "command": ["cat", "skills/shell/SKILL.md"] } })),
        item(json!({ "type": "function_call_output", "call_id": "c1",
            "output": "see skills/output/SKILL.md" })),
        item(json!({ "type": "message", "role": "user", "content": [{ "type": "input_text",
            "text": "<skill>\n<name>asked</name>\n<path>/a/asked/SKILL.md</path>\ntext</skill>" }] })),
    ];
    home.write(".codex/sessions/2026/12/01/rollout-1.jsonl", &lines(&log));
    usage::refresh(&home.app).unwrap();

    let summary = usage::summary(&home.app).unwrap();
    let names: Vec<_> = summary.keys().map(String::as_str).collect();
    assert_eq!(names, ["asked", "js", "pdf", "shell", "win"]);
    assert!(summary.values().all(|usage| usage.len() == 1 && usage[0].runs == 1));
    assert_eq!(usage::chart(&home.app, 7, By::Project).unwrap()[0].key, "/codex-work");
}

#[test]
fn pi_counts_reads_and_typed_skills() {
    let home = Home::new();
    let call = |tool: &str, id: &str, path: &str| {
        json!({ "type": "message", "id": "e1", "timestamp": days_ago(0), "message": {
            "role": "assistant", "content": [{ "type": "toolCall", "id": id, "name": tool,
                "arguments": { "path": path } }] } })
    };
    let log = [
        json!({ "type": "session", "version": 3, "id": "s", "timestamp": days_ago(0), "cwd": "/pi" }),
        call("read", "a", "/h/.pi/agent/skills/pdf/SKILL.md"),
        call("write", "b", "/h/.pi/agent/skills/new/SKILL.md"),
        json!({ "type": "message", "id": "e2", "timestamp": days_ago(0), "message": {
            "role": "user", "content": [{ "type": "text",
                "text": "<skill name=\"pdf\" location=\"/x/SKILL.md\">\nbody\n</skill>" }] } }),
    ];
    home.write(".pi/agent/sessions/--pi--/1_s.jsonl", &lines(&log));
    assert_eq!(home.runs("pdf"), 2);
    assert_eq!(usage::summary(&home.app).unwrap().len(), 1);
}

mod opencode {
    use super::*;

    fn database(home: &Home, tables: &str) -> Connection {
        let path = home.path(".local/share/opencode/opencode.db");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let db = Connection::open(path).unwrap();
        db.execute_batch(tables).unwrap();
        db
    }

    fn milliseconds() -> i64 {
        OffsetDateTime::now_utc().unix_timestamp() * 1000
    }

    const VERSION_1: &str = "
        CREATE TABLE session (id TEXT PRIMARY KEY, directory TEXT, time_created INTEGER);
        CREATE TABLE part (id TEXT PRIMARY KEY, message_id TEXT, session_id TEXT,
            time_created INTEGER, time_updated INTEGER, data TEXT);
        INSERT INTO session VALUES ('s1', '/open', 1000);";

    fn add_part(db: &Connection, id: &str, time: i64, data: &Value) {
        db.execute(
            "INSERT OR REPLACE INTO part VALUES (?1, 'm', 's1', ?2, ?2, ?3)",
            (id, time, data.to_string()),
        )
        .unwrap();
    }

    fn tool(call: &str, tool: &str, status: &str) -> Value {
        json!({ "type": "tool", "tool": tool, "callID": call,
            "state": { "status": status, "input": { "name": "pdf" }, "output": SECRET } })
    }

    #[test]
    fn counts_calls_of_the_skill_tool_once() {
        let home = Home::new();
        let db = database(&home, VERSION_1);
        let time = milliseconds();
        add_part(&db, "p1", time, &tool("c1", "skill", "running"));
        add_part(&db, "p2", time, &tool("c2", "bash", "completed"));
        add_part(&db, "p3", time, &tool("c3", "skill", "error"));
        db.execute("INSERT INTO part VALUES ('p4', 'm', 's1', 1, 9, '{ \"skill\"')", []).unwrap();
        assert_eq!(home.runs("pdf"), 1);

        add_part(&db, "p1", time + 5000, &tool("c1", "skill", "completed"));
        add_part(&db, "p5", time + 5000, &tool("c5", "skill", "completed"));
        assert_eq!(home.runs("pdf"), 2);
        assert_eq!(home.runs("pdf"), 2);
        assert_eq!(usage::chart(&home.app, 7, By::Project).unwrap()[0].key, "/open");
    }

    #[test]
    fn reads_the_newer_tables() {
        let home = Home::new();
        let db = database(
            &home,
            "CREATE TABLE session_v2 (id TEXT, directory TEXT, time_created INTEGER);
             CREATE TABLE session_message (id TEXT, session_id TEXT, type TEXT, seq INTEGER,
                time_created INTEGER, time_updated INTEGER, data TEXT);
             CREATE TABLE session_part (message_id TEXT, session_id TEXT, ordinal INTEGER,
                type TEXT, call_id TEXT, time_created INTEGER, time_updated INTEGER, data TEXT);",
        );
        let call = |id: &str| {
            json!({ "type": "tool", "id": id, "name": "skill",
                "state": { "status": "completed", "input": { "id": "pdf" } } })
        };
        let time = milliseconds();
        db.execute(
            "INSERT INTO session_part VALUES ('m1', 's1', 0, 'tool', 'c1', ?1, ?1, ?2)",
            (time, call("c1").to_string()),
        )
        .unwrap();
        for (kind, data) in [
            ("assistant", json!({ "content": [call("c1"), call("c2")] })),
            ("skill", json!({ "skill": "notes", "name": "Notes", "text": SECRET })),
            ("user", json!({ "text": SECRET, "skills": [{ "id": "review", "name": "R" }] })),
        ] {
            db.execute(
                "INSERT INTO session_message VALUES ('m', 's1', ?1, 0, ?2, ?2, ?3)",
                (kind, time, data.to_string()),
            )
            .unwrap();
        }
        assert_eq!(home.runs("pdf"), 2);
        assert_eq!(home.saved("notes").runs, 1);
        assert_eq!(home.saved("review").runs, 1);
    }

    #[test]
    fn an_unknown_or_damaged_database_is_no_error() {
        let home = Home::new();
        database(&home, "CREATE TABLE other (id TEXT);");
        assert!(usage::refresh(&home.app).unwrap().agents[3].found);
        home.write(".local/share/opencode/opencode.db", "this is not a database, just some text");
        assert!(!usage::refresh(&home.app).unwrap().agents[3].found);
    }
}

/// Codex compresses old logs, and we cannot read those.
#[test]
fn a_long_break_with_compressed_logs_is_a_gap() {
    let home = Home::new();
    home.write(".codex/sessions/a.jsonl.zst", "");
    let since = |checked: i64| {
        home.app.set_setting("usage_since:codex", Some("2020-01-01T00:00:00Z")).unwrap();
        home.app.set_setting("usage_checked:codex", Some(&days_ago(checked))).unwrap();
        usage::refresh(&home.app).unwrap();
        home.app.setting("usage_since:codex").unwrap().unwrap()
    };
    home.write(".codex/sessions/b.jsonl", "{}\n");
    assert_eq!(since(0), "2020-01-01T00:00:00Z");
    assert_ne!(since(30), "2020-01-01T00:00:00Z");
}

#[test]
fn says_which_agents_have_logs() {
    let home = Home::new();
    home.write(SESSION, &lines(&[prose("u1", "hello")]));
    let refreshed = usage::refresh(&home.app).unwrap();
    assert_eq!(refreshed.logs_read, 1);
    let found: Vec<_> =
        refreshed.agents.iter().filter(|agent| agent.found).map(|agent| &agent.agent_id).collect();
    assert_eq!(found, ["claude-code"]);
    assert_eq!(usage::quality("opencode"), Quality::Exact);
    assert_eq!(usage::quality("codex"), Quality::Estimate);
    assert_eq!(usage::quality("warp"), Quality::None);
}

#[test]
fn names_in_logs_match_skills_by_name_folder_and_plugin() {
    let home = Home::new();
    home.add_skill(".claude/skills/folder-name", "header-name");
    let install = home.path("plugins/docs");
    home.add_skill("plugins/docs/skills/review", "review");
    let list = json!({ "plugins": { "docs@market": [{ "installPath": install }] } });
    home.write(".claude/plugins/installed_plugins.json", &list.to_string());

    let calls = ["header-name", "folder-name", "docs:review", "other:review"];
    let calls: Vec<_> = calls.iter().map(|name| skill_call(&format!("t-{name}"), name)).collect();
    home.write(SESSION, &lines(&calls));
    usage::refresh(&home.app).unwrap();

    let summary = usage::summary(&home.app).unwrap();
    let report = scan(&home.app.home, &built_in());
    let runs = |name: &str| {
        let skill = report.skills.iter().find(|skill| skill.name == name).unwrap();
        usage::usage_of(skill, &summary).runs
    };
    assert_eq!(runs("header-name"), 2);
    assert_eq!(runs("review"), 1);
}

#[test]
fn nothing_is_read_without_a_yes_and_counts_can_be_deleted() {
    let home = Home::new();
    home.add_skill(".claude/skills/pdf", "pdf");
    home.write(SESSION, &lines(&[skill_call("t1", "pdf")]));
    let app = &home.app;
    let counted = || usage::summary(app).unwrap().len();
    let quality = || catalog::list(app).unwrap().skills[0].usage.quality;

    for answer in [None, Some(false)] {
        assert_eq!(usage::permission(app).unwrap(), answer);
        usage::refresh_if_allowed(app).unwrap();
        usage::refresh_if_stale(app).unwrap();
        assert_eq!((counted(), quality()), (0, Quality::None));
        usage::allow(app, false).unwrap();
    }
    usage::allow(app, true).unwrap();
    usage::refresh_if_stale(app).unwrap();
    assert_eq!((counted(), quality()), (1, Quality::Exact));

    // Switched off again, the old counts are not shown as if they were new.
    usage::allow(app, false).unwrap();
    assert_eq!(quality(), Quality::None);
    usage::forget(app).unwrap();
    assert_eq!(counted(), 0);
    // After a new yes, the logs that are still there count again.
    usage::allow(app, true).unwrap();
    usage::refresh_if_stale(app).unwrap();
    assert_eq!(counted(), 1);
}

#[test]
fn a_run_belongs_to_the_skill_its_agent_can_use() {
    let home = Home::new();
    home.add_skill(".claude/skills/pdf", "pdf");
    home.add_skill(".cursor/skills/pdf", "pdf");
    home.write(SESSION, &lines(&[skill_call("t1", "pdf")]));
    usage::refresh(&home.app).unwrap();
    let summary = usage::summary(&home.app).unwrap();
    let mut skills = scan(&home.app.home, &built_in()).skills;
    let runs = |skill: &_| usage::usage_of(skill, &summary).runs;
    for skill in &skills {
        assert_eq!(runs(skill), i64::from(skill.agents == ["claude-code"]), "{:?}", skill.agents);
    }
    skills[0].problems = vec![Problem::BrokenLink];
    skills[0].agents = vec!["claude-code".into()];
    assert_eq!(runs(&skills[0]), 0);
}

/// Claude Code deletes the oldest logs first.
#[test]
fn an_old_log_proves_that_nothing_newer_was_deleted() {
    let home = Home::new();
    let mut old = skill_call("t1", "pdf");
    old["timestamp"] = json!(days_ago(90));
    home.write(SESSION, &lines(&[old]));
    let since = || {
        let since = home.app.setting("usage_since:claude-code").unwrap().unwrap();
        let since = OffsetDateTime::parse(&since, &Rfc3339).unwrap();
        (OffsetDateTime::now_utc() - since).whole_days()
    };
    // The file was written just now, so older ones may have been deleted.
    usage::refresh(&home.app).unwrap();
    assert_eq!(since(), 30);

    let log = OpenOptions::new().append(true).open(home.path(SESSION)).unwrap();
    log.set_modified((OffsetDateTime::now_utc() - Duration::days(80)).into()).unwrap();
    usage::refresh(&home.app).unwrap();
    assert_eq!(since(), 80);
}

#[test]
fn two_readers_at_the_same_time_count_once() {
    let home = Home::new();
    let calls: Vec<_> = (0..50).map(|id| skill_call(&format!("t{id}"), "pdf")).collect();
    home.write(SESSION, &lines(&calls));
    let other = App::open(&home.app.home).unwrap();
    std::thread::scope(|threads| {
        for app in [&home.app, &other, &home.app] {
            threads.spawn(move || usage::refresh(app).unwrap());
        }
    });
    assert_eq!(home.saved("pdf").runs, 50);
}

/// Looks at the raw files, so nothing can hide in a column we forgot.
#[test]
fn no_text_from_conversations_is_saved() {
    let home = Home::new();
    home.add_skill(".claude/skills/pdf", "pdf");
    let session = [
        prose("u1", SECRET),
        command("u2", "pdf"),
        tool_result("u3"),
        skill_call("t1", "pdf"),
        skill_call("t2", &format!("{SECRET}\n{SECRET}")),
    ];
    home.write(SESSION, &lines(&session));
    let codex = json!({ "type": "response_item", "timestamp": days_ago(1), "payload": {
        "type": "function_call", "name": "exec_command", "call_id": "c1",
        "arguments": format!("{{\"cmd\":\"echo {SECRET}; cat skills/pdf/SKILL.md\"}}") } });
    home.write(".codex/sessions/1.jsonl", &lines(&[codex]));
    assert_eq!(home.runs("pdf"), 2);

    let mut checked = 0;
    for entry in fs::read_dir(&home.app.data).unwrap() {
        let path = entry.unwrap().path();
        // Windows does not let us read the `-shm` file, which only holds positions.
        if path.is_file() && !path.to_string_lossy().ends_with("-shm") {
            assert!(!contains(&path, SECRET), "{} holds private text", path.display());
            checked += usize::from(contains(&path, "claude-code"));
        }
    }
    assert!(checked > 0, "the counts were not found in any file");
}

fn contains(path: &Path, text: &str) -> bool {
    let bytes = fs::read(path).unwrap();
    bytes.windows(text.len()).any(|window| window == text.as_bytes())
}
