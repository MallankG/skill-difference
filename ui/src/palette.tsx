// Ctrl+K or Cmd+K: jump to any skill, screen or action.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { checkUpdates } from "./actions.ts";
import { call } from "./api.ts";
import { filterSkills, NO_FILTERS } from "./lib/filter.ts";
import { Icon, type IconName } from "./parts/icons.tsx";
import { go } from "./router.ts";
import { applySettings, reloadAll, sayError, setState, useStore } from "./store.ts";
import { t } from "./text/index.ts";

type Entry = { id: string; label: string; about?: string; icon: IconName; run: () => unknown };

export const SCREENS = [
  ["skills", "skills"], ["cleanup", "broom"], ["install", "install"],
  ["agents", "agents"], ["presets", "presets"], ["projects", "projects"], ["mcp", "mcp"],
  ["usage", "usage"], ["trash", "trash"], ["backup", "backup"], ["settings", "settings"],
] as const;

export function Palette() {
  const open = useStore((state) => state.palette);
  return open ? <PaletteDialog /> : null;
}

const NOTHING: ReadonlySet<string> = new Set();

function PaletteDialog() {
  const ref = useRef<HTMLDialogElement>(null);
  const skills = useStore((state) => state.skills) ?? [];
  const agents = useStore((state) => state.shown);
  const [text, setText] = useState("");
  const [at, setAt] = useState(0);
  const close = () => setState({ palette: false });

  useEffect(() => {
    const before = document.activeElement;
    ref.current?.showModal();
    return () => {
      ref.current?.close();
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  }, []);

  const entries = useMemo(() => {
    const theme = (value: string) => call("settings.save", { theme: value }).then(applySettings, sayError);
    const screens: Entry[] = [
      ...SCREENS.map(([id, icon]) => ({ id: `screen ${id}`, label: t.nav[id], icon, run: () => go(id) })),
      { id: "updates", label: t.updates.check, icon: "refresh", run: () => checkUpdates() },
      { id: "reload", label: t.palette.reload, icon: "refresh", run: reloadAll },
      { id: "light", label: t.palette.light, icon: "settings", run: () => theme("light") },
      { id: "dark", label: t.palette.dark, icon: "settings", run: () => theme("dark") },
      ...agents.map((agent): Entry => ({ id: `agent ${agent.id}`, label: agent.name, about: t.palette.agent, icon: "agents", run: () => go("agents", agent.id) })),
    ];
    const words = text.trim().toLowerCase();
    const found = words
      ? filterSkills(skills, { ...NO_FILTERS, search: text }, NOTHING).slice(0, 30)
      : skills.filter((skill) => skill.starred).slice(0, 8);
    return [
      ...found.map((skill): Entry => ({
        id: skill.id, label: skill.name, about: skill.description ?? "", icon: "file", run: () => go("skills", skill.id),
      })),
      ...screens.filter((entry) => entry.label.toLowerCase().includes(words)),
    ];
  }, [text, skills, agents]);

  const index = Math.min(at, entries.length - 1);
  const run = (entry: Entry | undefined) => {
    if (!entry) return;
    close();
    void entry.run();
  };
  useEffect(() => {
    document.getElementById(`palette-${index}`)?.scrollIntoView({ block: "nearest" });
  }, [index]);

  return (
    <dialog
      ref={ref}
      class="dialog palette"
      aria-label={t.palette.title}
      onCancel={(event) => {
        event.preventDefault();
        close();
      }}
      onMouseDown={(event) => event.target === ref.current && close()}
    >
      <div class="palette-field">
        <Icon name="search" />
        <input
          type="text"
          role="combobox"
          aria-expanded="true"
          aria-controls="palette-list"
          aria-activedescendant={index >= 0 ? `palette-${index}` : undefined}
          aria-label={t.palette.title}
          placeholder={t.palette.placeholder}
          value={text}
          autocomplete="off"
          spellcheck={false}
          autofocus
          onInput={(event) => {
            setText(event.currentTarget.value);
            setAt(0);
          }}
          onKeyDown={(event) => {
            if (event.key === "ArrowDown") setAt((index + 1) % Math.max(1, entries.length));
            else if (event.key === "ArrowUp") setAt((index - 1 + entries.length) % Math.max(1, entries.length));
            else if (event.key === "Enter" && !event.isComposing) run(entries[index]);
            else return;
            event.preventDefault();
          }}
        />
        <kbd>Esc</kbd>
      </div>
      <ul id="palette-list" role="listbox" aria-label={t.palette.title}>
        {entries.map((entry, position) => (
          <li
            key={entry.id}
            id={`palette-${position}`}
            role="option"
            aria-selected={position === index}
            onMouseMove={() => position !== index && setAt(position)}
            onClick={() => run(entry)}
          >
            <Icon name={entry.icon} />
            <span class="palette-label">{entry.label}</span>
            {entry.about && <span class="muted">{entry.about}</span>}
          </li>
        ))}
        {entries.length === 0 && <li class="muted" role="presentation">{t.palette.nothing}</li>}
      </ul>
    </dialog>
  );
}
