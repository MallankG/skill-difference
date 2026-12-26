// Numbers, sizes and dates, in the person's language.

let locale = "en";
export function setLocale(next: string) {
  locale = next;
}

export function number(value: number): string {
  return new Intl.NumberFormat(locale).format(value);
}

export function compact(value: number): string {
  return new Intl.NumberFormat(locale, { notation: "compact", maximumFractionDigits: 1 }).format(value);
}

export function bytes(value: number): string {
  const units = ["byte", "kilobyte", "megabyte", "gigabyte"];
  let size = value;
  let unit = 0;
  while (size >= 1000 && unit < units.length - 1) {
    size /= 1000;
    unit += 1;
  }
  return new Intl.NumberFormat(locale, {
    style: "unit",
    unit: units[unit],
    unitDisplay: unit === 0 ? "long" : "short",
    maximumFractionDigits: size < 10 && unit > 0 ? 1 : 0,
  }).format(size);
}

const STEPS: [Intl.RelativeTimeFormatUnit, number][] = [
  ["year", 365 * 86400],
  ["month", 30 * 86400],
  ["week", 7 * 86400],
  ["day", 86400],
  ["hour", 3600],
  ["minute", 60],
];

/** "3 days ago". Returns "" for a date that cannot be read. */
export function ago(at: string | null, now = Date.now()): string {
  const time = at ? Date.parse(at) : NaN;
  if (Number.isNaN(time)) return "";
  const seconds = Math.round((time - now) / 1000);
  const format = new Intl.RelativeTimeFormat(locale, { numeric: "auto" });
  for (const [unit, size] of STEPS) {
    if (Math.abs(seconds) >= size) return format.format(Math.trunc(seconds / size), unit);
  }
  return format.format(0, "second");
}

export function dateTime(at: string | null): string {
  const time = at ? Date.parse(at) : NaN;
  if (Number.isNaN(time)) return "";
  return new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" }).format(time);
}

/** A calendar day. `2026-03-01` means that day everywhere, so read it as UTC. */
export function day(value: string, long = false): string {
  const time = Date.parse(value);
  if (Number.isNaN(time)) return "";
  return new Intl.DateTimeFormat(locale, {
    month: "short",
    day: "numeric",
    ...(long ? { year: "numeric" } : {}),
    ...(value.length === 10 ? { timeZone: "UTC" } : {}),
  }).format(time);
}

export function list(items: string[]): string {
  return new Intl.ListFormat(locale, { type: "conjunction" }).format(items);
}

/** The Monday of the week a day belongs to. */
export function weekOf(value: string): string {
  const date = new Date(`${value.slice(0, 10)}T00:00:00Z`);
  date.setUTCDate(date.getUTCDate() - ((date.getUTCDay() + 6) % 7));
  return date.toISOString().slice(0, 10);
}

/** Every Monday from the first week to the last, so empty weeks show too. */
export function weeksBetween(first: string, last: string): string[] {
  const weeks: string[] = [];
  const end = weekOf(last);
  for (let week = weekOf(first); week <= end && weeks.length < 520; ) {
    weeks.push(week);
    const next = new Date(`${week}T00:00:00Z`);
    next.setUTCDate(next.getUTCDate() + 7);
    week = next.toISOString().slice(0, 10);
  }
  return weeks;
}

/** Shortens a home path: /Users/me/.claude → ~/.claude. */
export function shortPath(path: string): string {
  return path
    .replace(/^\/(?:Users|home)\/[^/]+(?=\/|$)/, "~")
    .replace(/^[A-Z]:\\Users\\[^\\]+(?=\\|$)/i, "~");
}
