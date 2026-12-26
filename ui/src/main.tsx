import { render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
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
      const typing = (event.target as HTMLElement).closest?.("input, textarea, select, dialog");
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
      <div class="app" key={language} inert={blocked} hidden={blocked}>
        <a class="skip" href="#main" onClick={(event) => {
          event.preventDefault();
          main.current?.focus();
        }}>{t.common.skip}</a>
        <header class="topbar">
          <button type="button" class="button quiet only-icon" aria-expanded={menu} aria-controls="nav" aria-label={t.common.menu} onClick={() => setMenu(!menu)}>
            <Icon name={menu ? "close" : "menu"} />
          </button>
          <Logo /><strong>Skill Difference</strong>
          <button type="button" class="button quiet only-icon" aria-label={t.palette.title} onClick={() => setState({ palette: true })}><Icon name="search" /></button>
        </header>
        <Navigation screen={screen} open={menu} onClose={() => setMenu(false)} />
        <main id="main" ref={main} tabIndex={-1}>
          <Screen parts={parts} />
        </main>
        <Palette />
      </div>
      <QuestionDialog />
      <Toasts />
      {blocked && <Blocked kind={connection} />}
    </>
  );
}

function Navigation({ screen, open, onClose }: { screen: string; open: boolean; onClose: () => void }) {
  const skills = useStore((state) => state.skills) ?? [];
  const updates = skills.filter(hasUpdate).length;
  const groups = [SCREENS.slice(0, 3), SCREENS.slice(3, 7), SCREENS.slice(7)];
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
  return (
    <>
      {open && <div class="shade" onClick={onClose} />}
      <nav id="nav" class={`nav${open ? " open" : ""}`} aria-label={t.common.menu} onKeyDown={(event) => event.key === "Escape" && onClose()}>
        <a class="brand" href="#/skills"><Logo /><span>Skill Difference</span></a>
        <button type="button" class="nav-search" onClick={() => setState({ palette: true })}>
          <Icon name="search" /><span>{t.palette.open}</span><kbd>{mac ? "⌘K" : "Ctrl K"}</kbd>
        </button>
        {groups.map((group, index) => (
          <ul key={index}>
            {group.map(([id, icon]) => (
              <li key={id}>
                <a href={`#/${id}`} aria-current={screen === id ? "page" : undefined} onClick={onClose}>
                  <Icon name={icon} />
                  <span>{t.nav[id]}</span>
                  {id === "skills" && updates > 0 && <span class="nav-mark" title={t.updates.found(updates)}>{updates}</span>}
                </a>
              </li>
            ))}
          </ul>
        ))}
      </nav>
    </>
  );
}

function Screen({ parts }: { parts: string[] }) {
  const [screen, second, third, ...rest] = parts;
  switch (screen) {
    case "cleanup": return <CleanupScreen part={second} />;
    case "install": return <InstallScreen />;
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
    <div class="blocked" role="alert">
      <Logo />
      <Empty title={kind === "locked" ? t.blocked.lockedTitle : t.blocked.stoppedTitle} text={kind === "locked" ? t.blocked.lockedText : t.blocked.stoppedText}>
        <code class="command">{command}</code>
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


document.documentElement.lang = setLanguage("system");
connect((connection) => {
  if (getState().connection !== connection) setState({ connection });
});
startRouter();
addEventListener("hashchange", () => {
  if (takeNewKey()) location.reload();
});
setState({ language: document.documentElement.lang });
render(<App />, document.getElementById("app")!);
void start();
