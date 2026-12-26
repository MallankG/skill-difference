// The words of the page. `t` always holds the chosen language.

import { setLocale } from "../lib/format.ts";
import { en } from "./en.ts";
import { es } from "./es.ts";
import { ko } from "./ko.ts";
import { zhTW } from "./zh-TW.ts";
import { zh } from "./zh.ts";

export type Text = typeof en;

const TEXTS: Record<string, Text> = { en, es, ko, zh, "zh-TW": zhTW };

export const LANGUAGES = [
  { id: "en", name: "English" },
  { id: "es", name: "Español" },
  { id: "ko", name: "한국어" },
  { id: "zh", name: "简体中文" },
  { id: "zh-TW", name: "繁體中文" },
];

export let t: Text = en;

/** Uses the browser's language unless one was chosen. Returns the one in use. */
export function setLanguage(wanted: string): string {
  const found = TEXTS[wanted] ? wanted : fromBrowser(navigator.languages ?? []);
  t = TEXTS[found]!;
  setLocale(found);
  return found;
}

export function fromBrowser(languages: readonly string[]): string {
  for (const tag of languages) {
    const lower = tag.toLowerCase();
    if (lower.startsWith("zh")) return /tw|hk|mo|hant/.test(lower) ? "zh-TW" : "zh";
    const base = lower.split("-")[0]!;
    if (TEXTS[base]) return base;
  }
  return "en";
}
