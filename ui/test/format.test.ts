import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { ago, bytes, compact, dateTime, day, list, number, setLocale, shortPath, weekOf, weeksBetween } from "../src/lib/format.ts";

afterEach(() => setLocale("en"));
const NOW = Date.parse("2026-06-15T12:00:00Z");
const before = (seconds: number) => new Date(NOW - seconds * 1000).toISOString();

test("numbers and lists", () => {
  assert.equal(number(12345), "12,345");
  assert.equal(compact(1284000), "1.3M");
  assert.equal(list(["a", "b", "c"]), "a, b, and c");
});
test("sizes", () => {
  assert.equal(bytes(0), "0 bytes");
  assert.equal(bytes(1), "1 byte");
  assert.equal(bytes(999), "999 bytes");
  assert.equal(bytes(1500), "1.5 kB");
  assert.equal(bytes(48_200), "48 kB");
  assert.equal(bytes(3e12), "3,000 GB");
});
test("how long ago", () => {
  assert.equal(ago(before(5), NOW), "now");
  assert.equal(ago(before(120), NOW), "2 minutes ago");
  assert.equal(ago(before(86400), NOW), "yesterday");
  assert.equal(ago(before(86400 * 13), NOW), "last week");
  assert.equal(ago(before(86400 * 800), NOW), "2 years ago");
  assert.equal(ago(null, NOW), "");
  assert.equal(ago("nonsense", NOW), "");
});
test("days do not move with the time zone", () => {
  assert.equal(day("2026-03-01"), "Mar 1");
  assert.equal(day("2026-03-01", true), "Mar 1, 2026");
  assert.equal(day("x"), "");
  assert.equal(dateTime(null), "");
});
test("weeks start on Monday and have no gaps", () => {
  assert.equal(weekOf("2026-06-15"), "2026-06-15");
  assert.equal(weekOf("2026-06-14"), "2026-06-08");
  assert.deepEqual(weeksBetween("2026-12-20", "2027-01-05"), ["2026-12-14", "2026-12-21", "2026-12-28", "2027-01-04"]);
  assert.equal(weeksBetween("1900-01-01", "2026-01-01").length, 520);
});
test("home folders are short", () => {
  assert.equal(shortPath("/Users/sam/.claude"), "~/.claude");
  assert.equal(shortPath("/home/sam"), "~");
  assert.equal(shortPath("C:\\Users\\Sam\\.claude"), "~\\.claude");
  assert.equal(shortPath("/opt/Users/sam/x"), "/opt/Users/sam/x");
});
test("follows the language", () => {
  setLocale("ko");
  assert.equal(ago(before(86400 * 3), NOW), "3일 전");
  setLocale("es");
  assert.equal(number(12345), "12.345");
});
