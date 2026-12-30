import { setNonce } from "get-nonce";
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { call, connect, takeNewKey } from "./api.ts";
import { hasUpdate } from "./lib/filter.ts";
import { Palette, SCREENS } from "./palette.tsx";
import { Button, CopyButton, Empty } from "./parts/basics.tsx";
import { QuestionDialog, Toasts } from "./parts/dialog.tsx";
import { Icon, Logo } from "./parts/icons.tsx";
import { startRouter, useRoute } from "./router.ts";
import { AgentsScreen } from "./screens/agents.tsx";
import { BackupScreen } from "./screens/backup.tsx";
import { CleanupScreen } from "./screens/cleanup.tsx";
import { DiscoverScreen } from "./screens/discover.tsx";
import { InstallScreen } from "./screens/install.tsx";
import { McpScreen } from "./screens/mcp.tsx";
import { PresetsScreen } from "./screens/presets.tsx";
import { ProjectsScreen } from "./screens/projects.tsx";
import { SettingsScreen } from "./screens/settings.tsx";
import { SkillsScreen } from "./screens/skills.tsx";
import { TrashScreen } from "./screens/trash.tsx";
import { UsageScreen } from "./screens/usage.tsx";
import { getState, reload, setState, start, useStore } from "./store.ts";
import { setLanguage, t } from "./text/index.ts";
import { Dialog, DialogTitle, SheetContent } from "./ui/dialog.tsx";
import { Badge } from "./ui/badge.tsx";
import { Kbd } from "./ui/input.tsx";
import { OWN_KEYS } from "./lib/utils.ts";
import "./css/app.css";

function App() {
  const connection = useStore((state) => state.connection);
  const language = useStore((state) => state.language);
  const [menu, setMenu] = useState(false);
  const parts = useRoute();
  const main = useRef<HTMLElement>(null);
  const screen = parts[0] ?? "skills";
  const first = useRef(true);

  useEffect(() => {
    setMenu(false);
    document.title = `${(t.nav as Record<string, string>)[screen] ?? t.nav.skills} · Skill Difference`;
    // After moving to another screen, a screen reader starts at its title.
    // Someone who is already typing there is left alone.
    if (!first.current && !main.current?.contains(document.activeElement)) main.current?.querySelector<HTMLElement>("h1")?.focus({ preventScroll: true });
    first.current = false;
  }, [screen, language]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        if (!getState().question) setState({ palette: !getState().palette });
        return;
      }
      const typing = (event.target as HTMLElement).closest?.(OWN_KEYS);
      if (event.key === "/" && !typing && !event.ctrlKey && !event.metaKey && !event.altKey) {
        event.preventDefault();
        if (location.hash !== "#/skills" && !document.getElementById("skill-search")) location.hash = "#/skills";
        const focus = () => {
          const field = document.getElementById("skill-search") as HTMLInputElement | null;
          field?.focus();
          field?.select();
          return field !== null;
        };
        // From another screen, the field is there a moment later.
        if (!focus()) requestAnimationFrame(() => setTimeout(focus));
      }
    };
    let last = Date.now();
    const onFocus = () => {
      // Skills can change while the person is in an editor or a terminal.
      if (Date.now() - last < 10_000 || getState().connection !== "ok") return;
      last = Date.now();
      void reload("skills", "agents");
    };
    addEventListener("keydown", onKeyDown);
    addEventListener("focus", onFocus);
    return () => {
      removeEventListener("keydown", onKeyDown);
      removeEventListener("focus", onFocus);
    };
  }, []);

  const blocked = connection !== "ok";
  return (
    <>
      <div className="app" key={language} inert={blocked} hidden={blocked}>
        <a className="skip" href="#main" onClick={(event) => {
          event.preventDefault();
          main.current?.focus();
        }}>{t.common.skip}</a>
        <header className="topbar">
          <Button kind="quiet" icon="menu" aria-expanded={menu} label={t.common.menu} onClick={() => setMenu(true)} />
          <strong>Skill Difference</strong>
          <Button kind="quiet" icon="search" label={t.palette.title} onClick={() => setState({ palette: true })} />
        </header>
        <aside className="sidebar"><Navigation screen={screen} /></aside>
        <main id="main" ref={main} tabIndex={-1}>
          <Screen parts={parts} />
        </main>
        <Dialog open={menu} onOpenChange={setMenu}>
          <SheetContent aria-describedby={undefined}>
            <DialogTitle className="sr-only">{t.common.menu}</DialogTitle>
            <Navigation screen={screen} onChoose={() => setMenu(false)} />
          </SheetContent>
        </Dialog>
        <Palette />
        <QuestionDialog />
        <Toasts />
        <div id="layer" />
      </div>
      {blocked && <Blocked kind={connection} />}
    </>
  );
}

function Navigation({ screen, onChoose }: { screen: string; onChoose?: () => void }) {
  const skills = useStore((state) => state.skills) ?? [];
  const version = useStore((state) => state.info?.version);
  const updates = skills.filter(hasUpdate).length;
  const groups = [SCREENS.slice(0, 4), SCREENS.slice(4, 8), SCREENS.slice(8)];
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  return (
    <nav className="flex h-full flex-col gap-1 overflow-y-auto p-3" aria-label={t.common.menu}>
      <a className="flex items-center gap-2.5 rounded-md p-1.5 text-foreground no-underline outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50" href="#/skills" onClick={onChoose}>
        <Logo />
        <span className="grid leading-tight">
          <span className="text-sm font-semibold">Skill Difference</span>
          {version && <span className="text-xs text-muted-foreground">v{version}</span>}
        </span>
      </a>
      <button
        type="button"
        className="mt-1 mb-2 flex h-8 shrink-0 items-center gap-2 rounded-md border bg-background px-2 text-sm text-muted-foreground shadow-xs outline-none hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50 dark:bg-input/30"
        onClick={() => {
          onChoose?.();
          setState({ palette: true });
        }}
      >
        <Icon name="search" /><span className="flex-1 text-left">{t.palette.open}</span><Kbd>{mac ? "⌘K" : "Ctrl K"}</Kbd>
      </button>
      {groups.map((group, index) => (
        <ul key={index} className="grid gap-0.5 py-2 not-first-of-type:border-t">
          {group.map(([id, icon]) => (
            <li key={id}>
              <a className="nav-link" href={`#/${id}`} aria-current={screen === id ? "page" : undefined} onClick={onChoose}>
                <Icon name={icon} />
                <span className="truncate">{t.nav[id]}</span>
                {id === "skills" && updates > 0 && <Badge variant="success" className="ml-auto px-1.5 tabular-nums" title={t.updates.found(updates)}>{updates}</Badge>}
              </a>
            </li>
          ))}
        </ul>
      ))}
    </nav>
  );
}

function Screen({ parts }: { parts: string[] }) {
  const [screen, second, third, ...rest] = parts;
  switch (screen) {
    case "cleanup": return <CleanupScreen part={second} />;
    case "discover": return <DiscoverScreen useCase={second} />;
    case "install": return <InstallScreen key={`${second} ${third}`} project={second === "ideas" ? third : undefined} from={second === "look" ? third : undefined} />;
    case "agents": return <AgentsScreen id={second} />;
    case "presets": return <PresetsScreen />;
    case "projects": return <ProjectsScreen />;
    case "usage": return <UsageScreen />;
    case "mcp": return <McpScreen agent={second} />;
    case "trash": return <TrashScreen part={second} />;
    case "backup": return <BackupScreen />;
    case "settings": return <SettingsScreen />;
    default: return <SkillsScreen open={screen === "skills" ? second : undefined} tab={third} rest={rest} />;
  }
}

/** Unsaved work stays behind this, so nothing typed is lost. */
function Blocked({ kind }: { kind: "locked" | "stopped" }) {
  const command = "skill-difference";
  return (
    <div className="blocked" role="alert">
      <Logo />
      <Empty title={kind === "locked" ? t.blocked.lockedTitle : t.blocked.stoppedTitle} text={kind === "locked" ? t.blocked.lockedText : t.blocked.stoppedText}>
        <code className="command">{command}</code>
        <CopyButton text={command} />
        <Button onClick={again}>{t.common.tryAgain}</Button>
      </Empty>
    </div>
  );
}

async function again() {
  await call("app.info", {}).catch(() => null);
  if (getState().connection === "ok") await start();
}


// Radix adds a few styles of its own. The server allows them by this number.
setNonce(document.querySelector<HTMLMetaElement>("meta[name=style-nonce]")?.content ?? "");
document.documentElement.lang = setLanguage("system");
connect((connection) => {
  if (getState().connection !== connection) setState({ connection });
});
startRouter();
addEventListener("hashchange", () => {
  if (takeNewKey()) location.reload();
});
setState({ language: document.documentElement.lang });
createRoot(document.getElementById("app")!).render(<App />);
void start();
