// A small, safe Markdown reader for SKILL.md files.
//
// Skill text is untrusted. It is turned into elements whose text is always set
// as text, never as HTML. HTML in the document is shown as written. Images are
// shown as their description, so opening a skill never contacts another site.
// Every search looks only a short way ahead, so a hostile document cannot make
// the page hang.

import { createElement as h, type ReactElement, type ReactNode } from "react";

const MAX_LENGTH = 200_000;
const MAX_DEPTH = 8;
const MAX_INLINE = 1_000;

type Child = ReactElement | string;

export function isTooLong(text: string): boolean {
  return text.length > MAX_LENGTH;
}

/** Splits off the header between two `---` lines. */
export function splitHeader(text: string): { header: string; body: string } {
  const clean = text.replace(/^\uFEFF/, "");
  const match = /^---[ \t]*\r?\n/.exec(clean);
  if (!match) return { header: "", body: clean };
  const end = /^---[ \t\r]*$/m;
  const rest = clean.slice(match[0].length);
  const close = end.exec(rest);
  if (!close) return { header: "", body: clean };
  return { header: rest.slice(0, close.index), body: rest.slice(close.index + close[0].length) };
}

export function renderMarkdown(text: string): Child[] {
  const { body } = splitHeader(text.slice(0, MAX_LENGTH));
  // Tabs become spaces, so that indents can be counted.
  const lines = body.split(/\r\n|\r|\n/).map((line) =>
    line.replace(/^[ \t]+/, (indent) => indent.replaceAll("\t", "    ")));
  return blocks(lines, 0);
}

const FENCE = /^ {0,3}(`{3,}|~{3,})\s*([\w+#.-]*)/;
const HEADING = /^ {0,3}(#{1,6})(?:[ \t]+(.*))?$/;
const RULE = /^ {0,3}(?:(?:\* *){3,}|(?:- *){3,}|(?:_ *){3,})$/;
const ITEM = /^( {0,3})([-*+]|\d{1,9}[.)])(?: +(.*)|$)/;
const QUOTE = /^ {0,3}> ?/;

function blocks(lines: string[], depth: number): Child[] {
  if (depth > MAX_DEPTH) return [h("p", null, lines.join("\n"))];
  const out: Child[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i]!;
    if (line.trim() === "") {
      i += 1;
      continue;
    }

    const fence = FENCE.exec(line);
    if (fence) {
      const mark = fence[1]!;
      const code: string[] = [];
      i += 1;
      while (i < lines.length && !isFenceEnd(lines[i]!, mark)) code.push(lines[i++]!);
      i += 1;
      out.push(h("pre", { tabIndex: 0 }, h("code", null, code.join("\n"))));
      continue;
    }

    const heading = HEADING.exec(line);
    if (heading) {
      // The page already has an h1 and h2, so the document starts at h3.
      const level = Math.min(6, heading[1]!.length + 2);
      out.push(h(`h${level}`, { className: `md-h${heading[1]!.length}` },
        ...inline((heading[2] ?? "").replace(/[ \t]#+[ \t]*$/, ""), 0)));
      i += 1;
      continue;
    }

    if (RULE.test(line)) {
      out.push(h("hr", null));
      i += 1;
      continue;
    }

    if (QUOTE.test(line)) {
      const inner: string[] = [];
      while (i < lines.length && lines[i]!.trim() !== "" && (QUOTE.test(lines[i]!) || !startsBlock(lines[i]!))) {
        inner.push(lines[i++]!.replace(QUOTE, ""));
      }
      out.push(h("blockquote", null, ...blocks(inner, depth + 1)));
      continue;
    }

    if (ITEM.test(line)) {
      const [node, next] = list(lines, i, depth);
      out.push(node);
      i = next;
      continue;
    }

    if (/^ {4}/.test(line)) {
      const code: string[] = [];
      while (i < lines.length && (/^ {4}/.test(lines[i]!) || lines[i]!.trim() === "")) code.push(lines[i++]!.slice(4));
      while (code.at(-1)?.trim() === "") code.pop();
      out.push(h("pre", { tabIndex: 0 }, h("code", null, code.join("\n"))));
      continue;
    }

    if (line.includes("|") && isTableRule(lines[i + 1] ?? "")) {
      const head = cells(line);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i]!.trim() !== "" && lines[i]!.includes("|")) rows.push(cells(lines[i++]!));
      out.push(h("div", { className: "md-table", tabIndex: 0 }, h("table", null,
        h("thead", null, h("tr", null, ...head.map((cell) => h("th", { scope: "col" }, ...inline(cell, 0))))),
        h("tbody", null, ...rows.map((row) =>
          h("tr", null, ...head.map((_, column) => h("td", null, ...inline(row[column] ?? "", 0)))))))));
      continue;
    }

    const paragraph = [line.trimStart()];
    i += 1;
    while (i < lines.length && lines[i]!.trim() !== "" && !startsBlock(lines[i]!)) paragraph.push(lines[i++]!.trimStart());
    out.push(h("p", null, ...inline(paragraph.join("\n"), 0)));
  }
  return out;
}

function isFenceEnd(line: string, mark: string): boolean {
  const trimmed = line.trim();
  return trimmed.length >= mark.length && trimmed === mark[0]!.repeat(trimmed.length);
}

function isTableRule(line: string): boolean {
  return /^[ :|-]+$/.test(line) && line.includes("-") && line.includes("|");
}

function startsBlock(line: string): boolean {
  return FENCE.test(line) || HEADING.test(line) || RULE.test(line) || QUOTE.test(line) || ITEM.test(line);
}

function list(lines: string[], start: number, depth: number): [ReactElement, number] {
  const first = ITEM.exec(lines[start]!)!;
  const ordered = /\d/.test(first[2]!);
  const items: ReactElement[] = [];
  let i = start;
  while (i < lines.length) {
    const match = ITEM.exec(lines[i]!);
    if (!match || /\d/.test(match[2]!) !== ordered || RULE.test(lines[i]!)) break;
    const indent = match[1]!.length + match[2]!.length + 1;
    const inner = [match[3] ?? ""];
    let loose = false;
    i += 1;
    while (i < lines.length) {
      const line = lines[i]!;
      if (line.trim() === "") {
        // A blank line belongs to the item only when more of the item follows.
        let next = i;
        while (next < lines.length && lines[next]!.trim() === "") next += 1;
        if (next < lines.length && leading(lines[next]!) >= indent) {
          while (i < next) {
            inner.push("");
            i += 1;
          }
          loose = true;
          continue;
        }
        if (next < lines.length && ITEM.test(lines[next]!)) i = next;
        break;
      }
      if (leading(line) >= Math.min(indent, 2) && leading(line) > match[1]!.length) {
        inner.push(line.slice(Math.min(indent, leading(line))));
      } else if (!startsBlock(line)) {
        inner.push(line);
      } else {
        break;
      }
      i += 1;
    }
    const task = /^\[([ xX])\] +/.exec(inner[0]!);
    if (task) inner[0] = inner[0]!.slice(task[0].length);
    let content = blocks(inner, depth + 1);
    // Short items read better without paragraph spacing.
    const lead = content[0];
    if (!loose && typeof lead === "object" && lead.type === "p") {
      content = [...([] as Child[]).concat((lead.props as { children: unknown }).children as Child[]), ...content.slice(1)];
    }
    if (task) {
      // The words beside the box are its label.
      const block = content.findIndex((node) => typeof node === "object" && /^(?:p|pre|[uo]l|blockquote|div|hr|h\d)$/.test(String(node.type)));
      const words = content.splice(0, block < 0 ? content.length : block);
      content.unshift(h("label", null, h("input", { type: "checkbox", disabled: true, checked: task[1] !== " " }), ...words));
    }
    items.push(h("li", task ? { className: "md-task" } : null, ...content));
  }
  const number = Number.parseInt(first[2]!, 10);
  return [ordered ? h("ol", number === 1 ? null : { start: number }, ...items) : h("ul", null, ...items), i];
}

function leading(line: string): number {
  return line.length - line.trimStart().length;
}

function cells(line: string): string[] {
  const text = line.trim().replace(/^\|/, "").replace(/(^|[^\\])\|$/, "$1");
  const out: string[] = [];
  let cell = "";
  let inCode = false;
  for (let i = 0; i < text.length; i += 1) {
    const char = text[i]!;
    if (char === "\\" && text[i + 1] === "|") {
      cell += "|";
      i += 1;
    } else if (char === "|" && !inCode) {
      out.push(cell.trim());
      cell = "";
    } else {
      if (char === "`") inCode = !inCode;
      cell += char;
    }
  }
  out.push(cell.trim());
  return out;
}

/** Only http and https addresses become links. */
export function safeLink(address: string): string | null {
  const trimmed = address.trim();
  if (!/^https?:\/\//i.test(trimmed)) return null;
  try {
    const url = new URL(trimmed);
    // A name and password in an address can hide where it really goes.
    if (url.username || url.password) return null;
    return url.protocol === "https:" || url.protocol === "http:" ? url.href : null;
  } catch {
    return null;
  }
}

function link(address: string, children: ReactNode): ReactElement {
  const href = safeLink(address);
  if (!href) return h("span", { className: "md-nolink", title: address.slice(0, 300) }, children);
  return h("a", { href, target: "_blank", rel: "noopener noreferrer" }, children);
}

const PLAIN = /[^\\`*_~[!<h\n]+/y;
const BARE_LINK = /https?:\/\/[^\s<>"'`]{1,1500}/iy;
const ANGLE_LINK = /<(https?:\/\/[^\s<>]{1,1500})>/iy;
const LINK_TARGET = /\(\s{0,9}(?:<([^<>\n]{0,1500})>|((?:[^\s()\\]|\\.|\([^\s()]{0,300}\)){0,1500}))(?:\s{1,9}(?:"[^"]{0,300}"|'[^']{0,300}'))?\s{0,9}\)/y;

function inline(text: string, depth: number): Child[] {
  if (depth > MAX_DEPTH) return [text];
  const out: Child[] = [];
  let plain = "";
  const push = (node: Child) => {
    if (plain) out.push(plain);
    plain = "";
    out.push(node);
  };
  const at = (pattern: RegExp, index: number) => {
    pattern.lastIndex = index;
    return pattern.exec(text);
  };
  const find = (needle: string, from: number) => {
    const found = text.slice(from, from + MAX_INLINE).indexOf(needle);
    return found < 0 ? -1 : from + found;
  };

  let i = 0;
  while (i < text.length) {
    const skipped = at(PLAIN, i);
    if (skipped) {
      plain += skipped[0];
      i += skipped[0].length;
      continue;
    }
    const char = text[i]!;

    if (char === "\\") {
      const next = text[i + 1];
      if (next === "\n") push(h("br", null));
      else if (next && /[!-/:-@[-`{-~]/.test(next)) plain += next;
      else {
        plain += "\\";
        i += 1;
        continue;
      }
      i += 2;
      continue;
    }

    if (char === "`") {
      let size = 1;
      while (text[i + size] === "`") size += 1;
      const mark = "`".repeat(size);
      let end = find(mark, i + size);
      while (end >= 0 && text[end + size] === "`") {
        let after = end + size;
        while (text[after] === "`") after += 1;
        end = after - i > MAX_INLINE ? -1 : find(mark, after);
      }
      if (end >= 0) {
        const code = text.slice(i + size, end).replaceAll("\n", " ");
        push(h("code", null, code.startsWith(" ") && code.endsWith(" ") && code.trim() ? code.slice(1, -1) : code));
        i = end + size;
      } else {
        plain += mark;
        i += size;
      }
      continue;
    }

    if (char === "h") {
      const bare = /\w/.test(text[i - 1] ?? "") ? null : at(BARE_LINK, i);
      if (bare) {
        const address = bare[0].replace(/[.,;:!?*_~)\]]{1,20}$/, "");
        push(link(address, address));
        i += address.length;
      } else {
        plain += char;
        i += 1;
      }
      continue;
    }

    if (char === "<") {
      const angle = at(ANGLE_LINK, i);
      if (angle) {
        push(link(angle[1]!, angle[1]!));
        i += angle[0].length;
        continue;
      }
      const br = /^<br\s?\/?>/i.exec(text.slice(i, i + 7));
      if (br) {
        push(h("br", null));
        i += br[0].length;
        continue;
      }
      plain += char;
      i += 1;
      continue;
    }

    if (char === "[" || (char === "!" && text[i + 1] === "[")) {
      const image = char === "!";
      const open = image ? i + 1 : i;
      const close = closingBracket(text, open);
      const target = close < 0 ? null : at(LINK_TARGET, close + 1);
      if (target) {
        const label = text.slice(open + 1, close);
        const address = target[1] ?? target[2] ?? "";
        push(image
          ? h("span", { className: "md-image", title: address.slice(0, 300) }, label || address)
          : link(address, inline(label, depth + 1)));
        i = close + 1 + target[0].length;
      } else {
        plain += image ? "![" : "[";
        i = open + 1;
      }
      continue;
    }

    if (char === "*" || char === "_" || char === "~") {
      let size = 1;
      while (size < 3 && text[i + size] === char) size += 1;
      if (char === "~" && size !== 2) {
        plain += char.repeat(size);
        i += size;
        continue;
      }
      const mark = char.repeat(size);
      const opens = /\S/.test(text[i + size] ?? "") && !(char === "_" && /\w/.test(text[i - 1] ?? ""));
      const end = opens ? closingMark(text, i + size, mark) : -1;
      if (end >= 0) {
        const children = inline(text.slice(i + size, end), depth + 1);
        if (char === "~") push(h("del", null, ...children));
        else if (size === 3) push(h("strong", null, h("em", null, ...children)));
        else push(h(size === 2 ? "strong" : "em", null, ...children));
        i = end + size;
      } else {
        plain += mark;
        i += size;
      }
      continue;
    }

    plain += char;
    i += 1;
  }
  if (plain) out.push(plain);
  return out;
}

function closingBracket(text: string, open: number): number {
  let level = 0;
  for (let i = open; i < Math.min(text.length, open + 600); i += 1) {
    if (text[i] === "\\") i += 1;
    else if (text[i] === "[") level += 1;
    else if (text[i] === "]" && --level === 0) return i;
  }
  return -1;
}

function closingMark(text: string, from: number, mark: string): number {
  const char = mark[0]!;
  const limit = Math.min(text.length, from + MAX_INLINE);
  for (let i = from; i < limit; i += 1) {
    if (text[i] === "\\") {
      i += 1;
    } else if (text[i] === "`") {
      const end = text.slice(i + 1, limit).indexOf("`");
      if (end >= 0) i += end + 1;
    } else if (text[i] === char) {
      let size = 1;
      while (text[i + size] === char && i + size < limit) size += 1;
      const closes = /\S/.test(text[i - 1] ?? "") && !(char === "_" && /\w/.test(text[i + size] ?? ""));
      if (closes && size === mark.length && i > from) return i;
      if (closes && size > mark.length && mark.length < 3 && size === 3) return i + (3 - mark.length);
      i += size - 1;
    }
  }
  return -1;
}
