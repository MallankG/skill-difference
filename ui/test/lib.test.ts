import assert from "node:assert/strict";
import { test } from "node:test";
import type { SkillRow } from "../src/api.ts";
import { detect } from "../src/lib/detect.ts";
import { diffLines, foldSame, parseUnified } from "../src/lib/diff.ts";
import { fromLines, niceMax } from "../src/lib/parse.ts";
import { agentCodes, indexByName, presenceOf } from "../src/lib/presence.ts";
import { fromBrowser } from "../src/text/index.ts";
import { skill } from "./skills.ts";

const place = (agent: string, change = {}) => ({ path: "/x", is_link: false, agents: [agent], origin: "global", project_id: null, ...change });
const at = (...locations: unknown[]) => ({ locations: locations as SkillRow["locations"], agents: (locations as { agents: string[] }[]).flatMap((item) => item.agents) });

test("each mark", () => {
  const mine = skill("a", at(place("one", { is_link: true }), place("two"), place("three", { origin: "plugin" })));
  const twin = skill("A", { id: "disk:1", content_hash: "other", ...at(place("four")) });
  const index = indexByName([mine, twin]);
  const marks = ["one", "two", "three", "four", "five"].map((agent) => presenceOf(mine, agent, index));
  assert.deepEqual(marks, ["link", "copy", "plugin", "differs", "absent"]);
  const edited = skill("a", at(place("one", { edited: true })));
  assert.equal(presenceOf(edited, "one", index), "edited");
  assert.equal(presenceOf({ ...mine, off_id: "x", agents: [] }, "one", index), "off");
  const equal = { ...twin, content_hash: mine.content_hash };
  assert.equal(presenceOf(mine, "four", indexByName([mine, equal])), "absent");
});
test("agent codes are short and all different", () => {
  const names = ["Claude Code", "Codex", "Copilot", "Cody", "Cline", "Continue", "Crush", "Command Code", "通义灵码", "A", "A"];
  const codes = [...agentCodes(names.map((name, i) => ({ id: `${name}${i}`, name, icon: null }))).values()];
  assert.equal(codes[0], "CC");
  assert.equal(codes[1], "Co");
  assert.equal(new Set(codes.map((code) => code.toLowerCase())).size, names.length);
  assert.ok(codes.every((code) => [...code].length <= 3));
});
test("knows what was typed", () => {
  const cases: Record<string, string> = {
    "": "empty", "~/skills": "path", "./a": "path", "C:\\skills": "path", "/tmp/a.zip": "archive", "a.skill": "archive", "anthropics/skills": "git",
    "anthropics/skills@pdf": "git", "https://github.com/a/b": "git", "git@github.com:a/b.git": "git", "github.com/a/b": "git", pdf: "search", "react best practices": "search",
  };
  for (const [text, kind] of Object.entries(cases)) assert.equal(detect(text), kind, text);
});
test("finds changed lines and folds the rest", () => {
  const lines = diffLines("a\nb\nc", "a\nx\nc")!;
  assert.deepEqual(lines.map((line) => line.kind), ["same", "remove", "add", "same"]);
  assert.ok(diffLines("a\r\nb", "a\nb")!.every((line) => line.kind === "same"));
  const long = Array.from({ length: 50 }, (_, i) => `line ${i}`);
  const folded = foldSame(diffLines(long.join("\n"), [...long, "more"].join("\n"))!);
  assert.deepEqual(folded[0], { kind: "gap", text: "47" });
  const many = (letter: string) => Array.from({ length: 4000 }, (_, i) => letter + i).join("\n");
  assert.equal(diffLines(many("a"), many("b")), null);
});
test("reads a unified diff", () => {
  const lines = parseUnified("--- a\n+++ b\n@@ -3,2 +3,2 @@\n same\n-old\n+new\n--- not a header\n\\ No newline at end of file\n");
  assert.deepEqual(lines.map((line) => [line.kind, line.text, line.left, line.right]), [
    ["same", "same", 3, 3], ["remove", "old", 4, undefined], ["add", "new", undefined, 4], ["remove", "-- not a header", 5, undefined],
  ]);
});
test("reads settings lines", () => {
  assert.deepEqual(fromLines("A=1\n\n B = x=y ", "="), { A: "1", B: "x=y" });
  assert.equal(fromLines("no mark", "="), null);
  assert.equal(fromLines("=x", "="), null);
});
test("chart tops are round and even", () => {
  assert.deepEqual([1, 3, 7, 14, 195, 201].map(niceMax), [2, 4, 8, 20, 200, 400]);
});
test("picks a language", () => {
  assert.equal(fromBrowser(["fr", "es-MX"]), "es");
  assert.equal(fromBrowser(["zh-Hant-HK"]), "zh-TW");
  assert.equal(fromBrowser(["zh-CN"]), "zh");
  assert.equal(fromBrowser(["fr"]), "en");
  assert.equal(fromBrowser([]), "en");
});
