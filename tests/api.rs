//! Starts the real server on a made-up home folder and talks to it over HTTP.

mod git_repo;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use git_repo::Repo;
use serde_json::{Value, json};
use skill_difference::app::App;
use skill_difference::server::Server;
use tempfile::TempDir;

struct World {
    _folder: TempDir,
    home: PathBuf,
    port: u16,
    key: String,
    /// Dropping it stops the server.
    _runtime: tokio::runtime::Runtime,
}

struct Answer {
    status: u16,
    /// The headers, in small letters.
    head: String,
    body: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|_| panic!("not JSON: {}", self.body))
    }
}

impl World {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let app = App::open(folder.path()).unwrap();
        let home = app.home.clone();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let server = runtime.block_on(Server::bind(Arc::new(app), 0)).unwrap();
        let address = server.address();
        let (host, key) = address.split_once("/#key=").unwrap();
        let port = host.rsplit(':').next().unwrap().parse().unwrap();
        let key = key.to_string();
        runtime.spawn(server.run(std::future::pending()));
        Self { _folder: folder, home, port, key, _runtime: runtime }
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.home.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn skill(&self, folder: &str) {
        let name = folder.rsplit('/').next().unwrap();
        self.write(
            &format!("{folder}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: Does {name}\n---\nHello\n"),
        );
    }

    /// Sends exactly these headers, also ones that no normal client would send.
    fn raw(&self, start: &str, headers: &[(&str, &str)], body: &str) -> Answer {
        let mut request = format!("{start} HTTP/1.1\r\nConnection: close\r\n");
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        request.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        // A server that refuses early may stop reading before we are done.
        let _ = stream.write_all(request.as_bytes());
        let mut bytes = Vec::new();
        let _ = stream.read_to_end(&mut bytes);
        let text = String::from_utf8_lossy(&bytes);
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let status = head.split(' ').nth(1).unwrap().parse().unwrap();
        Answer { status, head: head.to_lowercase(), body: body.to_string() }
    }

    fn post(&self, name: &str, body: &str) -> Answer {
        let host = format!("127.0.0.1:{}", self.port);
        let origin = format!("http://{host}");
        let headers =
            [("Host", &*host), ("Origin", &*origin), ("X-Skill-Difference-Key", &*self.key)];
        self.raw(&format!("POST /api/{name}"), &headers, body)
    }

    /// Expects success.
    fn call(&self, name: &str, body: Value) -> Value {
        let answer = self.post(name, &body.to_string());
        assert_eq!(answer.status, 200, "{name}: {}", answer.body);
        answer.json()
    }

    /// Expects an error with this status, and returns it.
    fn refused(&self, name: &str, body: Value, status: u16) -> Value {
        let answer = self.post(name, &body.to_string());
        assert_eq!(answer.status, status, "{name}: {}", answer.body);
        let error = answer.json()["error"].clone();
        assert_fields(name, &error, &["code", "message", "details"]);
        error
    }

    fn row(&self, name: &str) -> Value {
        let list = self.call("skills.list", json!({}));
        let rows = list["skills"].as_array().unwrap();
        let found: Vec<_> = rows.iter().filter(|row| row["name"] == name).collect();
        assert_eq!(found.len(), 1, "{name}: {rows:#?}");
        found[0].clone()
    }
}

fn assert_fields(what: &str, value: &Value, fields: &[&str]) {
    for field in fields {
        assert!(value.get(field).is_some(), "{what} has no {field}: {value:#}");
    }
}

/// Every file in a folder with its bytes. Links are kept as text.
fn files(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut open = vec![folder.to_path_buf()];
    while let Some(path) = open.pop() {
        for entry in fs::read_dir(&path).into_iter().flatten().flatten() {
            let path = entry.path();
            let name = path.strip_prefix(folder).unwrap().to_path_buf();
            let kind = entry.file_type().unwrap();
            if kind.is_symlink() {
                let target = fs::read_link(&path).unwrap();
                all.insert(name, format!("-> {}", target.display()).into_bytes());
            } else if kind.is_dir() {
                open.push(path);
            } else {
                all.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    all
}

// ---- Who may talk to the server ----

#[test]
fn only_our_own_page_gets_an_answer() {
    let world = World::new();
    let host = format!("127.0.0.1:{}", world.port);
    let localhost = format!("localhost:{}", world.port);
    let start = "POST /api/app.info";
    let key = ("X-Skill-Difference-Key", world.key.as_str());
    let send = |headers: &[(&str, &str)]| world.raw(start, headers, "{}").status;

    assert_eq!(send(&[("Host", &host), key]), 200);
    assert_eq!(send(&[("Host", &localhost), key]), 200);
    assert_eq!(send(&[("Host", &host), key, ("Origin", &format!("http://{host}"))]), 200);

    assert_eq!(send(&[("Host", &host)]), 401);
    assert_eq!(send(&[("Host", &host), ("X-Skill-Difference-Key", "")]), 401);
    let wrong = format!("{}0", &world.key[..63]);
    let wrong = if wrong == world.key { "1".repeat(64) } else { wrong };
    assert_eq!(send(&[("Host", &host), ("X-Skill-Difference-Key", &wrong)]), 401);
    assert_eq!(send(&[("Host", &host), key, key]), 401);

    // Another name for this computer, as in DNS rebinding.
    for host in
        ["evil.example", "127.0.0.1", "127.0.0.1:1", &format!("evil.example:{}", world.port)]
    {
        assert_eq!(send(&[("Host", host), key]), 403, "{host}");
    }
    assert_ne!(send(&[key]), 200);
    let https = format!("https://{host}");
    for origin in ["http://evil.example", "null", "", "http://127.0.0.1:1", &https] {
        assert_eq!(send(&[("Host", &host), key, ("Origin", origin)]), 403, "{origin}");
    }
    // A page may not ask with GET either.
    let get = world.raw("GET /api/app.info", &[("Host", &host), key], "");
    assert_eq!(get.status, 404);
    let put = world.raw("PUT /api/app.info", &[("Host", &host), key], "{}");
    assert_eq!(put.status, 405);
}

#[test]
fn the_page_comes_with_strict_headers() {
    let world = World::new();
    let host = format!("127.0.0.1:{}", world.port);
    let get = |path: &str| world.raw(&format!("GET {path}"), &[("Host", &host)], "");
    let files = [
        ("/", "html"),
        ("/app.js", "javascript"),
        ("/app.css", "css"),
        ("/geist.woff2", "woff2"),
        ("/geist-mono.woff2", "woff2"),
    ];
    for (path, kind) in files {
        let answer = get(path);
        assert_eq!(answer.status, 200);
        assert!(answer.body.len() > 100);
        assert!(!answer.body.contains(&world.key));
        for part in [
            kind,
            "default-src 'none'",
            "frame-ancestors 'none'",
            "x-content-type-options: nosniff",
            "referrer-policy: no-referrer",
            "x-frame-options: deny",
            "cache-control: no-store",
        ] {
            assert!(answer.head.contains(part), "{path} has no {part}: {}", answer.head);
        }
        assert!(!answer.head.contains("unsafe"));
    }
    // The page's own style tags need a random word that is never the same.
    let nonce = |answer: &Answer| {
        let (_, rest) = answer.head.split_once("'nonce-").unwrap();
        rest.split_once('\'').unwrap().0.to_string()
    };
    let (first, second) = (get("/"), get("/"));
    assert!(first.body.contains(&format!("content=\"{}\"", nonce(&first))));
    assert!(!first.body.contains("STYLE_NONCE"));
    assert_ne!(nonce(&first), nonce(&second));
    assert_eq!(get("/../Cargo.toml").status, 404);
    assert_eq!(get("/data.sqlite").status, 404);
}

#[test]
fn wrong_requests_get_plain_errors() {
    let world = World::new();
    assert_eq!(world.refused("no.such", json!({}), 404)["code"], "not_found");
    assert_eq!(world.refused("skills.get", json!({}), 400)["code"], "invalid");
    assert_eq!(
        world.refused("skills.get", json!({"id": "lib:x", "more": 1}), 400)["code"],
        "invalid"
    );
    assert_eq!(world.refused("skills.get", json!({"id": "lib:x"}), 404)["code"], "not_found");
    assert_eq!(world.refused("skills.reveal", json!({"id": "/etc"}), 404)["code"], "not_found");
    assert_eq!(world.refused("service.set", json!({"on": "yes"}), 400)["code"], "invalid");
    assert_eq!(world.post("skills.get", "{").status, 400);
    assert_eq!(world.post("app.info", "").status, 200);
    let large = format!("{{\"id\": \"{}\"}}", "x".repeat(5 * 1024 * 1024));
    // The server may close the connection before everything is sent.
    let answer = world.post("skills.get", &large);
    assert_eq!(answer.status, 413);
    assert_eq!(world.call("skills.list", json!({}))["skills"], json!([]));
}

// ---- Every endpoint ----

const ROW: [&str; 24] = [
    "id",
    "slug",
    "name",
    "description",
    "path",
    "content_hash",
    "locations",
    "agents",
    "files",
    "bytes",
    "problems",
    "managed_by",
    "off_id",
    "tags",
    "note",
    "starred",
    "presets",
    "source",
    "update_status",
    "update_detail",
    "cost",
    "usage",
    "starred",
    "id",
];

#[test]
fn skills_have_the_promised_shape() {
    let world = World::new();
    world.skill(".claude/skills/pdf");
    fs::create_dir_all(world.home.join(".codex")).unwrap();

    let list = world.call("skills.list", json!({}));
    assert_eq!(list["installed_agents"], json!(["claude-code", "codex"]));
    assert_eq!(list["unreadable_folders"], json!([]));
    let row = &list["skills"][0];
    assert_fields("skills.list", row, &ROW);
    assert_fields(
        "location",
        &row["locations"][0],
        &["path", "is_link", "agents", "origin", "project_id", "edited"],
    );
    assert_fields("cost", &row["cost"], &["always", "on_use"]);
    assert_fields("usage", &row["usage"], &["runs", "runs_30d", "last_at", "quality"]);
    assert_eq!(row["managed_by"], "disk");
    let disk_id = row["id"].clone();

    let detail = world.call("skills.get", json!({"id": disk_id}));
    assert_fields("skills.get", &detail, &ROW);
    assert!(detail["document"].as_str().unwrap().contains("Hello"));
    assert_eq!(detail["file_list"][0]["path"], "SKILL.md");
    assert_fields("file", &detail["file_list"][0], &["path", "bytes", "executable"]);
    assert_eq!(detail["versions"], json!([]));
    let place = row["locations"][0]["path"].as_str().unwrap();
    assert_eq!(detail["shared_with"][place], json!(["claude-code"]));
    let file = world.call("skills.read_file", json!({"id": disk_id, "path": "SKILL.md"}));
    assert!(file["text"].as_str().unwrap().contains("Hello"));
    world.refused("skills.read_file", json!({"id": disk_id, "path": "../../../etc/passwd"}), 400);

    // A skill outside the library is moved into it before it is shared.
    let codex = json!([{"agent_id": "codex"}]);
    assert_eq!(world.call("skills.deploy", json!({"ids": [disk_id], "targets": codex})), json!({}));
    let row = world.row("pdf");
    assert_eq!((&row["id"], &row["managed_by"]), (&json!("lib:pdf"), &json!("library")));
    assert_eq!(row["agents"], json!(["claude-code", "codex"]));

    let label = json!({"ids": ["lib:pdf"], "note": "n", "starred": true, "add_tags": ["a", "b"]});
    world.call("skills.label", label);
    world.call("tags.rename", json!({"tag": "a", "to": "c"}));
    world.call("tags.delete", json!({"tag": "b"}));
    let row = world.row("pdf");
    assert_eq!(
        (&row["tags"], &row["note"], &row["starred"]),
        (&json!(["c"]), &json!("n"), &json!(true))
    );

    fs::create_dir_all(world.home.join("out")).unwrap();
    let answer = world.call("skills.export", json!({"id": "lib:pdf", "folder": "~/out"}));
    let exported = PathBuf::from(answer["path"].as_str().unwrap());
    assert_eq!(files(&exported), files(&world.home.join(".skill-difference/library/pdf")));

    let undo = world.call("skills.undeploy", json!({"ids": ["lib:pdf"], "targets": codex}));
    assert_eq!(undo["undo_ids"].as_array().unwrap().len(), 1);
    assert_eq!(world.row("pdf")["agents"], json!(["claude-code"]));
}

#[test]
fn installing_and_updating_have_the_promised_shape() {
    let world = World::new();
    fs::create_dir_all(world.home.join(".claude")).unwrap();
    world.skill("downloads/pdf");
    world.skill("downloads/word");
    let from = json!({"from": "~/downloads"});

    let cancelled = world.call("install.preview", from.clone());
    world.call("install.cancel", json!({"preview_id": cancelled["preview_id"]}));
    let preview = world.call("install.preview", from);
    assert_fields(
        "source",
        &preview["source"],
        &["kind", "url", "reference", "subpath", "revision"],
    );
    assert_fields(
        "preview",
        &preview["skills"][0],
        &["subpath", "name", "description", "slug", "installed", "files", "bytes", "findings"],
    );
    let answer = world.call(
        "install.confirm",
        json!({
            "preview_id": preview["preview_id"],
            "choices": [{"subpath": "pdf"}, {"subpath": "word", "name": "docs"}],
            "targets": [{"agent_id": "claude-code"}],
            "mode": "copy",
        }),
    );
    assert_eq!(answer, json!({"slugs": ["pdf", "docs"]}));
    assert!(world.home.join(".claude/skills/docs/SKILL.md").is_file());

    // Now a skill that has a repository behind it.
    let repo = Repo::new();
    repo.skill("skills/sheet");
    repo.push("main");
    let preview = world.call("install.preview", json!({"from": repo.url()}));
    let choices = json!([{"subpath": "skills/sheet"}]);
    let id = &preview["preview_id"];
    world.call("install.confirm", json!({"preview_id": id, "choices": choices, "targets": []}));
    repo.write("skills/sheet/SKILL.md", "---\nname: sheet\ndescription: New\n---\nNew\n");
    repo.skill("skills/extra");
    repo.push("main");

    let checked = world.call("updates.check", json!({}));
    assert_eq!(checked.as_array().unwrap().len(), 3);
    assert_fields("updates.check", &checked[0], &["slug", "status", "detail"]);
    assert_eq!(world.row("sheet")["update_status"], "available");
    let ids = json!(["lib:sheet"]);
    let preview = world.call("updates.preview", json!({"id": "lib:sheet"}));
    assert_fields("updates.preview", &preview, &["changes", "loses", "findings"]);
    assert_fields("change", &preview["changes"][0], &["path", "kind", "diff"]);
    let applied = world.call("updates.apply", json!({"ids": ids}));
    assert_eq!(applied[0]["status"], "updated");
    assert_fields("updates.apply", &applied[0], &["slug", "status", "detail", "kept_copies"]);

    let repos = world.call("repos.list", json!({}));
    assert_eq!(repos[0]["new_skills"], json!([{"subpath": "skills/extra", "name": "extra"}]));
    world.call("repos.dismiss", json!({"url": repos[0]["url"], "subpath": "skills/extra"}));
    assert_eq!(world.call("repos.list", json!({}))[0]["new_skills"], json!([]));
    world.call("updates.set_source", json!({"id": "lib:sheet", "source": null}));
    assert_eq!(world.row("sheet")["source"]["kind"], "local");

    let target = json!({"targets": [{"agent_id": "claude-code"}]});
    assert_eq!(world.call("agent_skill.install", target.clone()), json!({"slug": "manage-skills"}));
    // Doing it again is fine.
    world.call("agent_skill.install", target);
    assert_eq!(world.row("manage-skills")["agents"], json!(["claude-code"]));
}

#[test]
fn insights_and_organizing_have_the_promised_shape() {
    let world = World::new();
    world.skill(".claude/skills/pdf");
    world.skill(".codex/skills/pdf");
    world.skill(".claude/skills/other");
    let call = json!({"type": "tool_use", "id": "t1", "name": "Skill", "input": {"skill": "pdf"}});
    let now = skill_difference::app::now();
    let line = json!({
        "type": "assistant", "timestamp": now, "cwd": "/work", "message": {"content": [call]},
    });
    world.write(".claude/projects/-work/one.jsonl", &format!("{line}\n"));

    // Nobody reads a conversation before the person said yes.
    assert_eq!(world.call("usage.refresh", json!({}))["logs_read"], 0);
    assert_eq!(world.call("usage.chart", json!({"days": 30, "by": "skill"})), json!([]));
    assert_eq!(world.call("settings.save", json!({"read_logs": true}))["read_logs"], true);
    let refreshed = world.call("usage.refresh", json!({}));
    assert_eq!(refreshed["logs_read"], 1);
    assert_fields("usage.refresh", &refreshed["agents"][0], &["agent_id", "quality", "found"]);
    for by in ["skill", "agent", "project"] {
        let chart = world.call("usage.chart", json!({"days": 30, "by": by}));
        assert_fields("usage.chart", &chart[0], &["day", "key", "runs"]);
    }
    let groups = world.call("insights.duplicates", json!({}));
    assert_eq!((&groups[0]["kind"], &groups[0]["name"]), (&json!("identical"), &json!("pdf")));
    assert_eq!(groups[0]["ids"].as_array().unwrap().len(), 2);
    let unused = world.call("insights.unused", json!({"days": 90}));
    assert_fields("insights.unused", &unused, &["ids", "unknown_ids", "tracked_since"]);

    let other = world.row("other")["id"].clone();
    assert_eq!(world.call("skills.adopt", json!({"ids": [other]})), json!({"slugs": ["other"]}));
    let draft = json!({"name": "Work", "slugs": ["other"]});
    let preset = world.call("presets.save", draft)["id"].clone();
    let presets = world.call("presets.list", json!({}));
    assert_fields("preset", &presets[0], &["id", "name", "description", "icon", "slugs"]);
    assert_eq!(world.row("other")["presets"], json!([preset]));
    let codex = json!([{"agent_id": "codex"}]);
    world.call("presets.add_to", json!({"id": preset, "targets": codex}));
    assert_eq!(world.row("other")["agents"], json!(["claude-code", "codex"]));
    let undo = world.call("presets.remove_from", json!({"id": preset, "targets": codex}));
    assert_eq!(undo["undo_ids"].as_array().unwrap().len(), 1);
    world.call("presets.order", json!({"ids": [preset]}));
    world.call("presets.delete", json!({"id": preset}));

    world.skill("code/app/.claude/skills/deploy");
    let found = world.call("projects.find", json!({"folder": "~/code"}));
    let path = world.home.join("code").join("app");
    assert_eq!(found, json!({"paths": [path]}));
    let project = world.call("projects.add", json!({"path": path}))["id"].clone();
    let projects = world.call("projects.list", json!({}));
    assert_fields("project", &projects[0], &["id", "name", "path", "kind", "exists", "skills"]);
    let skill = &projects[0]["skills"][0];
    assert_fields("project skill", skill, &["name", "path", "agents", "slug", "status"]);
    assert_eq!(skill["status"], "project_only");
    assert_eq!(world.row("deploy")["locations"][0]["project_id"], project);
    world.call("projects.pull", json!({"id": project, "path": skill["path"]}));
    world.write("code/app/.claude/skills/deploy/SKILL.md", "---\nname: deploy\n---\nChanged\n");
    let body = json!({"id": project, "path": skill["path"], "confirm": {"edited": true}});
    world.call("projects.push", body);
    assert_eq!(world.call("projects.list", json!({}))[0]["skills"][0]["status"], "same");
    world.call("projects.order", json!({"ids": [project]}));
    world.call("projects.remove", json!({"id": project}));
    assert!(path.join(".claude/skills/deploy/SKILL.md").is_file());

    let agents = world.call("agents.list", json!({}));
    let agents = agents.as_array().unwrap();
    assert!(agents.len() > 50);
    assert_fields(
        "agent",
        &agents[0],
        &[
            "id",
            "name",
            "skills_dir",
            "project_dir",
            "also_reads",
            "installed",
            "enabled",
            "custom",
            "icon",
            "default_skills_dir",
            "usage",
            "mcp",
        ],
    );
    let claude = agents.iter().find(|agent| agent["id"] == "claude-code").unwrap();
    assert_eq!(claude["skills_dir"], "~/.claude/skills");
    assert_eq!((&claude["usage"], &claude["mcp"]), (&json!("exact"), &json!(true)));
    world.call("agents.save", json!({"id": "claude-code", "skills_dir": null, "enabled": true}));
    let custom = json!({"id": "mine", "custom_name": "Mine", "skills_dir": "~/mine/skills"});
    world.call("agents.save", custom);
    world.call("agents.order", json!({"ids": ["mine"]}));
    world.call("agents.delete", json!({"id": "mine"}));
}

#[test]
fn mcp_backup_and_settings_have_the_promised_shape() {
    let world = World::new();
    world.write(".claude.json", "{\"mcpServers\": {}}");
    fs::create_dir_all(world.home.join(".claude")).unwrap();
    let server = json!({
        "name": "files", "on": true, "transport": "stdio", "command": "npx", "args": ["files"],
        "url": null, "env": {"TOKEN": "very-secret"}, "headers": {},
    });
    let place = json!({"agent_id": "claude-code", "name": "files"});
    let with = |field: &str, value: Value| {
        let mut body = place.clone();
        body[field] = value;
        body
    };
    world.call("mcp.save", with("server", server));
    let agents = world.call("mcp.list", json!({}));
    assert_fields("mcp.list", &agents[0], &["agent_id", "file", "error", "servers"]);
    assert_eq!(agents[0]["servers"][0]["env"]["TOKEN"], "••••");
    assert_fields(
        "server",
        &agents[0]["servers"][0],
        &["name", "on", "transport", "command", "args", "url", "env", "headers"],
    );
    world.call("mcp.switch", with("on", json!(false)));
    let undo = world.call("mcp.remove", place.clone());
    assert_eq!(world.call("mcp.list", json!({}))[0]["servers"], json!([]));
    world.call("mcp.undo", undo);
    assert_eq!(world.call("mcp.list", json!({}))[0]["servers"][0]["on"], false);

    let status = world.call("backup.status", json!({}));
    assert_fields(
        "backup.status",
        &status,
        &[
            "connected",
            "url",
            "branch",
            "device",
            "auto",
            "last_at",
            "pending",
            "error",
            "conflicts",
        ],
    );
    assert_eq!(world.call("backup.history", json!({})), json!([]));
    world.call("backup.disconnect", json!({}));
    world.refused("backup.run", json!({}), 400);
    world.refused("backup.connect", json!({"url": "http://example.com/a"}), 400);

    let fields = [
        "theme",
        "text_size",
        "language",
        "mode",
        "library_path",
        "proxy",
        "check_every_hours",
        "auto_update",
        "auto_backup",
        "read_logs",
        "device",
    ];
    assert_fields("settings.get", &world.call("settings.get", json!({})), &fields);
    let saved = world.call("settings.save", json!({"theme": "dark", "auto_backup": true}));
    assert_fields("settings.save", &saved, &fields);
    assert_eq!((&saved["theme"], &saved["auto_backup"]), (&json!("dark"), &json!(true)));
    world.refused("settings.save", json!({"theme": "pink"}), 400);
    let status = world.call("service.status", json!({}));
    assert_fields("service.status", &status, &["supported", "on"]);
    let activity = world.call("activity.list", json!({"limit": 1}));
    assert_eq!(activity.as_array().unwrap().len(), 1);
    assert_fields("activity.list", &activity[0], &["at", "action", "detail"]);
    let info = world.call("app.info", json!({}));
    assert_fields("app.info", &info, &["version", "data_folder", "platform", "latest_version"]);
}

// ---- One long story ----

#[test]
fn a_skill_goes_through_everything_and_comes_back() {
    let world = World::new();
    world.skill(".claude/skills/pdf");
    world.write(".claude/skills/pdf/data/numbers.bin", "\u{0}\u{1}two\r\n");
    fs::create_dir_all(world.home.join(".codex/skills")).unwrap();
    let agents = || files(&world.home.join(".claude/skills")).into_iter().collect::<Vec<_>>();
    let library = world.home.join(".skill-difference/library/pdf");
    let original = files(&world.home.join(".claude/skills/pdf"));

    // Into the library: the same bytes, and the agent still has the skill.
    let id = world.row("pdf")["id"].clone();
    world.call("skills.adopt", json!({"ids": [id]}));
    assert_eq!(files(&library), original);
    assert!(world.home.join(".claude/skills/pdf/SKILL.md").is_file());

    // Into a second agent, as a copy.
    let codex = json!([{"agent_id": "codex"}]);
    world.call("skills.deploy", json!({"ids": ["lib:pdf"], "targets": codex, "mode": "copy"}));
    let copy = world.home.join(".codex/skills/pdf");
    assert_eq!(files(&copy), original);

    // An edit reaches the library and both agents.
    let hash = world.row("pdf")["content_hash"].clone();
    let text = "---\nname: pdf\ndescription: Better\n---\nEdited\n";
    let edit = json!({"id": "lib:pdf", "path": "SKILL.md", "text": text, "expected_hash": hash});
    let edited = world.call("skills.edit", edit.clone());
    assert_eq!(edited["kept_copies"], json!([]));
    assert_eq!(world.row("pdf")["content_hash"], edited["content_hash"]);
    for place in [&library, &copy, &world.home.join(".claude/skills/pdf")] {
        assert_eq!(fs::read_to_string(place.join("SKILL.md")).unwrap(), text);
    }
    // The same edit again is about an older text.
    assert_eq!(world.refused("skills.edit", edit, 409)["code"], "conflict");

    // Back to the first version.
    let versions = world.call("skills.get", json!({"id": "lib:pdf"}))["versions"].clone();
    assert_fields("version", &versions[0], &["id", "at", "reason", "content_hash"]);
    world.call("skills.restore_version", json!({"id": "lib:pdf", "version_id": versions[0]["id"]}));
    assert_eq!(files(&library), original);
    assert_eq!(files(&copy), original);

    // Off and on again.
    let before = (agents(), files(&copy));
    world.call("skills.switch_off", json!({"id": "lib:pdf"}));
    let off = world.row("pdf");
    assert_eq!(off["agents"], json!([]));
    assert_eq!(off["locations"].as_array().unwrap().len(), 2);
    assert!(!copy.exists());
    world.call("skills.switch_on", json!({"id": off["off_id"]}));
    assert_eq!((agents(), files(&copy)), before);
    assert_eq!(world.row("pdf")["off_id"], Value::Null);

    // A copy that the person changed is never lost without asking.
    fs::write(copy.join("SKILL.md"), "my own").unwrap();
    let is_edited = |row: Value| {
        row["locations"].as_array().unwrap().iter().any(|place| place["edited"] == true)
    };
    assert!(is_edited(world.row("pdf")));
    let error = world.refused("skills.delete", json!({"ids": ["lib:pdf"]}), 409);
    assert_eq!(
        (&error["code"], &error["needs"]),
        (&json!("needs_confirmation"), &json!(["edited"]))
    );
    assert_eq!(fs::read_to_string(copy.join("SKILL.md")).unwrap(), "my own");

    // Deleted everywhere, and back exactly as it was.
    let before = (agents(), files(&copy), files(&library));
    let delete = json!({"ids": ["lib:pdf"], "confirm": {"edited": true}});
    let undo = world.call("skills.delete", delete.clone())["undo_id"].clone();
    assert_eq!(world.call("skills.list", json!({}))["skills"], json!([]));
    let trash = world.call("trash.list", json!({}));
    assert_eq!(trash[0]["id"], undo);
    assert_fields("trash.list", &trash[0], &["id", "kind", "label", "at", "items"]);
    world.call("trash.restore", json!({"id": undo}));
    assert_eq!((agents(), files(&copy), files(&library)), before);

    let undo = world.call("skills.delete", delete)["undo_id"].clone();
    world.call("trash.delete_forever", json!({"id": undo}));
    assert_eq!(world.call("trash.list", json!({})), json!([]));
    world.refused("trash.restore", json!({"id": undo}), 404);
}
