// Made-up skills for the mock server. Dates count back from now.

import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";

export const HOME = "/Users/sam";
const DAY = 86_400_000;
export const ago = (days) => new Date(Date.now() - days * DAY).toISOString();
export const hash = (value) => createHash("sha256").update(JSON.stringify(value)).digest("hex").slice(0, 16);

const built = JSON.parse(readFileSync(new URL("../../data/agents.json", import.meta.url), "utf8"));
const INSTALLED = ["claude-code", "codex", "cursor", "gemini-cli", "opencode", "github-copilot"];
const USAGE = { "claude-code": "exact", codex: "exact", opencode: "estimate" };
const MCP = ["claude-code", "codex", "cursor", "gemini-cli"];

export const agents = [...built]
  .sort((a, b) => rank(a.id) - rank(b.id))
  .map((agent) => ({
    id: agent.id,
    name: agent.name,
    skills_dir: `${HOME}/${agent.skills_dir}`,
    project_dir: agent.project_dir,
    also_reads: (agent.also_reads ?? []).map((path) => `${HOME}/${path}`),
    installed: INSTALLED.includes(agent.id),
    enabled: true,
    custom: false,
    icon: null,
    default_skills_dir: `${HOME}/${agent.skills_dir}`,
    usage: USAGE[agent.id] ?? "none",
    mcp: MCP.includes(agent.id),
  }));

function rank(id) {
  const index = INSTALLED.indexOf(id);
  return index < 0 ? 99 : index;
}

/** Who reads each folder. `.agents/skills` is shared by three agents. */
export const FOLDERS = {
  c: [".claude/skills", ["claude-code"]],
  x: [".codex/skills", ["codex"]],
  u: [".cursor/skills", ["cursor"]],
  g: [".gemini/skills", ["gemini-cli"]],
  o: [".config/opencode/skills", ["opencode"]],
  s: [".agents/skills", ["codex", "opencode", "github-copilot"]],
};

// name | where (folder letters: capital means a copy) | kind | source | last used in days | runs | tags | description
const LINES = `
pdf-tools|cxs|lib|anthropics/skills|1|214|documents,daily|Read, fill, split and merge PDF files. Use when a person mentions a PDF, a form, or wants text and tables taken out of a document.
docx|cx|lib|anthropics/skills|3|96|documents|Create and edit Word documents with headings, tables, comments and tracked changes.
xlsx|cs|lib|anthropics/skills|6|71|documents|Build spreadsheets with formulas, charts and clean formatting. Use for .xlsx, .csv and .tsv files.
pptx|c|lib|anthropics/skills|44|12|documents|Make slide decks from an outline, or change an existing deck.
frontend-design|cus|lib|anthropics/skills|0|183|design,daily|Create distinctive, production-grade interfaces. Use when building web components, pages or applications.
webapp-testing|cx|lib|anthropics/skills|2|88|testing|Test local web applications with Playwright: click through flows, take screenshots and read browser logs.
mcp-builder|c|lib|anthropics/skills|120|4||Guide for building MCP servers that let a model use outside services through well-designed tools.
skill-creator|c|lib|anthropics/skills|9|31|meta|Write new skills, improve existing ones and measure how well they work.
web-design-guidelines|cxug|lib|vercel-labs/agent-skills|1|140|design|Review interface code for common design and accessibility mistakes.
react-best-practices|cxus|lib|vercel-labs/agent-skills|0|261|react,daily|Performance rules for React and Next.js, ordered by how much they matter.
composition-patterns|cu|lib|vercel-labs/agent-skills|17|22|react|Patterns for React components that stay flexible without a pile of boolean props.
deploy-to-vercel|cx|lib|vercel-labs/agent-skills|12|19|release|Deploy the current project and return the preview address.
systematic-debugging|cxugo|lib|obra/superpowers|0|302|daily|Find the root cause before changing code. Use for any bug, failing test or unexpected behaviour.
test-driven-development|cxo|lib|obra/superpowers|1|156|testing,daily|Write the failing test first, watch it fail, then write the least code that makes it pass.
writing-plans|cx|lib|obra/superpowers|5|48|planning|Turn a spec into a plan with small steps that can each be checked.
executing-plans|cx|lib|obra/superpowers|5|41|planning|Carry out a written plan step by step, with a review between batches.
brainstorming|c|lib|obra/superpowers|8|37|planning|Explore what a person really wants before building it, one question at a time.
using-git-worktrees|cx|lib|obra/superpowers|22|15|git|Set up a separate working folder for each feature so that work does not mix.
requesting-code-review|co|lib|obra/superpowers|31|9|review|Ask for a review after each task and before merging.
postgres-best-practices|cxg|lib|supabase/agent-skills|4|57|database|Write fast queries and safe schemas for Postgres, with rules sorted by effect.
supabase|c|lib|supabase/agent-skills|14|18|database|Work with Supabase auth, storage, edge functions and row level security.
stripe-integration|c|lib|stripe/agent-toolkit|61|6|payments|Add payments, subscriptions and webhooks with Stripe, and test them safely.
terraform-style-guide|x|lib|hashicorp/agent-skills|97|3|infra|Write Terraform that follows the official style conventions.
remotion-best-practices|u|lib|remotion-dev/skills|-|0|video|Make videos in React with Remotion: timing, captions, audio and transitions.
commit-messages|cxugos|lib||0|418|git,daily|Write a commit message in the style of the repository. Use before every commit.
release-notes|cx|lib||7|26|release,writing|Turn merged changes into release notes that people who use the product can read.
house-style|cxugos|lib||2|77|writing|Company tone of voice, spelling and words to avoid. Use for any text a customer will read.
api-review|c|lib||19|14|review|Check a new HTTP endpoint for naming, errors, paging and compatibility.
onboarding-guide|c|lib||140|2|writing|Write a first-week guide for a new engineer in a given repository.
sql-explain|cx|lib||33|11|database|Explain a slow query plan in plain words and suggest one change at a time.
日本語校正|cg|lib||3|45|writing|日本語の文章を校正します。敬体と常体の混在、助詞の重なり、長すぎる文を見つけて直します。
代码审查助手|cx|lib||11|29|review|审查代码改动，先指出会影响用户的问题，再说明风格建议。适用于合并请求和本地改动。
번역-검수|c|lib||26|8|writing|한국어 번역을 검수합니다. 어색한 직역과 용어 불일치를 찾아 자연스러운 표현을 제안합니다.
العربية-مراجعة|g|disk||-|0||مراجعة النصوص العربية وتصحيح الأخطاء الإملائية والنحوية قبل النشر.
frontend-design|G|disk||-|0||Create distinctive, production-grade interfaces. An older copy from March.
commit-messages|D|disk||-|0||Write short commit messages.
systematic-debugging|S|off||95|7||Find the root cause before changing code. Older version, kept just in case.
react-best-practices|G|disk||-|0||Performance rules for React and Next.js, ordered by how much they matter.
docx|U|disk||-|0||Create and edit Word documents with headings, tables, comments and tracked changes.
grill-me|c|disk||13|21||Ask hard questions about a plan until every weak spot has an answer.
handoff|C|disk||6|34||Write a handoff note so that another session can continue the work without asking anything.
changelog-bot-legacy|X|disk||210|1||Old changelog helper. Replaced by release-notes.
scratch-notes|C|disk||-|0||
weekly-report|C|disk||18|16||Collect merged pull requests and closed issues of the week into a short report: what shipped, what slipped, what is next.
meeting-notes|C|disk||70|5||Turn a rough transcript into decisions, owners and dates.
figma-export|U|disk||-|0||Export frames from Figma as components.
regex-helper|X|disk||48|3||Build and explain regular expressions with test cases.
k8s-troubleshooter|x|disk||88|4||Work out why a pod does not start: events, limits, probes, images and secrets.
terraform-module-generator-with-company-defaults-and-a-really-long-name-that-someone-forgot-to-shorten|C|disk||-|0||Generates Terraform modules that follow every internal convention we have ever written down, including naming, tagging, state layout, provider pinning, cost allocation, review checklists, security baselines, network ranges, and the exceptions that were granted to three teams in 2023 and never written down anywhere else until someone put all of them in this one description, which every agent now reads at the start of every conversation.
old-design-system|C|broken||-|0||
team-prompts|g|broken||-|0||
yaml-broken|X|badyaml||-|0||Deploy: the fast way
no-header|O|noheader||-|0||
data-pipeline|C|disk||29|9|database|Check a daily data load for missing days, duplicates and late rows.
accessibility-check|cu|lib|vercel-labs/agent-skills|21|13|design|Check a page with the keyboard, a screen reader and contrast rules.
seo-audit|c|off|coreyhaines31/marketingskills|160|2|marketing|Audit a site for search problems and list the fixes in order.
copywriting|c|off|coreyhaines31/marketingskills|75|8|marketing,writing|Write or improve marketing copy for a landing page.
sentry-triage|P|plugin||2|52||Look up an issue in Sentry, find the change that caused it and suggest a fix.
sentry-setup|P|plugin||80|2||Add Sentry to a new project and check that events arrive.
linear-planner|P|plugin||4|39||Turn a plan into Linear issues with estimates and links between them.
`.trim().split("\n");

const words = "Check the input first. Say what is missing before you start. Keep each step small enough to verify. Prefer the tools that are already in the project. Stop and ask when two sources disagree. Never guess a name, a path or a number.".split(". ");

function documentFor(name, description, long) {
  const header = `---\nname: ${name}\ndescription: ${description}\n---\n`;
  return `${header}
# ${name}

${description}

## When to use it

- The person asks for this by name
- The task matches the description above
- **Not** for quick questions that need one line

## Steps

1. Read the files that matter. Start with \`README.md\`.
2. ${words[1]}.
3. Do the work in small steps:
   - change one thing
   - run the check
   - write down what you learned
4. Report what changed and what is left.

\`\`\`bash
# Run the checks
./scripts/check.sh --strict "$1"
\`\`\`

| Situation | What to do |
| --- | --- |
| The check fails twice | Stop and explain |
| No tests exist | Write one first |

> ${words[4]}.

See the [guide](https://example.com/guide) or the [local notes](references/notes.md).
${long ? `\n## Details\n\n${Array.from({ length: 30 }, (_, i) => `${words[i % words.length]}.`).join(" ")}\n` : ""}`;
}

export function makeSkills(total) {
  const skills = LINES.map((line, index) => makeSkill(line.split("|"), index));
  for (let i = skills.length; i < total; i += 1) {
    const base = LINES[i % 30].split("|");
    base[0] = `${base[0]}-${i}`;
    skills.push(makeSkill(base, i));
  }
  return skills;
}

function makeSkill([name, where, kind, repo, last, runs, tags, description], index) {
  const inLibrary = kind === "lib" || (kind === "off" && repo);
  const slug = inLibrary ? name : null;
  // Two copies of one name get the same files.
  const mix = [...name].reduce((sum, letter) => sum + letter.codePointAt(0), 0);
  const long = mix % 7 === 0;
  const text = kind === "broken" ? ""
    : kind === "noheader" ? `# ${name}\n\nJust some notes without a header.\n`
    : documentFor(name, description, long);
  const files = kind === "broken" ? {} : { "SKILL.md": text };
  if (kind !== "broken" && mix % 2 === 0) {
    files["scripts/check.sh"] = "#!/bin/sh\nset -eu\necho \"Checking ${1:-everything}\"\n";
    files["references/notes.md"] = `# Notes\n\n${words.join(".\n")}\n`;
  }
  if (name === "pdf-tools") Object.assign(files, { "assets/sample.pdf": null, "LICENSE.txt": "MIT\n" });
  const places = [...where].flatMap((letter) => {
    if (letter === "P") return [plugin(name)];
    if (letter === "D") return [place(`${HOME}/code/storefront/.claude/skills/${name}`, ["claude-code"], false, "project", "p1")];
    const [folder, readers] = FOLDERS[letter.toLowerCase()];
    return [place(`${HOME}/${folder}/${name}`, readers, letter !== letter.toUpperCase())];
  });
  const usageKind = places.some((item) => item.agents.some((id) => id === "claude-code" || id === "codex")) ? "exact"
    : places.some((item) => item.agents.includes("opencode")) ? "estimate" : "none";
  const problems = { broken: [{ kind: "broken_link" }], noheader: [{ kind: "missing_header" }],
    badyaml: [{ kind: "invalid_header", detail: "mapping values are not allowed in this context at line 2 column 21" }] }[kind] ?? [];
  if (name === "scratch-notes") problems.push({ kind: "missing_description" });
  const source = !inLibrary ? null : repo
    ? { kind: index % 5 === 0 ? "skills_sh" : "git", url: `https://github.com/${repo}`, reference: "main", subpath: `skills/${name}`, revision: hash(name).padEnd(40, "0") }
    : { kind: "local", url: null, reference: null, subpath: null, revision: null };
  const path = inLibrary ? `${HOME}/.skill-difference/library/${slug}`
    : places[0].is_link ? `${HOME}/dotfiles/skills/${name}` : places[0].path;
  const used = last === "-" ? null : Number(last);
  const update = ["frontend-design", "webapp-testing", "postgres-best-practices", "react-best-practices"].includes(name) && inLibrary;
  const skill = {
    id: slug ? `lib:${slug}` : `disk:${hash(path)}`,
    slug,
    name,
    description: description || null,
    path,
    locations: places,
    problems,
    managed_by: kind === "plugin" ? "plugin" : inLibrary ? "library" : "disk",
    off_id: kind === "off" ? `off-${hash(path)}` : null,
    tags: tags ? tags.split(",") : [],
    note: name === "house-style" ? "Ask Mira before changing the word list." : "",
    starred: ["commit-messages", "systematic-debugging", "pdf-tools"].includes(name) && inLibrary,
    presets: [],
    source,
    update_status: !inLibrary ? null : !repo ? "unknown" : name === "stripe-integration" ? "gone" : update ? "available" : "current",
    update_detail: name === "stripe-integration" ? "skills/stripe-integration is no longer in the repository." : null,
    usage: {
      runs: usageKind === "none" ? 0 : Number(runs),
      runs_30d: usageKind === "none" || used === null || used > 30 ? 0 : Math.ceil(Number(runs) / 4),
      last_at: usageKind === "none" || used === null ? null : ago(used + 0.02),
      quality: usageKind,
    },
    contents: files,
    versions: inLibrary && index % 3 === 0
      ? [{ id: `v${index}a`, at: ago(12), reason: "update", contents: { ...files, "SKILL.md": `${text}\nAn older line.\n` } },
         { id: `v${index}b`, at: ago(40), reason: "edit", contents: { ...files, "SKILL.md": text.replace("## Steps", "## How") } }]
      : [],
    edited: ["house-style", "webapp-testing"].includes(name) ? [places.at(-1).path] : [],
  };
  return skill;
}

function place(path, readers, isLink, origin = "global", project = null) {
  return { path, is_link: isLink, agents: readers, origin, project_id: project };
}

function plugin(name) {
  const owner = name.split("-")[0];
  return place(`${HOME}/.claude/plugins/cache/${owner}/${owner}/2.1.0/skills/${name}`, ["claude-code"], false, "plugin");
}

export const market = [
  ["find-skills", "vercel-labs/skills", 1_284_000], ["frontend-design", "anthropics/skills", 412_300],
  ["react-best-practices", "vercel-labs/agent-skills", 388_100], ["web-design-guidelines", "vercel-labs/agent-skills", 301_700],
  ["systematic-debugging", "obra/superpowers", 97_400], ["pdf", "anthropics/skills", 88_200],
  ["agent-browser", "vercel-labs/agent-browser", 81_900], ["tdd", "mattpocock/skills", 64_050],
  ["seo-audit", "coreyhaines31/marketingskills", 59_300], ["postgres-best-practices", "supabase/agent-skills", 51_020],
  ["remotion-best-practices", "remotion-dev/skills", 44_800], ["one-install", "someone/new-skill", 1],
].map(([name, source, installs]) => ({ id: `${source}/${name}`, name, source, installs, from: `${source}/${name}` }));

export const mcp = [
  { agent_id: "claude-code", file: `${HOME}/.claude.json`, error: null, servers: [
    { name: "github", on: true, transport: "http", command: null, args: [], url: "https://api.githubcopilot.com/mcp/", env: {}, headers: { Authorization: "••••" } },
    { name: "postgres", on: true, transport: "stdio", command: "npx", args: ["-y", "@example/postgres-mcp", "--read-only"], url: null, env: { DATABASE_URL: "••••" }, headers: {} },
    { name: "playwright", on: false, transport: "stdio", command: "npx", args: ["@playwright/mcp@latest"], url: null, env: {}, headers: {} },
  ] },
  { agent_id: "codex", file: `${HOME}/.codex/config.toml`, error: null, servers: [
    { name: "postgres", on: true, transport: "stdio", command: "npx", args: ["-y", "@example/postgres-mcp"], url: null, env: { DATABASE_URL: "••••" }, headers: {} },
  ] },
  { agent_id: "cursor", file: `${HOME}/.cursor/mcp.json`, error: "Expected a comma at line 14, column 3.", servers: [] },
  { agent_id: "gemini-cli", file: `${HOME}/.gemini/settings.json`, error: null, servers: [] },
];
