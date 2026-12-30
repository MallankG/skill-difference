// What speaks against a skill that was found on skills.sh.

import type { Candidate } from "../api.ts";

const FEW = 100;
const OLD_DAYS = 365;

export function concerns(skill: Pick<Candidate, "installs" | "repo" | "is_known">, now = Date.now()) {
  const archived = skill.repo?.archived ?? false;
  const pushed = Date.parse(skill.repo?.pushed_at ?? "");
  const isOld = !archived && now - pushed > OLD_DAYS * 86_400_000;
  return {
    archived,
    /** The year of the last change, when that is long ago. */
    oldSince: isOld ? new Date(pushed).getUTCFullYear() : null,
    few: skill.installs < FEW && !skill.is_known,
  };
}
