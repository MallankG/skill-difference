// Search, filters, sorting and grouping of the skill list.

import type { SkillRow, Source } from "../api.ts";

export type Status = "all" | "broken" | "problems" | "unused" | "update" | "off" | "untagged" | "starred";
export type SortKey = "name" | "last_used" | "runs" | "size" | "cost";
export type Filters = {
  search: string;
  status: Status;
  agent: string;
  tag: string;
  source: string;
  managed: string;
  sort: SortKey;
  group: boolean;
};

export const NO_FILTERS: Filters = {
  search: "",
  status: "all",
  agent: "",
  tag: "",
  source: "",
  managed: "",
  sort: "name",
  group: false,
};

/** One short name for where a skill came from. "" means this computer. */
export function sourceKey(source: Source | null): string {
  if (!source?.url || source.kind === "local" || source.kind === "archive") return "";
  return source.url
    .replace(/^[a-z+]+:\/\//i, "")
    .replace(/^[^@/]+@/, "")
    .replace(/^(?:www\.)?github\.com[/:]/i, "")
    .replace(/\.git\/?$/, "")
    .replace(/\/$/, "");
}

export function hasUpdate(skill: SkillRow): boolean {
  return skill.update_status === "available";
}

/** A link to a folder that is gone. Nobody can use it, so it has a list of its own. */
export function isBroken(skill: SkillRow): boolean {
  return skill.problems.some((problem) => problem.kind === "broken_link");
}

export function matchesStatus(skill: SkillRow, status: Status, unused: ReadonlySet<string>): boolean {
  if (isBroken(skill)) return status === "broken";
  switch (status) {
    case "all":
      return true;
    case "broken":
      return false;
    case "problems":
      return skill.problems.length > 0;
    case "unused":
      return unused.has(skill.id);
    case "update":
      return hasUpdate(skill);
    case "off":
      return skill.off_id !== null;
    case "untagged":
      return skill.tags.length === 0;
    case "starred":
      return skill.starred;
  }
}

function fold(text: string): string {
  return text.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
}

/** Lower is better. Null means no match. Every word must appear somewhere. */
function searchRank(skill: SkillRow, words: string[]): number | null {
  const name = fold(skill.name);
  const rest = fold([skill.description ?? "", skill.tags.join(" "), skill.note, skill.slug ?? ""].join("\n"));
  let rank = 0;
  for (const word of words) {
    if (name === word) rank += 0;
    else if (name.startsWith(word)) rank += 1;
    else if (name.includes(word)) rank += 2;
    else if (rest.includes(word)) rank += 4;
    else return null;
  }
  return rank;
}

export function compareSkills(sort: SortKey): (a: SkillRow, b: SkillRow) => number {
  const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
  const byName = (a: SkillRow, b: SkillRow) =>
    collator.compare(a.name, b.name) || (a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  // Skills without a readable log go last: they are unknown, not zero.
  const known = (skill: SkillRow) => (skill.usage.quality === "none" ? 1 : 0);
  switch (sort) {
    case "name":
      return byName;
    case "last_used":
      return (a, b) =>
        known(a) - known(b) ||
        (Date.parse(b.usage.last_at ?? "") || 0) - (Date.parse(a.usage.last_at ?? "") || 0) ||
        byName(a, b);
    case "runs":
      return (a, b) => known(a) - known(b) || b.usage.runs - a.usage.runs || byName(a, b);
    case "size":
      return (a, b) => b.bytes - a.bytes || byName(a, b);
    case "cost":
      return (a, b) => b.cost.always - a.cost.always || b.cost.on_use - a.cost.on_use || byName(a, b);
  }
}

export function filterSkills(
  skills: readonly SkillRow[],
  filters: Filters,
  unused: ReadonlySet<string>,
): SkillRow[] {
  const words = fold(filters.search).split(/\s+/).filter(Boolean);
  const ranks = new Map<string, number>();
  const found = skills.filter((skill) => {
    if (!matchesStatus(skill, filters.status, unused)) return false;
    if (filters.agent && !hasAgent(skill, filters.agent)) return false;
    if (filters.tag && !skill.tags.includes(filters.tag)) return false;
    if (filters.managed && skill.managed_by !== filters.managed) return false;
    if (filters.source && groupKey(skill) !== filters.source) return false;
    if (words.length > 0) {
      const rank = searchRank(skill, words);
      if (rank === null) return false;
      ranks.set(skill.id, rank);
    }
    return true;
  });
  const compare = compareSkills(filters.sort);
  // While searching by name order, the best match comes first.
  const useRank = words.length > 0 && filters.sort === "name";
  return found.sort((a, b) =>
    (useRank ? (ranks.get(a.id) ?? 0) - (ranks.get(b.id) ?? 0) : 0) || compare(a, b));
}

/** Also true for a switched-off skill that this agent would see. */
function hasAgent(skill: SkillRow, agent: string): boolean {
  return skill.agents.includes(agent) || skill.locations.some((place) => place.agents.includes(agent));
}

export const FROM_HERE = "@here";
export const FROM_PLUGIN = "@plugin";

export function groupKey(skill: SkillRow): string {
  if (skill.managed_by === "plugin") return FROM_PLUGIN;
  return sourceKey(skill.source) || FROM_HERE;
}

export type ListItem = { kind: "group"; key: string; count: number } | { kind: "skill"; skill: SkillRow };

export function toItems(skills: SkillRow[], group: boolean): ListItem[] {
  if (!group) return skills.map((skill) => ({ kind: "skill", skill }));
  const groups = new Map<string, SkillRow[]>();
  for (const skill of skills) {
    const key = groupKey(skill);
    const members = groups.get(key);
    if (members) members.push(skill);
    else groups.set(key, [skill]);
  }
  const rank = (key: string) => (key === FROM_HERE ? 1 : key === FROM_PLUGIN ? 2 : 0);
  return [...groups]
    .sort(([a], [b]) => rank(a) - rank(b) || a.localeCompare(b))
    .flatMap(([key, members]) => [
      { kind: "group", key, count: members.length } as ListItem,
      ...members.map((skill): ListItem => ({ kind: "skill", skill })),
    ]);
}

export function countBy<T>(items: readonly T[], keys: (item: T) => string[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const item of items) for (const key of keys(item)) counts.set(key, (counts.get(key) ?? 0) + 1);
  return counts;
}

/** Selects everything between two ids, in list order. */
export function rangeIds(ids: readonly string[], from: string, to: string): string[] {
  const a = ids.indexOf(from);
  const b = ids.indexOf(to);
  if (a < 0 || b < 0) return b < 0 ? [] : [to];
  return ids.slice(Math.min(a, b), Math.max(a, b) + 1);
}
