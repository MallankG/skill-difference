# Architecture

One Rust program, `skill-difference`. With no command it starts a server on this
computer only and opens a page in the browser. With a command it does one thing
in the terminal. Both call the same library functions.

```
page (ui/, TypeScript) ─ HTTP + key ─┐
command line (src/cli/) ─────────────┼─> library functions ─> files + SQLite
background service ──────────────────┘
```

## Rules every module follows

1. **Take `&App`.** Never read the real home folder directly. Tests use
   `App::open(tempdir)`, so they cannot touch real files.
2. **Never delete a person's files.** Use `parked::park`. Never overwrite a path
   we did not create: return `Code::Conflict` with the path in `details`.
3. **Ask before surprises.** When an action affects more agents than asked, or
   files the person edited, return `Code::NeedsConfirmation` and change nothing.
   The error's `needs` lists what to agree to, and the caller repeats the action
   with `Confirm`.
4. **Check first, then change.** Check the whole batch before touching anything.
   If a later step fails, undo the earlier ones.
5. **Take `app.write_lock()` once**, in the outermost public function that
   changes files. It is not re-entrant: a function that holds it must call
   private helpers, not other public functions that lock.
6. **Never hold `app.db()` across a call** to another function that uses it.
7. **Never run anything from a skill.** Never follow a link out of a skill.
   Treat skill text, repositories, logs and web answers as untrusted data.
8. **Private stays private.** Never store or print log text, tokens or MCP
   secrets. No analytics. The network is used only for what the person asked.
9. **Say it plainly.** Error messages are sentences a beginner understands.
10. Must work on macOS, Windows and Linux. No shell strings: pass arguments as a
    list.

## Data

Everything we own is in `~/.skill-difference/`: `library/`, `parked/`,
`versions/`, `cache/` and `data.sqlite` (tables in `src/schema.sql`).

Every skill on disk has an `id`: `lib:<slug>` when it is in the library, or
`disk:<16 hex digits>`, from the SHA-256 of its real path. Skills outside the
library stay where they are. Nothing is moved into the library until asked.

## Modules

| Module | Job |
| --- | --- |
| `app`, `error`, `files`, `parked` | Foundation. Shared by all. |
| `agents`, `scan`, `metadata` | Which agents exist and what is in their folders |
| `library` | Install, deploy, undeploy, delete, on/off, versions, edit, adopt |
| `sources`, `market`, `safety`, `updates` | Getting skills, checking them, keeping them new |
| `finder` | Finds skills for a need or a project: your own first, then skills.sh with facts from GitHub |
| `discover` | What is popular on skills.sh, also sorted by use. Trending is our own count: skills.sh gives the installs of each week, and we compare the last two weeks with the two before. Answers are kept for 12 hours in `cache/skills-sh/`, and an older one is used when skills.sh is busy |
| `secrets` | Finds passwords and keys in a skill. What it returns is always masked |
| `create` | Starts a new skill from a template |
| `catalog` | Joins a scan with the library, labels, presets, use and switched-off skills |
| `usage`, `insights` | Counting use, duplicates, unused skills, context cost |
| `organize`, `projects` | Tags, notes, stars, presets, project folders |
| `mcp`, `backup`, `service` | MCP servers, Git backup, background service |
| `settings`, `release`, `system` | Settings, the check for a newer version, opening folders and pages |
| `agent_skill` | Installs `assets/manage-skills`, which teaches agents our command line |
| `api` | Every action by name, with JSON in and out |
| `server`, `main` and `cli/` | The API over HTTP, and the command line |

## HTTP API

Every call is `POST /api/<name>` with a JSON body and the header
`X-Skill-Difference-Key`. Success returns JSON. Failure returns
`{"error": {"code", "message", "details": [], "needs": []}}` and a 4xx or 5xx
status. Unknown fields in a body are an error. A body can have at most 4 MB.
`code` is one of `not_found`, `conflict`, `needs_confirmation`, `invalid`,
`unsupported`, `network`, `git`, `io`, `database`. With `needs_confirmation`,
`needs` lists what the person must agree to: `shared` (other agents are affected),
`edited` (files they changed), `danger` (new risks in an update) or `public`
(everybody can read the backup). The first three are the fields of `Confirm`.

Status: 400 `invalid` and `unsupported`, 404 `not_found`, 409 `conflict` and
`needs_confirmation`, 502 `network` and `git`, 500 the rest. 401 is a wrong key
and 403 a wrong `Host` or `Origin`.

The server listens on 127.0.0.1 only. It refuses requests whose `Host` is not
its own address, whose `Origin` is another site, or whose key is wrong. The key
is random for each start and reaches the page in the address after `#`, which
browsers never send to a server.

Types: `Target = {agent_id, project_id?}`, `Confirm = {shared?, edited?, danger?}`,
`Source = {kind: local|archive|git|skills_sh, url, reference, subpath, revision}`,
`Mode = "link" | "copy"`. Times are RFC 3339 text. `?` marks an optional field.

### Skills

| Name | Body | Returns |
| --- | --- | --- |
| `skills.list` | `{}` | `{skills: SkillRow[], installed_agents: id[], unreadable_folders: [{path, reason}]}` |
| `skills.get` | `{id}` | `SkillRow & {document: string, file_list: [{path, bytes, executable}], versions: Version[], shared_with: {[location_path]: agent_id[]}}` |
| `skills.read_file` | `{id, path}` | `{text: string \| null, reason?: "binary" \| "too_large"}` |
| `skills.create` | `{name, description, targets?}` | `{slug}` |
| `skills.edit` | `{id, path, text, expected_hash}` | `{content_hash, kept_copies: path[]}` |
| `skills.deploy` | `{ids, targets: Target[], mode?}` | `{}` (a disk skill is adopted first) |
| `skills.undeploy` | `{ids, targets, confirm?}` | `{undo_ids: string[]}` (disk skills too) |
| `skills.delete` | `{ids, confirm?}` | `{undo_id}` |
| `skills.remove_broken_links` | `{}` | `{undo_id, count}` all of them as one step |
| `skills.switch_off` | `{id, confirm?}` | `{undo_id}` |
| `skills.switch_on` | `{id}` (the `off_id`) | `{}` |
| `skills.adopt` | `{ids}` | `{slugs}` |
| `skills.export` | `{id, folder}` | `{path}` |
| `skills.reveal` | `{id}` | `{}` opens the folder in the file manager |
| `skills.label` | `{ids, note?, starred?, add_tags?, remove_tags?}` | `{}` |
| `skills.restore_version` | `{id, version_id}` | `{kept_copies}` |
| `tags.rename` / `tags.delete` | `{tag, to}` / `{tag}` | `{}` |
| `trash.list` | `{}` | `Parked[]` |
| `trash.restore` / `trash.delete_forever` | `{id}` | `{}` (restore also takes an `off_id`) |

```ts
type SkillRow = {
  id: string; slug: string | null; name: string; description: string | null;
  path: string; content_hash: string | null;
  locations: { path: string; is_link: boolean; agents: string[];
               origin: "global" | "project" | "plugin"; project_id: string | null;
               edited: boolean }[];  // a copy we made that the person changed
  agents: string[];              // installed agents that can use it now
  files: number; bytes: number;
  problems: { kind: string; detail?: string }[];
  managed_by: "library" | "plugin" | "disk";
  off_id: string | null;         // set when switched off
  tags: string[]; note: string; starred: boolean; presets: string[];
  source: Source | null; update_status: string | null; update_detail: string | null;
  cost: { always: number; on_use: number };           // estimated tokens
  usage: { runs: number; runs_30d: number; last_at: string | null;
           quality: "exact" | "estimate" | "none" };  // none = no readable log
};
type Version = { id: string; at: string; reason: string; content_hash: string };
type Parked = { id: string; kind: string; label: string; at: string;
                items: { original: string; link_target: string | null }[] };
```

### Installing and updating

| Name | Body | Returns |
| --- | --- | --- |
| `install.preview` | `{from}` a path, archive, Git address or `owner/repo[/skill]` | `{preview_id, source, skills: [{subpath, name, description, slug, installed: bool, files, bytes, findings: Finding[]}]}` |
| `install.confirm` | `{preview_id, choices: [{subpath, name?}], targets, mode?}` | `{slugs}` |
| `install.cancel` | `{preview_id}` | `{}` |
| `market.search` | `{query}` | `MarketSkill[]` |
| `market.find` | `{need}` | `Found` |
| `market.trends` | `{}` | `{trending: Listed[], popular: Listed[], use_cases: [{id, skills: Listed[]}]}` |
| `market.use_case` | `{id}` such as `design` | `{trending: Listed[], popular: Listed[]}` |
| `updates.check` | `{ids?}` | `[{slug, status, detail}]` |
| `updates.preview` | `{id}` | `{changes: FileChange[], loses: path[], findings: Finding[]}` |
| `updates.apply` | `{ids, confirm?}` | `[{slug, status: "updated" \| "current" \| "needs_confirmation" \| "error", detail, needs?, kept_copies}]` |
| `updates.set_source` | `{id, source: Source \| null}` | `{}` |
| `agent_skill.install` | `{targets}` | `{slug}` |
| `repos.list` / `repos.dismiss` | `{}` / `{url, subpath}` | `[{url, new_skills: [{subpath, name}]}]` / `{}` |

```ts
type Finding = { level: "info" | "warning" | "danger"; title: string; file: string;
                 line: number | null; excerpt: string };
type FileChange = { path: string; kind: "added" | "removed" | "changed"; diff: string | null };
type MarketSkill = { id: string; name: string; source: string; installs: number; from: string };
type Listed = MarketSkill & { page: string; recent: number | null; is_trending: boolean; installed_id: string | null };
type Found = {
  words: string[];               // the words that were searched
  yours: { id: string; name: string; description: string | null; agents: string[];
           is_off: boolean; matched: string[] }[];
  skills: (MarketSkill & {
    page: string; matched: string[];
    is_known: boolean;             // a well-known publisher. Not a proof of safety
    installed_id: string | null;
    repo: { stars: number; archived: boolean; pushed_at: string | null } | null })[];
  error: string | null };          // skills.sh failed. `yours` is still there
```

### Insights

| Name | Body | Returns |
| --- | --- | --- |
| `usage.refresh` | `{}` | `{logs_read, agents: [{agent_id, quality, found: bool}]}` |
| `usage.forget` | `{}` | `{}` deletes all counts |
| `usage.chart` | `{days, by: "skill" \| "agent" \| "project"}` | `[{day, key, runs}]` |
| `insights.duplicates` | `{}` | `[{kind: "identical" \| "same_name", name, ids}]` |
| `insights.unused` | `{days}` | `{ids, unknown_ids, tracked_since: string \| null}` |

### Organizing

| Name | Body | Returns |
| --- | --- | --- |
| `presets.list` | `{}` | `[{id, name, description, icon, slugs}]` |
| `presets.save` | `{id?, name, description?, icon?, slugs}` | `{id}` |
| `presets.delete` / `presets.order` | `{id}` / `{ids}` | `{}` |
| `presets.add_to` | `{id, targets, mode?}` | `{}` |
| `presets.remove_from` | `{id, targets, confirm?}` | `{undo_ids}` |
| `projects.list` | `{}` | `[{id, name, path, kind: "project" \| "linked", exists, skills: ProjectSkill[]}]` |
| `projects.add` | `{path, kind?, name?}` | `{id}` |
| `projects.find` | `{folder}` | `{paths}` |
| `projects.ideas` | `{id}` | `Found & {uses: [{name, search, file}]}` |
| `projects.remove` / `projects.order` | `{id}` / `{ids}` | `{}` never touches files |
| `projects.pull` / `projects.push` | `{id, path, confirm?}` | `{}` copy to the library / from it |
| `agents.list` | `{}` | `AgentRow[]` |
| `agents.save` | `{id, enabled?, skills_dir?, project_dir?, custom_name?, icon?}` | `{}` (null resets a folder) |
| `agents.delete` / `agents.order` | `{id}` custom only / `{ids}` | `{}` |

```ts
type ProjectSkill = { name: string; path: string; agents: string[]; slug: string | null;
  status: "project_only" | "same" | "project_newer" | "library_newer" | "both_changed" };
type AgentRow = { id: string; name: string; skills_dir: string; project_dir: string | null;
  also_reads: string[]; installed: boolean; enabled: boolean; custom: boolean; icon: string | null;
  default_skills_dir: string | null; usage: "exact" | "estimate" | "none"; mcp: boolean };
```

### MCP, backup and settings

| Name | Body | Returns |
| --- | --- | --- |
| `mcp.list` | `{}` | installed agents, and others with a settings file: `[{agent_id, file, error, servers: McpServer[]}]` |
| `mcp.save` | `{agent_id, name, server: McpServer}` | `{}` |
| `mcp.remove` / `mcp.switch` | `{agent_id, name}` / `{agent_id, name, on}` | `{undo_id}` / `{}` |
| `mcp.undo` | `{undo_id}` | `{}` |
| `backup.status` | `{}` | `{connected, url, branch, device, auto, last_at, pending, error, conflicts: [{slug}], held: Skipped[]}` |
| `backup.connect` | `{url, branch?, allow_public?}` | `{}` |
| `backup.disconnect` | `{}` | `{}` |
| `backup.run` | `{}` | `{pushed: slug[], pulled: slug[], conflicts: slug[], skipped: Skipped[]}`, `Skipped = {slug, reason, secret: bool}` |
| `backup.allow` | `{slug}` | `{}` accepts the secrets that are in it now |
| `backup.resolve` | `{slug, keep: "mine" \| "theirs" \| "both"}` | `{}` |
| `backup.history` | `{}` | `[{id, at, device, message}]` |
| `backup.restore` | `{id}` | `{}` |
| `settings.get` / `settings.save` | `{}` / partial | `{theme, text_size, language, mode, library_path, proxy, check_every_hours, auto_update, auto_backup, read_logs: bool \| null, device}` |
| `service.status` / `service.set` | `{}` / `{on}` | `{supported, on}` / same |
| `activity.list` | `{limit?}` at most 100,000 | `[{at, action, detail}]` |
| `app.info` | `{}` | `{version, data_folder, platform, latest_version: string \| null}` |

Logs are read only when `read_logs` is true. Until then every `usage.quality` is
`none`, `usage.refresh` reads nothing and `insights.unused` knows nothing.

`latest_version` is set only when a check found a newer version. The check asks
GitHub at most once a day, and never when `check_every_hours` is 0.

`McpServer = {name, on, transport: "stdio" | "http", command: string | null, args: string[],
url: string | null, env: {[name]: string}, headers: {[name]: string}}`. Secret
values are returned as `"••••"`. Sending `"••••"` back keeps the stored value.

## Command line

`skill-difference help` lists the commands. With `--json`, a command prints the
answer of the API and writes errors to stderr as `{"error": {...}}`. The exit code
is 1 for an error and 2 for a command that is written wrong. Skills can be named
by id, slug or name. When a name fits several, the error lists their ids.
`--dry-run` answers have `dry_run: true` and change nothing.
