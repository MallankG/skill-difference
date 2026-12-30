// Ctrl+K or Cmd+K: jump to any skill, screen or action.

import { Command } from "cmdk";
import { useMemo, useState } from "react";
import { checkUpdates } from "./actions.ts";
import { call } from "./api.ts";
import { filterSkills, NO_FILTERS } from "./lib/filter.ts";
import { Icon, type IconName } from "./parts/icons.tsx";
import { go } from "./router.ts";
import { applySettings, reloadAll, sayError, setState, useStore } from "./store.ts";
import { t } from "./text/index.ts";
import { Dialog, DialogContent, DialogTitle } from "./ui/dialog.tsx";
import { Kbd } from "./ui/input.tsx";

type Entry = { id: string; label: string; about?: string; icon: IconName; run: () => unknown };

export const SCREENS = [
  ["skills", "skills"], ["cleanup", "broom"], ["discover", "discover"], ["install", "install"],
  ["agents", "agents"], ["presets", "presets"], ["projects", "projects"], ["mcp", "mcp"],
  ["usage", "usage"], ["trash", "trash"], ["backup", "backup"], ["settings", "settings"],
] as const;

export function Palette() {
  const open = useStore((state) => state.palette);
  return open ? <PaletteDialog /> : null;
}

const NOTHING: ReadonlySet<string> = new Set();

function PaletteDialog() {
  const skills = useStore((state) => state.skills) ?? [];
  const agents = useStore((state) => state.shown);
  const [text, setText] = useState("");
  const close = () => setState({ palette: false });

  const [before] = useState(() => document.activeElement);

  const groups = useMemo(() => {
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
      found.map((skill): Entry => ({
        id: skill.id, label: skill.name, about: skill.description ?? "", icon: "file", run: () => go("skills", skill.id),
      })),
      screens.filter((entry) => entry.label.toLowerCase().includes(words)),
    ].filter((group) => group.length > 0);
  }, [text, skills, agents]);

  const run = (entry: Entry) => {
    close();
    void entry.run();
  };
  // The first result is chosen again whenever the text changes.
  const [at, setAt] = useState<string | null>(null);

  return (
    <Dialog open onOpenChange={(open) => !open && close()}>
      <DialogContent
        className="palette top-[12vh] translate-y-0 overflow-hidden p-0 sm:max-w-xl"
        aria-describedby={undefined}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (before instanceof HTMLElement && before.isConnected) before.focus();
        }}
      >
        <DialogTitle className="sr-only">{t.palette.title}</DialogTitle>
        <Command shouldFilter={false} label={t.palette.title} value={at ?? groups[0]?.[0]?.id ?? ""} onValueChange={setAt} className="flex min-h-0 flex-col">
          <div className="flex h-12 items-center gap-2 border-b px-4">
            <Icon name="search" className="opacity-50" />
            <Command.Input
              className="min-w-0 flex-1 bg-transparent text-sm outline-hidden placeholder:text-muted-foreground"
              placeholder={t.palette.placeholder}
              value={text}
              onValueChange={(next) => {
                setText(next);
                setAt(null);
              }}
            />
            <Kbd>Esc</Kbd>
          </div>
          <Command.List className="max-h-[24rem] scroll-py-1 overflow-x-hidden overflow-y-auto p-1">
            {groups.map((group, index) => (
              <Command.Group key={index} className="py-1 not-first:border-t">
                {group.map((entry) => (
                  <Command.Item
                    key={entry.id}
                    value={entry.id}
                    onSelect={() => run(entry)}
                    className="flex h-9 cursor-default items-center gap-3 rounded-md px-3 text-sm select-none data-[selected=true]:bg-accent data-[selected=true]:text-accent-foreground"
                  >
                    <Icon name={entry.icon} className="text-muted-foreground" />
                    <span className="truncate">{entry.label}</span>
                    {entry.about && <span className="min-w-0 flex-1 truncate text-xs text-muted-foreground">{entry.about}</span>}
                  </Command.Item>
                ))}
              </Command.Group>
            ))}
            {groups.length === 0 && <p className="py-6 text-center text-sm text-muted-foreground" role="status">{t.palette.nothing}</p>}
          </Command.List>
        </Command>
      </DialogContent>
    </Dialog>
  );
}
