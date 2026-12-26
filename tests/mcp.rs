//! Changes MCP settings in made-up home folders.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use skill_difference::app::App;
use skill_difference::error::Code;
use skill_difference::mcp::{self, MASK, McpServer, Transport};
use tempfile::TempDir;

const SECRET: &str = "very-secret-value";

/// Every supported agent, with its settings file on macOS and Linux.
const FILES: [(&str, &str); 13] = [
    ("claude-code", ".claude.json"),
    ("codex", ".codex/config.toml"),
    ("cursor", ".cursor/mcp.json"),
    ("grok", ".grok/config.toml"),
    ("gemini-cli", ".gemini/settings.json"),
    ("windsurf", ".config/devin/mcp_config.json"),
    ("opencode", ".config/opencode/opencode.json"),
    ("github-copilot", ".copilot/mcp-config.json"),
    ("droid", ".factory/mcp.json"),
    ("qwen-code", ".qwen/settings.json"),
    ("kiro", ".kiro/settings/mcp.json"),
    ("cline", ".cline/data/settings/cline_mcp_settings.json"),
    ("qoder", ".qoder/settings.json"),
];

struct Setup {
    _home: TempDir,
    app: App,
}

fn setup() -> Setup {
    let home = TempDir::new().unwrap();
    let app = App::open(home.path()).unwrap();
    Setup { _home: home, app }
}

impl Setup {
    fn write(&self, file: &str, text: &str) -> PathBuf {
        let path = self.app.home.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn json(&self, file: &str) -> Value {
        serde_json::from_slice(&fs::read(self.app.home.join(file)).unwrap()).unwrap()
    }

    fn servers(&self, agent_id: &str) -> Vec<McpServer> {
        let all = mcp::list(&self.app).unwrap();
        let agent = all.into_iter().find(|agent| agent.agent_id == agent_id).unwrap();
        assert!(agent.error.is_none(), "{:?}", agent.error);
        agent.servers
    }
}

fn stdio() -> McpServer {
    McpServer {
        name: String::new(),
        on: true,
        transport: Transport::Stdio,
        command: Some("npx".to_string()),
        args: vec!["-y".to_string(), "--token".to_string(), SECRET.to_string()],
        url: None,
        env: BTreeMap::from([("API_KEY".to_string(), SECRET.to_string())]),
        headers: BTreeMap::new(),
    }
}

fn http() -> McpServer {
    McpServer {
        name: String::new(),
        on: true,
        transport: Transport::Http,
        command: None,
        args: Vec::new(),
        url: Some("https://example.com/mcp".to_string()),
        env: BTreeMap::new(),
        headers: BTreeMap::from([("Authorization".to_string(), SECRET.to_string())]),
    }
}

#[test]
fn a_missing_file_is_an_empty_list() {
    let setup = setup();
    let all = mcp::list(&setup.app).unwrap();
    assert_eq!(all.len(), FILES.len());
    assert!(all.iter().all(|agent| agent.servers.is_empty() && agent.error.is_none()));
    assert!(!setup.app.home.join(".claude.json").exists());
}

#[test]
fn every_agent_can_save_show_switch_remove_and_undo() {
    for (agent, file) in FILES {
        let setup = setup();
        let app = &setup.app;
        mcp::save(app, agent, "local", &stdio()).unwrap();
        mcp::save(app, agent, "web", &http()).unwrap();
        if !cfg!(windows) {
            let text = fs::read_to_string(app.home.join(file)).unwrap();
            assert!(text.contains(SECRET), "{agent}");
        }

        let servers = setup.servers(agent);
        assert_eq!(servers.len(), 2, "{agent}");
        assert!(!serde_json::to_string(&servers).unwrap().contains(SECRET), "{agent}");
        let local = servers.iter().find(|server| server.name == "local").unwrap();
        assert_eq!(local.args, ["-y", "--token", MASK]);
        assert_eq!(local.env["API_KEY"], MASK);
        let web = servers.iter().find(|server| server.name == "web").unwrap();
        assert!(web.transport == Transport::Http && web.headers["Authorization"] == MASK);

        for name in ["local", "web"] {
            let before = saved_secrets(&setup, agent);
            mcp::switch(app, agent, name, false).unwrap();
            let is_on = |on| setup.servers(agent).iter().any(|s| s.name == name && s.on == on);
            assert!(is_on(false), "{agent}");
            // Saving what the page shows keeps the secrets and the switch.
            let shown = setup.servers(agent).into_iter().find(|s| s.name == name).unwrap();
            mcp::save(app, agent, name, &shown).unwrap();
            assert!(is_on(false), "{agent}");
            mcp::switch(app, agent, name, true).unwrap();
            assert!(is_on(true), "{agent}");

            let undo_id = mcp::remove(app, agent, name).unwrap();
            assert_eq!(setup.servers(agent).len(), 1, "{agent}");
            mcp::undo(app, &undo_id).unwrap();
            assert_eq!(mcp::undo(app, &undo_id).unwrap_err().code, Code::NotFound);
            assert_eq!(setup.servers(agent).len(), 2, "{agent}");
            assert_eq!(saved_secrets(&setup, agent), before, "{agent}");
        }
    }
}

/// How often the secret is in the agent's file.
fn saved_secrets(setup: &Setup, agent: &str) -> usize {
    let all = mcp::list(&setup.app).unwrap();
    let file = &all.iter().find(|row| row.agent_id == agent).unwrap().file;
    fs::read_to_string(file).unwrap().matches(SECRET).count()
}

#[test]
fn json_settings_around_the_server_stay_byte_for_byte() {
    let setup = setup();
    let before = "{\n   \"numbers\": [1,2 , 1e5],\n   \"mcpServers\": {\n      \"a\": {\"command\": \"x\", \"extra\": 1}";
    let after = "\n   },\n   \"projects\": {\"z\": 1, \"a\": \"\\u00e9\"}\n}\n";
    let path = setup.write(".claude.json", &format!("{before}{after}"));

    mcp::save(&setup.app, "claude-code", "new", &stdio()).unwrap();
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.starts_with(before) && text.ends_with(after), "{text}");

    mcp::remove(&setup.app, "claude-code", "new").unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), format!("{before}{after}"));
}

#[test]
fn toml_settings_and_comments_stay() {
    let setup = setup();
    let text = "# mine\nmodel = \"o\" # best\n\n[mcp_servers.a]\n# why\ncommand = \"x\" # here\nstartup_timeout_sec = 5\n\n[mcp_servers.a.env]\nK = \"v\" # kept\n\n[other]\nx = 1\n";
    let path = setup.write(".codex/config.toml", text);
    let mut server = setup.servers("codex").remove(0);
    server.command = Some("y".to_string());
    mcp::save(&setup.app, "codex", "a", &server).unwrap();
    let expected = text.replace("command = \"x\"", "command = \"y\"");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
}

#[test]
fn unknown_fields_and_the_kind_of_connection_stay() {
    let setup = setup();
    setup.write(
        ".claude.json",
        r#"{"mcpServers": {"s": {"type": "sse", "url": "https://a.b/sse", "timeout": 9}}}"#,
    );
    let mut server = setup.servers("claude-code").remove(0);
    server.url = Some("https://a.b/new".to_string());
    mcp::save(&setup.app, "claude-code", "s", &server).unwrap();
    let expected = json!({"type": "sse", "url": "https://a.b/new", "timeout": 9});
    assert_eq!(setup.json(".claude.json")["mcpServers"]["s"], expected);
}

#[test]
fn changing_from_a_program_to_an_address_leaves_nothing_behind() {
    let setup = setup();
    mcp::save(&setup.app, "droid", "s", &stdio()).unwrap();
    let mut server = http();
    server.headers.clear();
    mcp::save(&setup.app, "droid", "s", &server).unwrap();
    let expected = json!({"type": "http", "url": "https://example.com/mcp"});
    assert_eq!(setup.json(".factory/mcp.json")["mcpServers"]["s"], expected);
}

#[test]
fn a_file_with_comments_is_shown_but_not_changed() {
    let setup = setup();
    let text = "{\n  // mine\n  \"mcpServers\": {\"a\": {\"command\": \"x\"},}\n}";
    let path = setup.write(".cursor/mcp.json", text);
    assert_eq!(setup.servers("cursor")[0].name, "a");
    let error = mcp::save(&setup.app, "cursor", "b", &stdio()).unwrap_err();
    assert_eq!(error.code, Code::Unsupported);
    assert!(error.message.contains("comments"));
    assert_eq!(fs::read_to_string(path).unwrap(), text);
}

#[test]
fn a_broken_file_gives_an_error_without_its_content() {
    let setup = setup();
    setup.write(".codex/config.toml", &format!("a = 1\nkey = {SECRET} oops\n"));
    setup.write(".cursor/mcp.json", &format!("{{\"k\": {SECRET}}}"));
    let all = mcp::list(&setup.app).unwrap();
    for agent in ["codex", "cursor"] {
        let row = all.iter().find(|row| row.agent_id == agent).unwrap();
        let error = row.error.as_deref().unwrap();
        assert!(error.contains("line") && !error.contains(SECRET), "{error}");
        let error = mcp::save(&setup.app, agent, "x", &stdio()).unwrap_err();
        assert!(!error.to_string().contains(SECRET));
    }
}

#[test]
fn a_hidden_value_without_a_stored_one_is_refused() {
    let setup = setup();
    let mut server = stdio();
    server.env.insert("NEW".to_string(), MASK.to_string());
    let error = mcp::save(&setup.app, "cursor", "s", &server).unwrap_err();
    assert_eq!(error.code, Code::Invalid);
    assert!(error.message.contains("NEW") && !error.message.contains(SECRET));
    assert!(!setup.app.home.join(".cursor/mcp.json").exists());
}

#[test]
fn opencode_uses_its_own_shapes() {
    let setup = setup();
    let file = ".config/opencode/opencode.json";
    mcp::save(&setup.app, "opencode", "old", &stdio()).unwrap();
    mcp::switch(&setup.app, "opencode", "old", false).unwrap();
    let old = json!({"type": "local", "command": ["npx", "-y", "--token", SECRET],
                     "environment": {"API_KEY": SECRET}, "enabled": false});
    assert_eq!(setup.json(file)["mcp"]["old"], old);

    // Version 2 keeps servers one level deeper, next to other settings.
    setup.write(file, r#"{"mcp": {"timeout": {"catalog": 1}, "servers": {}}}"#);
    mcp::save(&setup.app, "opencode", "new", &http()).unwrap();
    mcp::switch(&setup.app, "opencode", "new", false).unwrap();
    assert_eq!(setup.json(file)["mcp"]["servers"]["new"]["disabled"], json!(true));
    assert_eq!(setup.servers("opencode").len(), 1);
}

#[test]
fn an_agent_without_an_off_switch_gets_the_exact_entry_back() {
    let setup = setup();
    let entry = json!({"command": "x", "args": ["--password", SECRET], "custom": {"deep": [1]}});
    let text = json!({"mcpServers": {"s": entry}}).to_string();
    setup.write(".cursor/mcp.json", &text);
    mcp::switch(&setup.app, "cursor", "s", false).unwrap();
    assert_eq!(setup.json(".cursor/mcp.json"), json!({"mcpServers": {}}));
    mcp::switch(&setup.app, "cursor", "s", true).unwrap();
    assert_eq!(setup.json(".cursor/mcp.json")["mcpServers"]["s"], entry);
}

#[test]
fn undo_refuses_to_replace_a_new_server_and_strange_ids() {
    let setup = setup();
    mcp::save(&setup.app, "kiro", "s", &stdio()).unwrap();
    let undo_id = mcp::remove(&setup.app, "kiro", "s").unwrap();
    mcp::save(&setup.app, "kiro", "s", &http()).unwrap();
    assert_eq!(mcp::undo(&setup.app, &undo_id).unwrap_err().code, Code::Conflict);
    assert_eq!(mcp::undo(&setup.app, "../data").unwrap_err().code, Code::NotFound);
}

#[test]
fn secrets_never_reach_the_database_and_old_files_are_kept_privately() {
    let setup = setup();
    mcp::save(&setup.app, "cursor", "s", &stdio()).unwrap();
    mcp::switch(&setup.app, "cursor", "s", false).unwrap();
    mcp::switch(&setup.app, "cursor", "s", true).unwrap();
    mcp::remove(&setup.app, "cursor", "s").unwrap();
    for file in ["data.sqlite", "data.sqlite-wal"] {
        let bytes = fs::read(setup.app.data.join(file)).unwrap_or_default();
        assert!(!bytes.windows(SECRET.len()).any(|part| part == SECRET.as_bytes()));
    }
    let copies = setup.app.data.join("config-backups/cursor");
    assert_eq!(fs::read_dir(&copies).unwrap().count(), 3);
    #[cfg(unix)]
    for copy in fs::read_dir(&copies).unwrap() {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(copy.unwrap().metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
}

#[test]
fn wrong_requests_are_refused_in_plain_words() {
    let setup = setup();
    let refused = |agent: &str, name: &str, server: McpServer| {
        mcp::save(&setup.app, agent, name, &server).unwrap_err().code
    };
    assert_eq!(refused("unknown", "s", stdio()), Code::Unsupported);
    assert_eq!(refused("cursor", " ", stdio()), Code::Invalid);
    assert_eq!(refused("cursor", "s", McpServer { command: None, ..stdio() }), Code::Invalid);
    let url = Some("file:///etc/passwd".to_string());
    assert_eq!(refused("cursor", "s", McpServer { url, ..http() }), Code::Invalid);
    assert_eq!(
        refused("cursor", "s", McpServer { name: "t".to_string(), ..stdio() }),
        Code::Invalid
    );
    let missing = mcp::switch(&setup.app, "cursor", "s", true).unwrap_err();
    assert_eq!(missing.code, Code::NotFound);
}
