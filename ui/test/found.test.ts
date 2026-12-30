import assert from "node:assert/strict";
import { test } from "node:test";
import { csv } from "../src/lib/csv.ts";
import { concerns } from "../src/lib/found.ts";

const NOW = Date.parse("2026-06-01T00:00:00Z");
const repo = (pushed_at: string | null, archived = false) => ({ stars: 1, archived, pushed_at });

test("what speaks against a found skill", () => {
  assert.deepEqual(concerns({ installs: 5, is_known: false, repo: repo("2024-03-01T00:00:00Z") }, NOW), { archived: false, oldSince: 2024, few: true });
  assert.deepEqual(concerns({ installs: 5, is_known: true, repo: repo("2026-05-01T00:00:00Z") }, NOW), { archived: false, oldSince: null, few: false });
  assert.deepEqual(concerns({ installs: 5000, is_known: false, repo: repo("2020-01-01T00:00:00Z", true) }, NOW), { archived: true, oldSince: null, few: false });
  assert.deepEqual(concerns({ installs: 5000, is_known: false, repo: null }, NOW), { archived: false, oldSince: null, few: false });
});
test("csv: quotes, new lines, and no formulas", () => {
  assert.equal(csv([["a", 'say "hi", you'], ["=1+1", "two\nlines"]]), 'a,"say ""hi"", you"\r\n\'=1+1,"two\nlines"\r\n');
});
