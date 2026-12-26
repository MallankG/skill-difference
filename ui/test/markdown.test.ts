import assert from "node:assert/strict";
import { test } from "node:test";
import { isTooLong, renderMarkdown, safeLink, splitHeader } from "../src/lib/markdown.ts";

type Node = { type: string; props: Record<string, unknown> };

/** All elements, at any depth. */
function elements(value: unknown): Node[] {
  if (Array.isArray(value)) return value.flatMap(elements);
  if (typeof value !== "object" || value === null) return [];
  const node = value as Node;
  return [node, ...elements(node.props.children)];
}
function words(value: unknown): string {
  if (Array.isArray(value)) return value.map(words).join("");
  if (typeof value === "string" || typeof value === "number") return String(value);
  return value && typeof value === "object" ? words((value as Node).props.children) : "";
}
const tags = (text: string) => elements(renderMarkdown(text)).map((node) => node.type);

const ALLOWED = new Set("p h3 h4 h5 h6 pre code hr br ul ol li blockquote div table thead tbody tr th td label input a span strong em del".split(" "));
const ATTRIBUTES = new Set("children className tabIndex scope type disabled checked start href target rel title".split(" "));

/** Whatever the text says, only these elements, attributes and links may come out. */
function assertSafe(text: string) {
  for (const node of elements(renderMarkdown(text))) {
    assert.ok(ALLOWED.has(node.type), `element ${node.type}`);
    assert.equal(typeof node.props, "object");
    for (const name of Object.keys(node.props)) assert.ok(ATTRIBUTES.has(name), `attribute ${name}`);
    if (node.type === "a") {
      assert.match(String(node.props.href), /^https?:\/\//);
      assert.equal(node.props.rel, "noopener noreferrer");
    } else {
      assert.equal(node.props.href, undefined);
    }
  }
}

test("reads the usual parts of a document", () => {
  const text = "# Title\n\nSome **bold** and *thin* and `code`.\n\n- one\n- two\n  - deep\n\n1. first\n\n> quote\n\n```sh\nls <b>\n```\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n---\n";
  const found = tags(text);
  for (const tag of ["h3", "strong", "em", "code", "ul", "ol", "li", "blockquote", "pre", "table", "th", "td", "hr"]) {
    assert.ok(found.includes(tag), tag);
  }
  assertSafe(text);
});

test("nests lists and keeps following text in its item", () => {
  const [node] = renderMarkdown("- a\n  - b\n    - c\n- d") as unknown as Node[];
  assert.equal(elements(node).filter((item) => item.type === "ul").length, 3);
  assert.equal(words(node), "abcd");
});

test("shows task lists as fixed boxes", () => {
  const boxes = elements(renderMarkdown("- [x] done\n- [ ] open")).filter((node) => node.type === "input");
  assert.deepEqual(boxes.map((box) => [box.props.checked, box.props.disabled]), [[true, true], [false, true]]);
});

test("hides the header, and only a closed one", () => {
  assert.deepEqual(splitHeader("---\nname: a\n---\nBody"), { header: "name: a\n", body: "\nBody" });
  assert.equal(splitHeader("---\r\nname: a\r\n---\r\nBody").header, "name: a\r\n");
  assert.equal(splitHeader("---\nname: a\nBody").header, "");
  assert.equal(splitHeader("\uFEFF---\nname: a\n---\n").header, "name: a\n");
});

test("shows HTML as text", () => {
  for (const text of [
    "<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "<svg/onload=alert(1)>", "<iframe src='https://a.b'></iframe>",
    "<a href=\"javascript:alert(1)\">x</a>", "<style>*{display:none}</style>", "a <b onclick=x>b</b>", "<!-- hidden -->",
  ]) {
    assertSafe(text);
    assert.equal(words(renderMarkdown(text)), text);
  }
});

test("makes links only to web addresses", () => {
  for (const address of [
    "javascript:alert(1)", "JaVaScRiPt:alert(1)", " javascript:alert(1)", "java\nscript:alert(1)", "data:text/html,<script>alert(1)</script>",
    "vbscript:x", "file:///etc/passwd", "//evil.example", "/etc", "references/notes.md", "#here", "https://user:secret@evil.example/", "http://", "blob:https://a.b/c",
  ]) {
    assert.equal(safeLink(address), null, address);
    assertSafe(`[x](${address})`);
    assertSafe(`[x](<${address}>)`);
    assert.ok(!tags(`[x](${address})`).includes("a"), address);
  }
  assert.equal(safeLink("https://example.com/a?b=c"), "https://example.com/a?b=c");
  assert.ok(tags("[x](https://example.com/a_(b))").includes("a"));
  assert.ok(tags("see https://example.com/a.").includes("a"));
});

test("never loads images", () => {
  const nodes = elements(renderMarkdown("![A cat](https://example.com/cat.png)"));
  assert.ok(!nodes.some((node) => node.type === "img" || node.props.src));
  assert.equal(words(renderMarkdown("![A cat](https://example.com/cat.png)")), "A cat");
});

test("a link cannot break out of its attributes", () => {
  assertSafe("[x](https://example.com/\"onmouseover=\"alert(1))");
  assertSafe("[x](https://example.com \"title\\\" onclick=alert(1)\")");
  assertSafe("```\"><script>\nx\n```");
});

test("unclosed marks stay as text", () => {
  for (const text of ["**bold", "`code", "[link](https://a.b", "[link", "~~gone", "*a **b", "![", "_"]) {
    assertSafe(text);
    assert.ok(words(renderMarkdown(text)).length > 0);
  }
  assert.equal(words(renderMarkdown("snake_case_name")), "snake_case_name");
  assert.deepEqual(tags("snake_case_name"), ["p"]);
});

test("hostile documents finish quickly and stay safe", () => {
  const size = 100_000;
  const texts: Record<string, string> = {
    stars: "*".repeat(size), "open stars": "*a ".repeat(size / 3), "bold opens": "**a ".repeat(size / 4), under: "_a ".repeat(size / 3),
    ticks: "`".repeat(size), "growing ticks": Array.from({ length: 440 }, (_, i) => "`".repeat(i + 1)).join(" "),
    brackets: "[".repeat(size), "closed brackets": "[".repeat(size / 2) + "]".repeat(size / 2), "link opens": "[a](".repeat(size / 4),
    "link parens": `[a](${"(".repeat(size)}`, "link titles": "[a](b \"".repeat(size / 7), "image opens": "![".repeat(size / 2),
    quotes: ">".repeat(size), "quote lines": "> ".repeat(500) + "\n" + "> a\n".repeat(size / 4),
    "deep list": Array.from({ length: 400 }, (_, i) => `${" ".repeat(i * 2)}- a`).join("\n"), "many items": "- a\n".repeat(size / 4),
    "blank lines": "- a\n" + "\n".repeat(size), "spaced items": "- a\n\n\n".repeat(size / 6),
    pipes: "|".repeat(size) + "\n" + "|-".repeat(size / 2), "wide table": `${"|a".repeat(1000)}\n${"|-".repeat(1000)}\n${"|b\n".repeat(200)}`,
    rule: "- ".repeat(size / 2) + "x", "table rule": "a|b\n" + "-|".repeat(size / 2) + "x", hashes: "#".repeat(size),
    "heading tail": `# ${"# ".repeat(size / 2)}x`, spaces: `a${" ".repeat(size)}b`, "angle opens": "<".repeat(size), "angle links": "<https://".repeat(size / 9),
    links: "https://a.b/ ".repeat(size / 13), "long link": `https://${"a.".repeat(size / 2)}`, backslashes: "\\".repeat(size), tildes: "~~a".repeat(size / 3),
    header: "---\n" + "a: b\n".repeat(size / 5), fence: "```".repeat(size / 3),
  };
  for (const [name, text] of Object.entries(texts)) {
    const start = performance.now();
    assertSafe(text);
    const took = performance.now() - start;
    assert.ok(took < 1500, `${name} took ${Math.round(took)} ms`);
  }
});

test("random text never escapes", () => {
  const parts = ["[", "](", ")", "javascript:", "https://a.b/", "<", ">", "`", "```\n", "*", "**", "_", "~~", "\\", "\n", "\n\n", "- ", "1. ", "> ", "|", "|-|\n", "#", " ", "    ", "\"", "!", "[x] ", "<br>", "a", "é", "💥"];
  let seed = 7;
  const next = () => (seed = (seed * 48271) % 2147483647);
  for (let round = 0; round < 3000; round += 1) {
    assertSafe(Array.from({ length: 5 + (next() % 40) }, () => parts[next() % parts.length]).join(""));
  }
});

test("says when a document is cut", () => {
  assert.equal(isTooLong("a".repeat(200_000)), false);
  assert.equal(isTooLong("a".repeat(200_001)), true);
});
