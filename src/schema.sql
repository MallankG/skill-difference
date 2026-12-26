CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS activity (
  id INTEGER PRIMARY KEY, at TEXT NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL);

-- Changes to built-in agents, and agents people add themselves.
CREATE TABLE IF NOT EXISTS agent_settings (
  agent_id TEXT PRIMARY KEY,
  enabled INTEGER NOT NULL DEFAULT 1,
  position INTEGER,
  skills_dir TEXT,               -- replaces the built-in folder when set
  project_dir TEXT,
  custom_name TEXT,              -- set only for agents people add
  icon TEXT);

-- Skills kept in the library folder. slug is the folder name.
CREATE TABLE IF NOT EXISTS library (
  slug TEXT PRIMARY KEY,
  content_hash TEXT NOT NULL,    -- content when last installed, updated or edited here
  source_kind TEXT NOT NULL,     -- local | archive | git | skills_sh
  source_url TEXT, source_ref TEXT, source_subpath TEXT, source_revision TEXT,
  update_status TEXT NOT NULL DEFAULT 'unknown', -- unknown | current | available | gone | error
  update_detail TEXT, checked_at TEXT,
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL);

-- Places a library skill was put. project_id is '' for an agent's global folder.
CREATE TABLE IF NOT EXISTS deployments (
  slug TEXT NOT NULL REFERENCES library (slug) ON UPDATE CASCADE ON DELETE CASCADE,
  agent_id TEXT NOT NULL,
  project_id TEXT NOT NULL DEFAULT '',
  path TEXT NOT NULL,
  mode TEXT NOT NULL,            -- link | copy
  content_hash TEXT NOT NULL,    -- content we copied, to notice later edits
  PRIMARY KEY (slug, agent_id, project_id));

-- Labels for any skill, in the library or not. skill_id is Skill::id.
CREATE TABLE IF NOT EXISTS skill_labels (
  skill_id TEXT PRIMARY KEY, note TEXT NOT NULL DEFAULT '', starred INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS skill_tags (
  skill_id TEXT NOT NULL, tag TEXT NOT NULL, PRIMARY KEY (skill_id, tag));

CREATE TABLE IF NOT EXISTS presets (
  id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE, description TEXT NOT NULL DEFAULT '',
  icon TEXT, position INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS preset_skills (
  preset_id TEXT NOT NULL REFERENCES presets (id) ON DELETE CASCADE,
  slug TEXT NOT NULL REFERENCES library (slug) ON UPDATE CASCADE ON DELETE CASCADE,
  position INTEGER NOT NULL, PRIMARY KEY (preset_id, slug));

CREATE TABLE IF NOT EXISTS projects (
  id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL UNIQUE,
  kind TEXT NOT NULL,            -- project | linked (a bare skills folder)
  position INTEGER NOT NULL);

-- Things moved out of the way: deleted (trash) or switched off (off).
CREATE TABLE IF NOT EXISTS parked (
  id TEXT PRIMARY KEY, kind TEXT NOT NULL, label TEXT NOT NULL, at TEXT NOT NULL,
  extra TEXT NOT NULL);          -- JSON the caller needs to restore its own rows

CREATE TABLE IF NOT EXISTS versions (
  id TEXT PRIMARY KEY, slug TEXT NOT NULL, at TEXT NOT NULL,
  reason TEXT NOT NULL,          -- update | edit | restore
  content_hash TEXT NOT NULL);

-- Counts only. Never store text from conversations.
CREATE TABLE IF NOT EXISTS usage_daily (
  agent_id TEXT NOT NULL, skill TEXT NOT NULL, project TEXT NOT NULL, day TEXT NOT NULL,
  runs INTEGER NOT NULL, last_at TEXT NOT NULL,
  PRIMARY KEY (agent_id, skill, project, day));
-- How far each log has been read.
CREATE TABLE IF NOT EXISTS usage_logs (
  path TEXT PRIMARY KEY, agent_id TEXT NOT NULL, read_to INTEGER NOT NULL, state TEXT NOT NULL DEFAULT '');

-- Skills already seen in repositories, to notice new ones.
CREATE TABLE IF NOT EXISTS repo_skills (
  url TEXT NOT NULL, subpath TEXT NOT NULL, name TEXT NOT NULL,
  dismissed INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (url, subpath));
