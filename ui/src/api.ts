// The HTTP API, exactly as docs/ARCHITECTURE.md describes it.

export type Target = { agent_id: string; project_id?: string };
/** Things a change can need permission for. "public" is only about backups. */
export type Need = "shared" | "edited" | "danger" | "public";
export type Confirm = { shared?: boolean; edited?: boolean; danger?: boolean };
export type Mode = "link" | "copy";
export type Source = {
  kind: "local" | "archive" | "git" | "skills_sh";
  url: string | null;
  reference: string | null;
  subpath: string | null;
  revision: string | null;
};
export type Problem = { kind: string; detail?: string };
export type Location = {
  path: string;
  is_link: boolean;
  agents: string[];
  origin: "global" | "project" | "plugin";
  project_id: string | null;
  /** A copy we made that the person changed. */
  edited: boolean;
};
export type Quality = "exact" | "estimate" | "none";
export type SkillRow = {
  id: string;
  slug: string | null;
  name: string;
  description: string | null;
  path: string;
  content_hash: string | null;
  locations: Location[];
  agents: string[];
  files: number;
  bytes: number;
  problems: Problem[];
  managed_by: "library" | "plugin" | "disk";
  off_id: string | null;
  tags: string[];
  note: string;
  starred: boolean;
  presets: string[];
  source: Source | null;
  update_status: string | null;
  update_detail: string | null;
  cost: { always: number; on_use: number };
  usage: { runs: number; runs_30d: number; last_at: string | null; quality: Quality };
};
export type Version = { id: string; at: string; reason: string; content_hash: string };
export type SkillFile = { path: string; bytes: number; executable: boolean };
export type SkillDetail = SkillRow & {
  document: string;
  file_list: SkillFile[];
  versions: Version[];
  shared_with: Record<string, string[]>;
};
export type Parked = {
  id: string;
  kind: string;
  label: string;
  at: string;
  items: { original: string; link_target: string | null }[];
};
export type Finding = {
  level: "info" | "warning" | "danger";
  title: string;
  file: string;
  line: number | null;
  excerpt: string;
};
export type FileChange = { path: string; kind: "added" | "removed" | "changed"; diff: string | null };
export type MarketSkill = { id: string; name: string; source: string; installs: number; from: string };
export type Yours = {
  id: string;
  name: string;
  description: string | null;
  agents: string[];
  is_off: boolean;
  matched: string[];
};
export type Candidate = MarketSkill & {
  page: string;
  matched: string[];
  is_known: boolean;
  installed_id: string | null;
  repo: { stars: number; archived: boolean; pushed_at: string | null } | null;
};
export type Found = { words: string[]; yours: Yours[]; skills: Candidate[]; error: string | null };
export type Ideas = Found & { uses: { name: string; search: string; file: string }[] };
export type Listed = MarketSkill & { page: string; is_trending: boolean; installed_id: string | null };
export type UseCase =
  | "development" | "design" | "marketing" | "writing" | "office" | "data"
  | "testing" | "cloud" | "security" | "media" | "business";
export type Trends = { trending: Listed[]; popular: Listed[]; use_cases: { id: UseCase; skills: Listed[] }[] };
export type PreviewSkill = {
  subpath: string;
  name: string;
  description: string | null;
  slug: string;
  installed: boolean;
  files: number;
  bytes: number;
  findings: Finding[];
};
export type Preview = { preview_id: string; source: Source; skills: PreviewSkill[] };
export type UpdateResult = {
  slug: string;
  status: "updated" | "current" | "needs_confirmation" | "error";
  detail: string | null;
  needs?: Need[];
  kept_copies: string[];
};
export type Preset = { id: string; name: string; description: string; icon: string | null; slugs: string[] };
export type ProjectSkill = {
  name: string;
  path: string;
  agents: string[];
  slug: string | null;
  status: "project_only" | "same" | "project_newer" | "library_newer" | "both_changed";
};
export type Project = {
  id: string;
  name: string;
  path: string;
  kind: "project" | "linked";
  exists: boolean;
  skills: ProjectSkill[];
};
export type AgentRow = {
  id: string;
  name: string;
  skills_dir: string;
  project_dir: string | null;
  also_reads: string[];
  installed: boolean;
  enabled: boolean;
  custom: boolean;
  icon: string | null;
  default_skills_dir: string | null;
  usage: Quality;
  mcp: boolean;
};
export type McpServer = {
  name: string;
  on: boolean;
  transport: "stdio" | "http";
  command: string | null;
  args: string[];
  url: string | null;
  env: Record<string, string>;
  headers: Record<string, string>;
};
export type McpAgent = { agent_id: string; file: string; error: string | null; servers: McpServer[] };
export type BackupStatus = {
  connected: boolean;
  url: string | null;
  branch: string | null;
  device: string | null;
  auto: boolean;
  last_at: string | null;
  pending: number | boolean | null;
  error: string | null;
  conflicts: { slug: string }[];
  held: Skipped[];
};
export type Skipped = { slug: string; reason: string; secret: boolean };
export type Settings = {
  theme: string;
  text_size: string | number;
  language: string;
  mode: Mode;
  library_path: string;
  proxy: string | null;
  check_every_hours: number;
  auto_update: boolean;
  auto_backup: boolean;
  /** `null` until the person answers. */
  read_logs: boolean | null;
  device: string;
};
export type Info = { version: string; data_folder: string; platform: string; latest_version: string | null };
export type Service = { supported: boolean; on: boolean };
export type DuplicateGroup = { kind: "identical" | "same_name"; name: string; ids: string[] };
export type Unused = { ids: string[]; unknown_ids: string[]; tracked_since: string | null };
export type ChartRow = { day: string; key: string; runs: number };
export type LogReport = { logs_read: number; agents: { agent_id: string; quality: Quality; found: boolean }[] };

type Empty = Record<string, never>;

/** Name: [body, answer]. */
export type Api = {
  "skills.list": [Empty, {
    skills: SkillRow[];
    installed_agents: string[];
    unreadable_folders: { path: string; reason: string }[];
  }];
  "skills.get": [{ id: string }, SkillDetail];
  "skills.read_file": [{ id: string; path: string }, { text: string | null; reason?: "binary" | "too_large" }];
  "skills.create": [{ name: string; description: string; targets?: Target[] }, { slug: string }];
  "skills.edit": [
    { id: string; path: string; text: string; expected_hash: string | null },
    { content_hash: string; kept_copies: string[] },
  ];
  "skills.deploy": [{ ids: string[]; targets: Target[]; mode?: Mode }, Empty];
  "skills.undeploy": [{ ids: string[]; targets: Target[]; confirm?: Confirm }, { undo_ids: string[] }];
  "skills.delete": [{ ids: string[]; confirm?: Confirm }, { undo_id: string }];
  "skills.remove_broken_links": [Empty, { undo_id: string; count: number }];
  "skills.switch_off": [{ id: string; confirm?: Confirm }, { undo_id: string }];
  "skills.switch_on": [{ id: string }, Empty];
  "skills.adopt": [{ ids: string[] }, { slugs: string[] }];
  "skills.export": [{ id: string; folder: string }, { path: string }];
  "skills.reveal": [{ id: string }, Empty];
  "skills.label": [
    { ids: string[]; note?: string; starred?: boolean; add_tags?: string[]; remove_tags?: string[] },
    Empty,
  ];
  "skills.restore_version": [{ id: string; version_id: string }, { kept_copies: string[] }];
  "tags.rename": [{ tag: string; to: string }, Empty];
  "tags.delete": [{ tag: string }, Empty];
  "trash.list": [Empty, Parked[]];
  "trash.restore": [{ id: string }, Empty];
  "trash.delete_forever": [{ id: string }, Empty];
  "install.preview": [{ from: string }, Preview];
  "install.confirm": [
    { preview_id: string; choices: { subpath: string; name?: string }[]; targets: Target[]; mode?: Mode },
    { slugs: string[] },
  ];
  "install.cancel": [{ preview_id: string }, Empty];
  "market.search": [{ query: string }, MarketSkill[]];
  "market.find": [{ need: string }, Found];
  "market.trends": [Empty, Trends];
  "market.use_case": [{ id: string }, Omit<Trends, "use_cases">];
  "market.board": [{ board: "hot" | "trending" | "all" }, MarketSkill[]];
  "updates.check": [{ ids?: string[] }, { slug: string; status: string; detail: string | null }[]];
  "updates.preview": [{ id: string }, { changes: FileChange[]; loses: string[]; findings: Finding[] }];
  "updates.apply": [{ ids: string[]; confirm?: Confirm }, UpdateResult[]];
  "updates.set_source": [{ id: string; source: Source | null }, Empty];
  "repos.list": [Empty, { url: string; new_skills: { subpath: string; name: string }[] }[]];
  "repos.dismiss": [{ url: string; subpath: string }, Empty];
  "agent_skill.install": [{ targets: Target[] }, { slug: string }];
  "usage.refresh": [Empty, LogReport];
  "usage.forget": [Empty, Empty];
  "usage.chart": [{ days: number; by: "skill" | "agent" | "project" }, ChartRow[]];
  "insights.duplicates": [Empty, DuplicateGroup[]];
  "insights.unused": [{ days: number }, Unused];
  "presets.list": [Empty, Preset[]];
  "presets.save": [
    { id?: string; name: string; description?: string; icon?: string | null; slugs: string[] },
    { id: string },
  ];
  "presets.delete": [{ id: string }, Empty];
  "presets.order": [{ ids: string[] }, Empty];
  "presets.add_to": [{ id: string; targets: Target[]; mode?: Mode }, Empty];
  "presets.remove_from": [{ id: string; targets: Target[]; confirm?: Confirm }, { undo_ids: string[] }];
  "projects.list": [Empty, Project[]];
  "projects.add": [{ path: string; kind?: "project" | "linked"; name?: string }, { id: string }];
  "projects.find": [{ folder: string }, { paths: string[] }];
  "projects.ideas": [{ id: string }, Ideas];
  "projects.remove": [{ id: string }, Empty];
  "projects.order": [{ ids: string[] }, Empty];
  "projects.pull": [{ id: string; path: string; confirm?: Confirm }, Empty];
  "projects.push": [{ id: string; path: string; confirm?: Confirm }, Empty];
  "agents.list": [Empty, AgentRow[]];
  "agents.save": [
    {
      id: string;
      enabled?: boolean;
      skills_dir?: string | null;
      project_dir?: string | null;
      custom_name?: string | null;
      icon?: string | null;
    },
    Empty,
  ];
  "agents.delete": [{ id: string }, Empty];
  "agents.order": [{ ids: string[] }, Empty];
  "mcp.list": [Empty, McpAgent[]];
  "mcp.save": [{ agent_id: string; name: string; server: McpServer }, Empty];
  "mcp.remove": [{ agent_id: string; name: string }, { undo_id: string }];
  "mcp.undo": [{ undo_id: string }, Empty];
  "mcp.switch": [{ agent_id: string; name: string; on: boolean }, Empty];
  "backup.status": [Empty, BackupStatus];
  "backup.connect": [{ url: string; branch?: string; allow_public?: boolean }, Empty];
  "backup.disconnect": [Empty, Empty];
  "backup.run": [
    Empty,
    { pushed: string[]; pulled: string[]; conflicts: string[]; skipped: Skipped[] },
  ];
  "backup.allow": [{ slug: string }, Empty];
  "backup.resolve": [{ slug: string; keep: "mine" | "theirs" | "both" }, Empty];
  "backup.history": [Empty, { id: string; at: string; device: string; message: string }[]];
  "backup.restore": [{ id: string }, Empty];
  "settings.get": [Empty, Settings];
  "settings.save": [Partial<Settings>, Settings];
  "service.status": [Empty, Service];
  "service.set": [{ on: boolean }, Service];
  "activity.list": [{ limit?: number }, { at: string; action: string; detail: string }[]];
  "app.info": [Empty, Info];
};

export class ApiError extends Error {
  code: string;
  details: string[];
  needs: Need[];
  constructor(code: string, message: string, details: string[] = [], needs: Need[] = []) {
    super(message);
    this.code = code;
    this.details = details;
    this.needs = needs;
  }
}

const KEY_NAME = "skill-difference-key";

/** Takes the key out of the address so it is not left in the history. */
function readKey(): string {
  const found = /[#&]key=([^&]+)/.exec(location.hash);
  if (found?.[1]) {
    const key = decodeURIComponent(found[1]);
    sessionStorage.setItem(KEY_NAME, key);
    history.replaceState(null, "", location.pathname + location.search + "#/skills");
    return key;
  }
  return sessionStorage.getItem(KEY_NAME) ?? "";
}

let key = "";
export type Connection = "ok" | "locked" | "stopped";
let onConnection: (state: Connection) => void = () => {};

export function connect(listener: (state: Connection) => void) {
  key = readKey();
  onConnection = listener;
}

/** Used when the terminal opens a new address in a tab that is already open. */
export function takeNewKey(): boolean {
  if (!/[#&]key=/.test(location.hash)) return false;
  key = readKey();
  return true;
}

export async function call<K extends keyof Api>(name: K, body: Api[K][0]): Promise<Api[K][1]> {
  let response: Response;
  try {
    response = await fetch(`/api/${name}`, {
      method: "POST",
      headers: { "Content-Type": "application/json", "X-Skill-Difference-Key": key },
      body: JSON.stringify(body),
    });
  } catch {
    onConnection("stopped");
    throw new ApiError("stopped", "Skill Difference has stopped.");
  }
  if (response.status === 401) {
    onConnection("locked");
    throw new ApiError("locked", "Open Skill Difference again from the terminal.");
  }
  const answer: unknown = await response.json().catch(() => null);
  onConnection("ok");
  if (response.ok) return (answer ?? {}) as Api[K][1];
  const error = (answer as { error?: { code?: string; message?: string; details?: string[]; needs?: Need[] } } | null)?.error;
  throw new ApiError(error?.code ?? "io", error?.message ?? `HTTP ${response.status}`, error?.details ?? [], error?.needs ?? []);
}

/** Before the person agreed to anything, leave the field out. */
export function confirmField(confirm: Confirm): { confirm?: Confirm } {
  return confirm.shared || confirm.edited || confirm.danger ? { confirm } : {};
}
