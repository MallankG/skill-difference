// Addresses inside the page: #/skills/lib%3Apdf/files

import { useEffect, useState } from "preact/hooks";

type Guard = () => Promise<boolean>;
let guard: Guard | null = null;
let current = location.hash;
const listeners = new Set<() => void>();

/** `ask` runs before leaving, for example when a file has unsaved changes. */
export function setGuard(next: Guard | null) {
  guard = next;
}

export function route(): string[] {
  const parts = current.replace(/^#\/?/, "").split("/").filter(Boolean).map((part) => {
    try {
      return decodeURIComponent(part);
    } catch {
      return part;
    }
  });
  return parts.length > 0 ? parts : ["skills"];
}

export function href(...parts: string[]): string {
  return `#/${parts.map(encodeURIComponent).join("/")}`;
}

export function go(...parts: string[]) {
  location.hash = href(...parts);
}

/** Changes the address without adding a step to the browser's history. */
export function replace(...parts: string[]) {
  history.replaceState(null, "", href(...parts));
  current = location.hash;
  for (const listener of [...listeners]) listener();
}

export function startRouter() {
  current = location.hash;
  addEventListener("hashchange", async () => {
    const wanted = location.hash;
    if (wanted === current) return;
    if (guard) {
      history.replaceState(null, "", current || "#/skills");
      if (!(await guard())) return;
      guard = null;
      history.replaceState(null, "", wanted);
    }
    current = wanted;
    for (const listener of [...listeners]) listener();
  });
  addEventListener("beforeunload", (event) => {
    if (guard) event.preventDefault();
  });
}

export function useRoute(): string[] {
  const [, draw] = useState(0);
  useEffect(() => {
    const listener = () => draw((n) => n + 1);
    listeners.add(listener);
    return () => void listeners.delete(listener);
  }, []);
  return route();
}
