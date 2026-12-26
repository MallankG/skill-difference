// Finds the lines that differ between two texts, and reads unified diffs.

export type DiffLine = { kind: "same" | "add" | "remove" | "gap"; text: string; left?: number; right?: number };

const LIMIT = 3000;

/** Null when the texts are too different to compare quickly. */
export function diffLines(left: string, right: string): DiffLine[] | null {
  const a = left.split(/\r?\n/);
  const b = right.split(/\r?\n/);
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start += 1;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA -= 1;
    endB -= 1;
  }
  const rows = endA - start;
  const columns = endB - start;
  if (rows > LIMIT || columns > LIMIT) return null;

  // Longest common subsequence, from the end, so the walk below goes forward.
  const width = columns + 1;
  const table = new Uint16Array((rows + 1) * width);
  for (let i = rows - 1; i >= 0; i -= 1) {
    for (let j = columns - 1; j >= 0; j -= 1) {
      table[i * width + j] = a[start + i] === b[start + j]
        ? table[(i + 1) * width + j + 1]! + 1
        : Math.max(table[(i + 1) * width + j]!, table[i * width + j + 1]!);
    }
  }

  const lines: DiffLine[] = [];
  const same = (i: number, j: number) => lines.push({ kind: "same", text: a[i]!, left: i + 1, right: j + 1 });
  for (let i = 0; i < start; i += 1) same(i, i);
  let i = 0;
  let j = 0;
  while (i < rows || j < columns) {
    if (i < rows && j < columns && a[start + i] === b[start + j]) {
      same(start + i, start + j);
      i += 1;
      j += 1;
    } else if (i < rows && (j >= columns || table[(i + 1) * width + j]! >= table[i * width + j + 1]!)) {
      lines.push({ kind: "remove", text: a[start + i]!, left: start + i + 1 });
      i += 1;
    } else {
      lines.push({ kind: "add", text: b[start + j]!, right: start + j + 1 });
      j += 1;
    }
  }
  for (let k = 0; endA + k < a.length; k += 1) same(endA + k, endB + k);
  return lines;
}

/** Hides long runs of equal lines, keeping a few around each change. */
export function foldSame(lines: DiffLine[], around = 3): DiffLine[] {
  const keep = new Uint8Array(lines.length);
  lines.forEach((line, index) => {
    if (line.kind === "same") return;
    for (let i = Math.max(0, index - around); i <= Math.min(lines.length - 1, index + around); i += 1) keep[i] = 1;
  });
  const folded: DiffLine[] = [];
  for (let i = 0; i < lines.length; ) {
    if (keep[i]) {
      folded.push(lines[i]!);
      i += 1;
      continue;
    }
    let end = i;
    while (end < lines.length && !keep[end]) end += 1;
    folded.push({ kind: "gap", text: String(end - i) });
    i = end;
  }
  return folded;
}

/** Reads the text of a unified diff, as `updates.preview` returns it. */
export function parseUnified(diff: string): DiffLine[] {
  const lines: DiffLine[] = [];
  let left = 1;
  let right = 1;
  let started = false;
  for (const line of diff.replace(/\r?\n$/, "").split(/\r?\n/)) {
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@/.exec(line);
    if (hunk) {
      if (started) lines.push({ kind: "gap", text: "" });
      left = Number(hunk[1]);
      right = Number(hunk[2]);
      started = true;
    } else if (!started && /^(?:---|\+\+\+|diff |index )/.test(line)) {
      continue;
    } else if (line.startsWith("\\")) {
      continue;
    } else if (line.startsWith("+")) {
      lines.push({ kind: "add", text: line.slice(1), right: right++ });
      started = true;
    } else if (line.startsWith("-")) {
      lines.push({ kind: "remove", text: line.slice(1), left: left++ });
      started = true;
    } else {
      lines.push({ kind: "same", text: line.replace(/^ /, ""), left: left++, right: right++ });
      started = true;
    }
  }
  return lines;
}
