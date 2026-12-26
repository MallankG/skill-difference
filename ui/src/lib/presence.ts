// How each agent has a skill. This is what the marks in the list show.

import type { AgentRow, SkillRow } from "../api.ts";

export type Presence = "link" | "copy" | "plugin" | "differs" | "edited" | "off" | "absent";

function sameName(name: string): string {
  return name.trim().toLowerCase();
}

/** Skills by name, to notice that an agent has another version of one. */
export function indexByName(skills: readonly SkillRow[]): Map<string, SkillRow[]> {
  const index = new Map<string, SkillRow[]>();
  for (const skill of skills) {
    const key = sameName(skill.name);
    const found = index.get(key);
    if (found) found.push(skill);
    else index.set(key, [skill]);
  }
  return index;
}

export function presenceOf(skill: SkillRow, agent: string, byName: Map<string, SkillRow[]>): Presence {
  const places = skill.locations.filter((place) => place.agents.includes(agent));
  if (skill.off_id !== null) return places.length > 0 ? "off" : "absent";
  if (skill.agents.includes(agent) || places.length > 0) {
    if (places.some((place) => place.origin === "plugin")) return "plugin";
    if (places.some((place) => place.edited)) return "edited";
    return places.some((place) => place.is_link) ? "link" : "copy";
  }
  const other = byName
    .get(sameName(skill.name))
    ?.some((twin) =>
      twin.id !== skill.id &&
      twin.off_id === null &&
      twin.agents.includes(agent) &&
      twin.content_hash !== skill.content_hash);
  return other ? "differs" : "absent";
}

/** Two letters for each agent, all different: Claude Code → CC, Codex → Co. */
export function agentCodes(agents: readonly Pick<AgentRow, "id" | "name" | "icon">[]): Map<string, string> {
  const codes = new Map<string, string>();
  const used = new Set<string>();
  for (const agent of agents) {
    const code = candidates(agent).find((candidate) => !used.has(candidate.toLowerCase())) ?? "··";
    used.add(code.toLowerCase());
    codes.set(agent.id, code);
  }
  return codes;
}

function candidates(agent: Pick<AgentRow, "name" | "icon">): string[] {
  const found: string[] = [];
  const icon = [...(agent.icon ?? "").trim()];
  if (icon.length > 0 && icon.length <= 2) found.push(icon.join(""));
  const words = agent.name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  const [first, second] = words;
  if (first && second) found.push((first[0]! + second[0]!).toUpperCase());
  const letters = [...words.join("")];
  const head = (letters[0] ?? "?").toUpperCase();
  for (const letter of letters.slice(1)) found.push(head + letter.toLowerCase());
  for (let digit = 2; digit <= 99; digit += 1) found.push(`${head}${digit}`.slice(0, 3));
  return found;
}
