//! Where each agent keeps its MCP servers, and what it calls each setting.
//!
//! An agent is listed only when its own documentation describes the file.

use std::path::{Path, PathBuf};

use crate::files;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Json,
    Toml,
}

/// How a server is switched off without losing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    /// The agent understands `"disabled": true`.
    Disabled,
    /// The agent understands `enabled = false`.
    Enabled,
    /// The agent has no such field, so we keep the entry in our own folder.
    Aside,
}

pub struct McpAgent {
    pub id: &'static str,
    /// Possible files, relative to the home folder. The first one that exists
    /// is used. When none exists, the first name is created.
    pub files: &'static [&'static str],
    pub windows_files: Option<&'static [&'static str]>,
    pub format: Format,
    /// The setting that holds all servers.
    pub container: &'static str,
    /// Names of the address setting. The first one is used for new servers.
    pub url_keys: &'static [&'static str],
    pub env_key: &'static str,
    pub headers_key: &'static str,
    /// The value of `type`, for agents that want one.
    pub stdio_type: Option<&'static str>,
    pub http_type: Option<&'static str>,
    pub switch: Switch,
}

/// The most common shape. Each agent below names only what is different.
const COMMON: McpAgent = McpAgent {
    id: "",
    files: &[],
    windows_files: None,
    format: Format::Json,
    container: "mcpServers",
    url_keys: &["url"],
    env_key: "env",
    headers_key: "headers",
    stdio_type: None,
    http_type: None,
    switch: Switch::Aside,
};

pub const AGENTS: &[McpAgent] = &[
    // https://code.claude.com/docs/en/mcp (user scope). Its off switch is a
    // list per project, so there is no field that means "off everywhere".
    McpAgent {
        id: "claude-code",
        files: &[".claude.json"],
        stdio_type: Some("stdio"),
        http_type: Some("http"),
        ..COMMON
    },
    // https://learn.chatgpt.com/docs/extend/mcp
    McpAgent {
        id: "codex",
        files: &[".codex/config.toml"],
        format: Format::Toml,
        container: "mcp_servers",
        headers_key: "http_headers",
        switch: Switch::Enabled,
        ..COMMON
    },
    // https://cursor.com/docs/mcp, now at
    // https://docs.grok.com/build/agents-window/mcp
    McpAgent { id: "cursor", files: &[".cursor/mcp.json"], stdio_type: Some("stdio"), ..COMMON },
    // https://docs.grok.com/build/features/mcp-servers. `enabled` is described in
    // https://github.com/xai-org/grok-build/blob/main/crates/codegen/xai-grok-pager/docs/user-guide/07-mcp-servers.md
    McpAgent {
        id: "grok",
        files: &[".grok/config.toml"],
        format: Format::Toml,
        container: "mcp_servers",
        switch: Switch::Enabled,
        ..COMMON
    },
    // https://geminicli.com/docs/tools/mcp-server. `url` means the older SSE.
    McpAgent {
        id: "gemini-cli",
        files: &[".gemini/settings.json"],
        url_keys: &["httpUrl", "url"],
        ..COMMON
    },
    // https://docs.devin.ai/windsurf/plugins/cascade/mcp (the file moved away
    // from ~/.codeium) and, for `disabled`,
    // https://docs.devin.ai/cli/extensibility/mcp/configuration
    McpAgent {
        id: "windsurf",
        files: &[".config/devin/mcp_config.json"],
        windows_files: Some(&["AppData/Roaming/devin/mcp_config.json"]),
        url_keys: &["url", "serverUrl"],
        switch: Switch::Disabled,
        ..COMMON
    },
    // https://opencode.ai/docs/mcp-servers (version 2: `mcp.servers`, `disabled`)
    // https://opencode.ai/v1/docs/mcp-servers (version 1: `mcp`, `enabled`)
    // Version 2 reads both: https://opencode.ai/docs/migrate-v1
    McpAgent {
        id: "opencode",
        files: &[".config/opencode/opencode.json", ".config/opencode/opencode.jsonc"],
        container: "mcp",
        env_key: "environment",
        stdio_type: Some("local"),
        http_type: Some("remote"),
        switch: Switch::Enabled,
        ..COMMON
    },
    // https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-mcp-servers
    McpAgent {
        id: "github-copilot",
        files: &[".copilot/mcp-config.json"],
        stdio_type: Some("local"),
        http_type: Some("http"),
        ..COMMON
    },
    // https://docs.factory.com/harness/mcp
    McpAgent {
        id: "droid",
        files: &[".factory/mcp.json"],
        stdio_type: Some("stdio"),
        http_type: Some("http"),
        switch: Switch::Disabled,
        ..COMMON
    },
    // https://qwenlm.github.io/qwen-code-docs/en/developers/tools/mcp-server/
    McpAgent {
        id: "qwen-code",
        files: &[".qwen/settings.json"],
        url_keys: &["httpUrl", "url"],
        ..COMMON
    },
    // https://kiro.dev/docs/mcp/configuration/
    McpAgent {
        id: "kiro",
        files: &[".kiro/settings/mcp.json"],
        switch: Switch::Disabled,
        ..COMMON
    },
    // https://docs.cline.bot/mcp/mcp-overview
    McpAgent {
        id: "cline",
        files: &[".cline/data/settings/cline_mcp_settings.json"],
        http_type: Some("streamableHttp"),
        switch: Switch::Disabled,
        ..COMMON
    },
    // https://docs.qoder.com/cli/mcp-reference
    McpAgent {
        id: "qoder",
        files: &[".qoder/settings.json"],
        http_type: Some("http"),
        switch: Switch::Disabled,
        ..COMMON
    },
];

impl McpAgent {
    /// The settings file to use. It may not exist yet.
    pub fn file(&self, home: &Path) -> PathBuf {
        let files = match self.windows_files {
            Some(files) if cfg!(windows) => files,
            _ => self.files,
        };
        let paths: Vec<PathBuf> = files.iter().map(|file| files::join(home, file)).collect();
        let existing = paths.iter().find(|path| path.exists());
        existing.unwrap_or(&paths[0]).clone()
    }
}

pub fn find(id: &str) -> Option<&'static McpAgent> {
    AGENTS.iter().find(|agent| agent.id == id)
}
