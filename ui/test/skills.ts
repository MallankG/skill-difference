// Makes a skill for a test, with only the parts that matter written out.
import type { SkillRow } from "../src/api.ts";

export function skill(name: string, change: Partial<SkillRow> = {}): SkillRow {
  return {
    id: `lib:${name}`, slug: name, name, description: null, path: `/library/${name}`, locations: [], problems: [], managed_by: "library",
    off_id: null, tags: [], note: "", starred: false, presets: [], source: null, update_status: null, update_detail: null, agents: [],
    content_hash: name, files: 1, bytes: 10, cost: { always: 1, on_use: 1 }, usage: { runs: 0, runs_30d: 0, last_at: null, quality: "exact" }, ...change,
  } as SkillRow;
}
