import assert from "node:assert/strict";
import { test } from "node:test";
import type { SkillRow } from "../src/api.ts";
import { countBy, filterSkills, FROM_HERE, FROM_PLUGIN, NO_FILTERS, rangeIds, sourceKey, toItems, type Filters } from "../src/lib/filter.ts";
import { skill } from "./skills.ts";

const git = (url: string) => ({ kind: "git", url, reference: null, subpath: null, revision: null }) as SkillRow["source"];
const usage = (runs: number, last_at: string | null, quality = "exact") => ({ runs, runs_30d: 0, last_at, quality }) as SkillRow["usage"];
const SKILLS = [
  skill("pdf", { tags: ["documents"], description: "Read PDF files", source: git("https://github.com/anthropics/skills"), usage: usage(5, "2026-01-05T00:00:00Z"), bytes: 100, agents: ["codex"] }),
  skill("review-10", { usage: usage(50, "2026-01-01T00:00:00Z"), bytes: 5, cost: { always: 9, on_use: 1 } }),
  skill("review-9", { starred: true, usage: usage(0, null, "none") }),
  skill("Café", { note: "reads pdf menus", problems: [{ kind: "missing_name" }] as SkillRow["problems"], update_status: "available" }),
  skill("old", { off_id: "x", tags: ["documents"], locations: [{ path: "/a", is_link: true, agents: ["claude-code"], origin: "global", project_id: null }] as SkillRow["locations"], managed_by: "disk" }),
  skill("sentry", { managed_by: "plugin", source: git("https://github.com/a/b") }),
];
const names = (change: Partial<Filters>, unused = new Set<string>()) =>
  filterSkills(SKILLS, { ...NO_FILTERS, ...change }, unused).map((item) => item.name);

test("sorts names as people do: 9 before 10, no matter the case", () => {
  assert.deepEqual(names({}), ["Café", "old", "pdf", "review-9", "review-10", "sentry"]);
});
test("search ignores accents and case, needs every word, and puts names first", () => {
  assert.deepEqual(names({ search: "CAFE" }), ["Café"]);
  assert.deepEqual(names({ search: "pdf" }), ["pdf", "Café"]);
  assert.deepEqual(names({ search: "pdf menus" }), ["Café"]);
  assert.deepEqual(names({ search: "  " }).length, SKILLS.length);
  assert.deepEqual(names({ search: "nothing" }), []);
  assert.deepEqual(names({ search: "(.*" }), []);
});
test("each status", () => {
  assert.deepEqual(names({ status: "problems" }), ["Café"]);
  assert.deepEqual(names({ status: "update" }), ["Café"]);
  assert.deepEqual(names({ status: "off" }), ["old"]);
  assert.deepEqual(names({ status: "starred" }), ["review-9"]);
  assert.deepEqual(names({ status: "untagged" }), ["Café", "review-9", "review-10", "sentry"]);
  assert.deepEqual(names({ status: "unused" }, new Set(["lib:pdf"])), ["pdf"]);
});
test("broken links are only in their own list", () => {
  const list = [...SKILLS, skill("gone", { problems: [{ kind: "broken_link" }] as SkillRow["problems"] })];
  const of = (status: Filters["status"]) => filterSkills(list, { ...NO_FILTERS, status }, new Set(["lib:gone"])).map((item) => item.name);
  assert.deepEqual(of("broken"), ["gone"]);
  for (const status of ["all", "problems", "untagged", "unused"] as const) assert.ok(!of(status).includes("gone"), status);
});
test("filters combine", () => {
  assert.deepEqual(names({ tag: "documents" }), ["old", "pdf"]);
  assert.deepEqual(names({ tag: "documents", agent: "codex" }), ["pdf"]);
  assert.deepEqual(names({ agent: "claude-code" }), ["old"]);
  assert.deepEqual(names({ managed: "plugin" }), ["sentry"]);
  assert.deepEqual(names({ source: "anthropics/skills" }), ["pdf"]);
  assert.deepEqual(names({ source: FROM_PLUGIN }), ["sentry"]);
});
test("other orders, with unknown use last", () => {
  assert.deepEqual(names({ sort: "runs" }).slice(0, 2), ["review-10", "pdf"]);
  assert.equal(names({ sort: "runs" }).at(-1), "review-9");
  assert.deepEqual(names({ sort: "last_used" }).slice(0, 2), ["pdf", "review-10"]);
  assert.equal(names({ sort: "last_used" }).at(-1), "review-9");
  assert.equal(names({ sort: "size" })[0], "pdf");
  assert.equal(names({ sort: "cost" })[0], "review-10");
});
test("names a source shortly", () => {
  for (const [url, key] of [
    ["https://github.com/a/b.git", "a/b"], ["git@github.com:a/b.git", "a/b"], ["https://www.github.com/a/b/", "a/b"], ["https://gitlab.com/a/b", "gitlab.com/a/b"],
  ]) assert.equal(sourceKey(git(url!)), key);
  assert.equal(sourceKey(null), "");
});
test("groups by source, with your own and plugins last", () => {
  const groups = toItems(SKILLS, true).flatMap((item) => (item.kind === "group" ? [[item.key, item.count]] : []));
  assert.deepEqual(groups, [["anthropics/skills", 1], [FROM_HERE, 4], [FROM_PLUGIN, 1]]);
  assert.equal(toItems(SKILLS, false).length, SKILLS.length);
});
test("selects a range in both directions", () => {
  const ids = ["a", "b", "c", "d"];
  assert.deepEqual(rangeIds(ids, "b", "d"), ["b", "c", "d"]);
  assert.deepEqual(rangeIds(ids, "d", "b"), ["b", "c", "d"]);
  assert.deepEqual(rangeIds(ids, "gone", "b"), ["b"]);
  assert.deepEqual(rangeIds(ids, "a", "gone"), []);
});
test("counts", () => {
  assert.deepEqual([...countBy(SKILLS, (item) => item.tags)], [["documents", 2]]);
});
test("2,000 skills filter quickly", () => {
  const many = Array.from({ length: 2000 }, (_, i) => skill(`skill-${i}`, { description: "words ".repeat(40) }));
  const start = performance.now();
  filterSkills(many, { ...NO_FILTERS, search: "skill words" }, new Set());
  assert.ok(performance.now() - start < 400);
});
