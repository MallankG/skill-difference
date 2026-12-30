// The agents on this computer, and what is really in each one.

import { useMemo, useState } from "react";
import { call, type AgentRow } from "../api.ts";
import { countBy, isBroken } from "../lib/filter.ts";
import { Button, CopyButton, Empty, Field, Head, Loading, MoveButtons, moved, Path, Section, Switch, TextField } from "../parts/basics.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { Icon } from "../parts/icons.tsx";
import { Mark, useCodes } from "../parts/marks.tsx";
import { go, href } from "../router.ts";
import { change, getState, messageOf, setState, useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { Badge } from "../ui/badge.tsx";
import { Input } from "../ui/input.tsx";
import { skillHref } from "./skills.tsx";

export function AgentsScreen({ id }: { id: string | undefined }) {
  const agents = useStore((state) => state.agents);
  const skills = useStore((state) => state.skills);
  const codes = useCodes();
  const [adding, setAdding] = useState(false);
  const [search, setSearch] = useState("");
  const counts = useMemo(() => countBy((skills ?? []).filter((skill) => !isBroken(skill)), (skill) => skill.agents), [skills]);
  if (agents === null) return <div className="scroll page" data-scroll><Loading /></div>;
  const chosen = agents.find((agent) => agent.id === id);
  if (id) return <AgentPage key={id} agent={chosen} />;

  const installed = agents.filter((agent) => agent.installed);
  const others = agents.filter((agent) => !agent.installed && agent.name.toLowerCase().includes(search.trim().toLowerCase()));
  const move = (index: number, by: number) => change(async () => {
    const next = [...moved(installed, index, by), ...agents.filter((agent) => !agent.installed)];
    setState({ agents: next, shown: next.filter((agent) => agent.installed && agent.enabled) });
    await call("agents.order", { ids: next.map((agent) => agent.id) });
    return null;
  }, ["agents"]);

  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.agents} about={t.agents.about}>
        <Button icon="plus" onClick={() => setAdding(true)}>{t.agents.addCustom}</Button>
      </Head>
      {installed.length === 0 ? <Empty title={t.agents.noneTitle} text={t.agents.noneText} /> : (
        <ul className="lines framed agent-list">
          {installed.map((agent, index) => (
            <li key={agent.id} className={agent.enabled ? "" : "is-off"}>
              <Mark code={codes.get(agent.id) ?? ""} state={agent.enabled ? "link" : "off"} />
              <div className="agent-main">
                <a href={href("agents", agent.id)}>{agent.name}</a>
                {agent.custom && <Badge variant="outline">{t.agents.custom}</Badge>}
                <Path path={agent.skills_dir} />
              </div>
              <span className="agent-count muted">{skills === null ? "…" : t.skills.count(counts.get(agent.id) ?? 0)}</span>
              <Badge className="agent-usage" variant={agent.usage === "none" ? "outline" : "secondary"}>{t.agents.usage[agent.usage]}</Badge>
              <Switch on={agent.enabled} hideLabel label={t.agents.show(agent.name)} title={t.agents.showHint} onChange={(on) => enable(agent, on)} />
              <MoveButtons name={agent.name} first={index === 0} last={index === installed.length - 1} move={(by) => move(index, by)} />
            </li>
          ))}
        </ul>
      )}
      <details className="others" open={installed.length === 0}>
        <summary><Icon name="next" /><h2>{t.agents.notFound(agents.length - installed.length)}</h2></summary>
        <p className="muted">{t.agents.notFoundText}</p>
        <Input className="max-w-xs" type="search" aria-label={t.agents.search} placeholder={t.agents.search} value={search}
          onChange={(event) => setSearch(event.currentTarget.value)} />
        <ul className="other-agents">
          {others.map((agent) => (
            <li key={agent.id}><a href={href("agents", agent.id)}>{agent.name}</a> <Path path={agent.skills_dir} /></li>
          ))}
        </ul>
      </details>
      {adding && <CustomAgentDialog onClose={() => setAdding(false)} />}
    </div>
  );
}

function enable(agent: AgentRow, on: boolean) {
  return change(async () => {
    await call("agents.save", { id: agent.id, enabled: on });
    return { text: on ? t.agents.shown(agent.name) : t.agents.hidden(agent.name) };
  }, ["agents", "skills"]);
}

function AgentPage({ agent }: { agent: AgentRow | undefined }) {
  const skills = useStore((state) => state.skills);
  const [editing, setEditing] = useState(false);
  const places = useMemo(() => (skills ?? []).flatMap((skill) =>
    skill.locations.filter((place) => agent && place.agents.includes(agent.id)).map((place) => ({ skill, place }))), [skills, agent]);
  if (!agent) {
    return (
      <div className="scroll page" data-scroll>
        <Empty title={t.agents.unknown}><Button onClick={() => go("agents")}>{t.agents.all}</Button></Empty>
      </div>
    );
  }
  const remove = () => change(async () => {
    await call("agents.delete", { id: agent.id });
    go("agents");
    return {
      text: t.agents.deleted(agent.name),
      undo: async () => {
        await call("agents.save", {
          id: agent.id, custom_name: agent.name, skills_dir: agent.skills_dir, project_dir: agent.project_dir, icon: agent.icon, enabled: agent.enabled,
        });
      },
    };
  }, ["agents", "skills"]);
  const byOrigin = (["global", "plugin", "project"] as const)
    .map((origin) => ({ origin, items: places.filter(({ place }) => place.origin === origin) }))
    .filter(({ items }) => items.length > 0);
  return (
    <div className="scroll page" data-scroll>
      <a className="crumb" href="#/agents"><Icon name="back" />{t.nav.agents}</a>
      <Head title={agent.name} about={agent.installed ? undefined : t.agents.notInstalled}>
        {agent.custom && <Button icon="trash" onClick={remove}>{t.agents.delete}</Button>}
        <Button onClick={() => setEditing(true)}>{t.agents.edit}</Button>
      </Head>
      <Section>
      <Switch on={agent.enabled} label={t.agents.show(agent.name)} onChange={(on) => enable(agent, on)} />
      <dl className="facts">
        <div><dt>{t.agents.skillsFolder}</dt><dd><Path path={agent.skills_dir} /> <CopyButton text={agent.skills_dir} /></dd></div>
        <div><dt>{t.agents.projectFolder}</dt><dd>{agent.project_dir ? <Path path={agent.project_dir} /> : <span className="muted">{t.agents.noProjectFolder}</span>}</dd></div>
        {agent.also_reads.length > 0 && (
          <div><dt>{t.agents.alsoReads}</dt><dd>{agent.also_reads.map((path) => <Path key={path} path={path} />)}</dd></div>
        )}
        <div><dt>{t.nav.usage}</dt><dd>{t.agents.usage[agent.usage]}</dd></div>
        {agent.mcp && <div><dt>MCP</dt><dd><a href={href("mcp", agent.id)}>{t.agents.seeMcp}</a></dd></div>}
      </dl>
      </Section>
      {skills === null ? <Loading /> : byOrigin.length === 0 ? (
        <Empty title={t.agents.emptyTitle(agent.name)} text={t.agents.emptyText}>
          <Button onClick={() => go("skills")}>{t.nav.skills}</Button>
        </Empty>
      ) : byOrigin.map(({ origin, items }) => (
        <Section key={origin} flush title={<>{t.agents.origins[origin]} <span className="count">{items.length}</span></>}>
          <ul className="lines">
            {items.map(({ skill, place }) => (
              <li key={place.path}>
                <div>
                  <a href={skillHref(skill.id)}><strong>{skill.name}</strong></a>
                  <Path path={place.path} />
                </div>
                <Badge variant={place.is_link ? "success" : "secondary"}>{origin === "plugin" ? t.presence.plugin : place.is_link ? t.presence.link : t.presence.copy}</Badge>
              </li>
            ))}
          </ul>
        </Section>
      ))}
      {editing && <EditAgentDialog agent={agent} onClose={() => setEditing(false)} />}
    </div>
  );
}

function EditAgentDialog({ agent, onClose }: { agent: AgentRow; onClose: () => void }) {
  const [name, setName] = useState(agent.name);
  const [icon, setIcon] = useState(agent.icon ?? "");
  const [skillsDir, setSkillsDir] = useState(agent.skills_dir);
  const [projectDir, setProjectDir] = useState(agent.project_dir ?? "");
  const [error, setError] = useState<string | null>(null);
  const fallback = agent.default_skills_dir;
  const save = async () => {
    try {
      await call("agents.save", {
        id: agent.id,
        ...(agent.custom && name.trim() !== agent.name ? { custom_name: name.trim() } : {}),
        ...(icon.trim() !== (agent.icon ?? "") ? { icon: icon.trim() || null } : {}),
        ...(skillsDir.trim() !== agent.skills_dir ? { skills_dir: skillsDir.trim() === fallback ? null : skillsDir.trim() || null } : {}),
        ...(projectDir.trim() !== (agent.project_dir ?? "") ? { project_dir: projectDir.trim() || null } : {}),
      });
    } catch (failure) {
      return setError(messageOf(failure));
    }
    onClose();
    await change(async () => ({ text: t.agents.saved(agent.name) }), ["agents", "skills"]);
  };
  return (
    <Dialog
      title={agent.name}
      onClose={onClose}
      onSubmit={save}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" onClick={save}>{t.common.save}</Button>
        </>
      }
    >
      {agent.custom && <TextField label={t.common.name} value={name} onInput={setName} />}
      <TextField mono label={t.agents.skillsFolder} value={skillsDir} onInput={setSkillsDir}
        hint={fallback && fallback !== skillsDir ? (
          <Button small kind="quiet" onClick={() => setSkillsDir(fallback)}>{t.agents.useDefault(fallback)}</Button>
        ) : undefined} />
      <TextField mono label={t.agents.projectFolder} hint={t.agents.projectFolderHint} value={projectDir} onInput={setProjectDir} />
      <Field label={t.agents.code} hint={t.agents.codeHint}>
        {(id, hint) => <Input id={id} aria-describedby={hint} className="w-16" maxLength={2} value={icon} onChange={(event) => setIcon(event.currentTarget.value)} />}
      </Field>
      {error && <p className="error" role="alert">{error}</p>}
    </Dialog>
  );
}

function CustomAgentDialog({ onClose }: { onClose: () => void }) {
  const [name, setName] = useState("");
  const [skillsDir, setSkillsDir] = useState("");
  const [projectDir, setProjectDir] = useState("");
  const [error, setError] = useState<string | null>(null);
  const save = async () => {
    if (!name.trim() || !skillsDir.trim()) return setError(t.agents.needsBoth);
    const base = name.trim().toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "agent";
    const taken = new Set(getState().agents?.map((agent) => agent.id));
    let id = base;
    for (let n = 2; taken.has(id); n += 1) id = `${base}-${n}`;
    try {
      await call("agents.save", {
        id, custom_name: name.trim(), skills_dir: skillsDir.trim(), project_dir: projectDir.trim() || null, enabled: true,
      });
    } catch (failure) {
      return setError(messageOf(failure));
    }
    onClose();
    await change(async () => ({ text: t.agents.added(name.trim()) }), ["agents", "skills"]);
  };
  return (
    <Dialog
      title={t.agents.addCustom}
      onClose={onClose}
      onSubmit={save}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" onClick={save}>{t.agents.add}</Button>
        </>
      }
    >
      <p>{t.agents.customText}</p>
      <TextField autoFocus required label={t.common.name} value={name} onInput={setName} />
      <TextField mono required label={t.agents.skillsFolder} placeholder="~/.my-agent/skills" value={skillsDir} onInput={setSkillsDir} />
      <TextField mono label={t.agents.projectFolder} hint={t.agents.projectFolderHint} placeholder=".my-agent/skills" value={projectDir} onInput={setProjectDir} />
      {error && <p className="error" role="alert">{error}</p>}
    </Dialog>
  );
}
