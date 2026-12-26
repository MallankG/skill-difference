// Small helpers for forms and charts.

/** Reads NAME=value lines. Null when a line has no name. */
export function fromLines(text: string, mark: "=" | ":"): Record<string, string> | null {
  const values: Record<string, string> = {};
  for (const line of text.split("\n")) {
    if (!line.trim()) continue;
    const at = line.indexOf(mark);
    const name = line.slice(0, at).trim();
    if (at < 1 || !name) return null;
    values[name] = line.slice(at + 1).trim();
  }
  return values;
}

/** A round top for a chart axis, always even so that its middle is whole. */
export function niceMax(value: number): number {
  const power = 10 ** Math.floor(Math.log10(value));
  for (const step of [1, 2, 4, 6, 8, 10]) {
    const max = step * power;
    if (max >= value && max % 2 === 0) return max;
  }
  return 2;
}
