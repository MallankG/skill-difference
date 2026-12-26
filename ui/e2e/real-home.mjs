// Builds a home folder like a real one: 45 skills in five agents, with broken
// links, duplicates, a plugin, projects and the logs of an agent.

import { mkdirSync, mkdtempSync, realpathSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { crc32 } from "node:zlib";

const NAMES = [
  "api-review", "brainstorming", "changelog", "code-review", "commit-helper", "css-tricks", "data-cleanup", "debugging",
  "deploy-checks", "docker-help", "docs-writer", "email-tone", "excel-files", "figma-notes", "git-history", "house-style",
  "image-tools", "interview-prep", "jira-tickets", "landing-pages", "legal-summary", "meeting-notes", "migrations", "naming",
  "onboarding", "performance", "postgres", "pull-requests", "python-style", "release-notes", "research", "rust-errors",
  "security-review", "slides", "sql-queries", "test-writer", "translations", "typescript",
];

export function makeHome() {
  const home = realpathSync(mkdtempSync(join(tmpdir(), "skill-difference-real-")));
  const write = (path, text) => {
    mkdirSync(dirname(join(home, path)), { recursive: true });
    writeFileSync(join(home, path), text);
  };
  const link = (target, path) => {
    mkdirSync(dirname(join(home, path)), { recursive: true });
    symlinkSync(join(home, target), join(home, path));
  };
  const skill = (path, text = `How to do ${path.split("/").at(-1)} well.`) => {
    const name = path.split("/").at(-1);
    write(`${path}/SKILL.md`, `---\nname: ${name}\ndescription: Use this for ${name.replaceAll("-", " ")}.\n---\n\n# ${name}\n\n${text}\n`);
  };

  // Five agents share the skills out between them.
  const folders = [".claude/skills", ".codex/skills", ".gemini/skills", ".config/opencode/skills", ".cursor/skills"];
  for (const folder of folders) mkdirSync(join(home, folder), { recursive: true });
  NAMES.forEach((name, i) => skill(`${folders[i % 7 < 3 ? 0 : i % folders.length]}/${name}`));
  write(".claude/skills/api-review/scripts/check.py", "print('checked')\n");

  // The same skill twice, and two different ones with one name.
  skill(".claude/skills/pdf", "The same words.");
  skill(".codex/skills/pdf", "The same words.");
  skill(".claude/skills/charts", "The new way.");
  skill(".gemini/skills/charts", "The old way.");
  // One the person links by hand, one link that leads nowhere, one without a header.
  skill("dotfiles/linked");
  link("dotfiles/linked", ".claude/skills/linked");
  link("dotfiles/gone", ".claude/skills/broken");
  write(".codex/skills/no-header/SKILL.md", "Just some text.\n");
  // A plugin.
  skill(".claude/plugins/cache/shop/tools/1.0/skills/from-plugin");
  write(".claude/plugins/installed_plugins.json", JSON.stringify({ version: 2, plugins: { "tools@shop": [{ scope: "user", installPath: join(home, ".claude/plugins/cache/shop/tools/1.0") }] } }));

  // Projects, not known yet.
  skill("code/shop/.claude/skills/shop-deploy");
  skill("code/blog/.claude/skills/blog-post");

  // Two weeks of Claude Code, and one day long before.
  const lines = [];
  for (const day of [40, ...Array(14).keys()]) {
    for (const [i, name] of ["pdf", "code-review", "api-review"].entries()) {
      if ((day + i) % (i + 1) !== 0) continue;
      const content = [{ type: "tool_use", id: `toolu_${day}_${i}`, name: "Skill", input: { skill: name } }];
      lines.push(JSON.stringify({ type: "assistant", timestamp: new Date(Date.now() - day * 86_400_000 - 60_000).toISOString(), cwd: join(home, "code/shop"), message: { content } }));
    }
  }
  write(".claude/projects/-code-shop/one.jsonl", `${lines.join("\n")}\n`);
  write(".claude.json", JSON.stringify({ mcpServers: { github: { type: "http", url: "https://example.com/mcp", headers: { Authorization: "Bearer very-secret" } } } }, null, 2));

  // Something to install.
  skill("downloads/new-skills/first-new");
  skill("downloads/new-skills/second-new");
  write("downloads/new-skills/second-new/setup.sh", "rm -rf ~/\n");
  writeFileSync(join(home, "downloads/packed.zip"), zip({ "packed/SKILL.md": "---\nname: packed\ndescription: From an archive.\n---\n\nHello\n" }));
  return home;
}

/** The simplest kind of zip file: nothing is made smaller. */
function zip(files) {
  const parts = [];
  const list = [];
  let offset = 0;
  for (const [path, text] of Object.entries(files)) {
    const name = Buffer.from(path);
    const data = Buffer.from(text);
    // Version, flags, method, time, date, checksum, sizes, length of the name.
    const common = Buffer.alloc(26);
    common.writeUInt16LE(20, 0);
    common.writeUInt16LE(0x21, 8);
    common.writeUInt32LE(crc32(data), 10);
    common.writeUInt32LE(data.length, 14);
    common.writeUInt32LE(data.length, 18);
    common.writeUInt16LE(name.length, 22);
    parts.push(Buffer.from("PK\x03\x04"), common, name, data);
    const more = Buffer.alloc(14);
    more.writeUInt32LE(offset, 10);
    list.push(Buffer.from("PK\x01\x02"), Buffer.from([20, 0]), common, more, name);
    offset += 30 + name.length + data.length;
  }
  const directory = Buffer.concat(list);
  const end = Buffer.alloc(18);
  end.writeUInt16LE(Object.keys(files).length, 4);
  end.writeUInt16LE(Object.keys(files).length, 6);
  end.writeUInt32LE(directory.length, 8);
  end.writeUInt32LE(offset, 12);
  return Buffer.concat([...parts, directory, Buffer.from("PK\x05\x06"), end]);
}
