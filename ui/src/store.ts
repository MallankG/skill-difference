// What several screens share: skills, agents and settings, plus messages and
// dialogs. A screen that needs something only for itself loads it itself.

import { useCallback, useEffect, useRef, useState } from "react";
import {
  ApiError, call, confirmField,
  type AgentRow, type Confirm, type Connection, type Info, type Need, type Preset, type Project, type Settings, type SkillRow,
} from "./api.ts";
import { NO_FILTERS, type Filters } from "./lib/filter.ts";
import { indexByName } from "./lib/presence.ts";
import { setLanguage, t } from "./text/index.ts";

export type Toast = {
  id: number;
  text: string;
  tone: "done" | "error";
  details?: string[];
  undo?: () => Promise<void>;
};
export type Question = {
  title: string;
  text?: string;
  details?: string[];
  action: string;
  danger?: boolean;
  /** Something the person must tick first. */
  agree?: string;
};

export type State = {
  connection: Connection;
  skills: SkillRow[] | null;
  byId: Map<string, SkillRow>;
  byName: Map<string, SkillRow[]>;
  unreadable: { path: string; reason: string }[];
  agents: AgentRow[] | null;
  /** Installed agents the person did not turn off, in their order. */
  shown: AgentRow[];
  presets: Preset[] | null;
  projects: Project[] | null;
  unused: ReadonlySet<string>;
  settings: Settings | null;
  info: Info | null;
  error: string | null;
  filters: Filters;
  selected: ReadonlySet<string>;
  toasts: Toast[];
  question: (Question & { answer: (yes: boolean) => void }) | null;
  palette: boolean;
  /** Changes when the language does, so that everything is drawn again. */
  language: string;
};

let state: State = {
  connection: "ok",
  skills: null,
  byId: new Map(),
  byName: new Map(),
  unreadable: [],
  agents: null,
  shown: [],
  presets: null,
  projects: null,
  unused: new Set(),
  settings: null,
  info: null,
  error: null,
  filters: NO_FILTERS,
  selected: new Set(),
  toasts: [],
  question: null,
  palette: false,
  language: "en",
};
const listeners = new Set<() => void>();

export function getState(): State {
  return state;
}

export function setState(change: Partial<State>) {
  state = { ...state, ...change };
  for (const listener of [...listeners]) listener();
}

/** Draws the component again only when the picked value changes. */
export function useStore<T>(pick: (state: State) => T): T {
  const [, draw] = useState(0);
  const pickRef = useRef(pick);
  pickRef.current = pick;
  const value = pick(state);
  const valueRef = useRef(value);
  valueRef.current = value;
  useEffect(() => {
    const listener = () => {
      if (pickRef.current(state) !== valueRef.current) draw((n) => n + 1);
    };
    listeners.add(listener);
    listener();
    return () => void listeners.delete(listener);
  }, []);
  return value;
}

// ---- Loading ----

export type Part = "skills" | "agents" | "presets" | "projects" | "unused";
export const UNUSED_DAYS = 90;
const turns: Partial<Record<Part, number>> = {};

const loaders: Record<Part, () => Promise<Partial<State>>> = {
  async skills() {
    const { skills, unreadable_folders } = await call("skills.list", {});
    const byId = new Map(skills.map((skill) => [skill.id, skill]));
    const selected = new Set([...state.selected].filter((id) => byId.has(id)));
    return { skills, byId, byName: indexByName(skills), unreadable: unreadable_folders, selected };
  },
  async agents() {
    const agents = await call("agents.list", {});
    return { agents, shown: agents.filter((agent) => agent.installed && agent.enabled) };
  },
  presets: async () => ({ presets: await call("presets.list", {}) }),
  projects: async () => ({ projects: await call("projects.list", {}) }),
  unused: async () => ({ unused: new Set((await call("insights.unused", { days: UNUSED_DAYS })).ids) }),
};

/** Loads again. An answer that arrives after a newer request is dropped. */
export async function reload(...parts: Part[]) {
  await Promise.all(parts.map(async (part) => {
    const turn = (turns[part] ?? 0) + 1;
    turns[part] = turn;
    try {
      const change = await loaders[part]();
      if (turns[part] === turn) setState({ ...change, ...(part === "skills" ? { error: null } : {}) });
    } catch (error) {
      if (turns[part] !== turn) return;
      if (part === "skills") setState({ error: messageOf(error) });
      else if (part === "agents" && state.agents === null) setState({ agents: [], error: messageOf(error) });
      else if (part === "presets" && state.presets === null) setState({ presets: [] });
      else if (part === "projects" && state.projects === null) setState({ projects: [] });
    }
  }));
}

export async function reloadAll() {
  await reload("skills", "agents", "presets", "projects", "unused");
}

export async function start() {
  const [settings, info] = await Promise.all([
    call("settings.get", {}).catch(() => null),
    call("app.info", {}).catch(() => null),
  ]);
  if (settings) applySettings(settings);
  setState({ info });
  await reload("skills", "agents", "presets", "projects");
  // The list comes first with the counts from last time. New logs can take a
  // while to read.
  if (settings?.read_logs) await call("usage.refresh", {}).catch(() => null);
  await reload("skills", "unused");
}

let theme = "system";
const systemDark = matchMedia("(prefers-color-scheme: dark)");
systemDark.addEventListener("change", showTheme);
showTheme();

function showTheme() {
  document.documentElement.classList.toggle("dark", theme === "dark" || (theme !== "light" && systemDark.matches));
}

export function applySettings(settings: Settings) {
  const root = document.documentElement;
  theme = settings.theme;
  showTheme();
  root.style.fontSize = `${textPercent(settings.text_size)}%`;
  const language = setLanguage(settings.language);
  root.lang = language;
  setState({ settings, language });
}

export const TEXT_SIZES: Record<string, number> = { small: 90, medium: 100, large: 112.5, extra_large: 125 };

function textPercent(size: string | number): number {
  const named = TEXT_SIZES[String(size)];
  if (named) return named;
  const value = Number(size);
  if (!Number.isFinite(value) || value <= 0) return 100;
  // Could be a share (1.1), pixels (16) or a percentage (110).
  const percent = value < 4 ? value * 100 : value < 40 ? (value / 16) * 100 : value;
  return Math.min(150, Math.max(80, percent));
}

/** Loads something for one screen. `keep` shows old data while loading again. */
export function useLoad<T>(load: () => Promise<T>, deps: unknown[]) {
  const [value, setValue] = useState<{ data: T | null; error: string | null; loading: boolean }>(
    { data: null, error: null, loading: true });
  const turn = useRef(0);
  const reloadThis = useCallback(async () => {
    const mine = ++turn.current;
    setValue((old) => ({ ...old, loading: true }));
    try {
      const data = await load();
      if (mine === turn.current) setValue({ data, error: null, loading: false });
    } catch (error) {
      if (mine === turn.current) setValue({ data: null, error: messageOf(error), loading: false });
    }
  }, deps);
  useEffect(() => {
    void reloadThis();
    return () => void (turn.current += 1);
  }, [reloadThis]);
  return { ...value, reload: reloadThis };
}

// ---- Messages, questions and changes ----

export function messageOf(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

let nextToast = 1;

export function say(text: string, more: Partial<Omit<Toast, "id" | "text">> = {}) {
  const toast: Toast = { id: nextToast++, text, tone: "done", ...more };
  setState({ toasts: [...state.toasts.slice(-2), toast] });
}

export function sayError(error: unknown) {
  if (error instanceof ApiError && (error.code === "stopped" || error.code === "locked")) return;
  say(messageOf(error), { tone: "error", details: error instanceof ApiError ? error.details : [] });
}

export function closeToast(id: number) {
  setState({ toasts: state.toasts.filter((toast) => toast.id !== id) });
}

export function ask(question: Question): Promise<boolean> {
  state.question?.answer(false);
  return new Promise((resolve) => {
    setState({
      question: {
        ...question,
        answer: (yes) => {
          setState({ question: null });
          resolve(yes);
        },
      },
    });
  });
}

/** Puts back everything one action moved to the trash, last one first. */
export async function restore(undoIds: string[]) {
  for (const id of [...undoIds].reverse()) await call("trash.restore", { id });
}

/** Runs a change, says what happened, and loads the lists again. */
export async function change(
  run: () => Promise<{ text: string; undo?: (() => Promise<void>) | string[] } | null>,
  parts: Part[] = ["skills"],
): Promise<boolean> {
  let done = false;
  try {
    const result = await run();
    if (result) {
      const undo = Array.isArray(result.undo) ? result.undo : null;
      const action = undo ? (undo.length > 0 ? () => restore(undo) : undefined) : (result.undo as Toast["undo"]);
      say(result.text, action ? { undo: action } : {});
      done = true;
    }
  } catch (error) {
    sayError(error);
  }
  await reload(...parts);
  return done;
}

function agentNames(details: string[]): string[] {
  const names = new Map(state.agents?.map((agent) => [agent.id, agent.name]));
  return details.map((detail) => names.get(detail) ?? detail);
}

export function confirmTitle(needs: readonly Need[]): string {
  if (needs.includes("danger")) return t.confirm.dangerTitle;
  return needs.includes("edited") ? t.confirm.editedTitle : t.confirm.sharedTitle;
}

/** Remembers a yes. Returns false when there is nothing new to agree to, since
 *  asking the same thing again would never end. */
export function agree(given: Confirm, needs: readonly Need[]): boolean {
  let isNew = false;
  for (const need of needs) {
    if (need === "public" || given[need]) continue;
    given[need] = true;
    isNew = true;
  }
  return isNew;
}

function questionFor(error: { message: string; details: string[]; needs: Need[] }, action: string): Question {
  return {
    title: confirmTitle(error.needs),
    text: error.message,
    details: agentNames(error.details),
    action,
    danger: true,
  };
}

/** Repeats a change with the person's permission. Null means they said no. */
export async function withConfirm<T>(
  action: string,
  run: (confirm: { confirm?: Confirm }) => Promise<T>,
): Promise<T | null> {
  const given: Confirm = {};
  for (;;) {
    try {
      return await run(confirmField(given));
    } catch (error) {
      if (!(error instanceof ApiError) || error.code !== "needs_confirmation" || !agree(given, error.needs)) throw error;
      if (!(await ask(questionFor(error, action)))) return null;
    }
  }
}

/** For calls that take one skill at a time. Asks once for all that need it. */
export async function forEach<T>(
  ids: string[],
  action: string,
  run: (id: string, confirm: { confirm?: Confirm }) => Promise<T>,
): Promise<{ done: T[]; failed: unknown[] }> {
  const done: T[] = [];
  const failed: unknown[] = [];
  let waiting = ids;
  const given: Confirm = {};
  while (waiting.length > 0) {
    const needed: { id: string; error: ApiError }[] = [];
    for (const id of waiting) {
      try {
        done.push(await run(id, confirmField(given)));
      } catch (error) {
        if (error instanceof ApiError && error.code === "needs_confirmation") needed.push({ id, error });
        else failed.push(error);
      }
    }
    if (needed.length === 0) break;
    const details = [...new Set(needed.flatMap(({ error }) => error.details))];
    const needs = [...new Set(needed.flatMap(({ error }) => error.needs))];
    if (!agree(given, needs)) {
      failed.push(...needed.map(({ error }) => error));
      break;
    }
    if (!(await ask(questionFor({ message: needed[0]!.error.message, details, needs }, action)))) break;
    waiting = needed.map(({ id }) => id);
  }
  return { done, failed };
}
