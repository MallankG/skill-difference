import { useMemo, useState } from "react";
import { call, type Project, type Settings, type Target } from "../api.ts";
import { countBy } from "../lib/filter.ts";
import { Button, Choice, CopyButton, Empty, Field, Group, Head, Path, Section, Select, Switch, TextField } from "../parts/basics.tsx";
import { allowLogs } from "../parts/logs.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { skillHref } from "./skills.tsx";
import { PickAgentsDialog } from "../parts/agent-picker.tsx";
import { applySettings, ask, change, messageOf, start, TEXT_SIZES, useLoad, useStore } from "../store.ts";
import { LANGUAGES, t } from "../text/index.ts";

const REPOSITORY = "https://github.com/MallankG/skill-difference";

export function SettingsScreen() {
  const settings = useStore((state) => state.settings);
  const info = useStore((state) => state.info);
  const service = useLoad(() => call("service.status", {}), []);
  if (!settings) {
    return (
      <div className="scroll page narrow" data-scroll>
        <Empty title={t.common.couldNotLoad}><Button onClick={start}>{t.common.tryAgain}</Button></Empty>
      </div>
    );
  }
  const save = (part: Partial<Settings>) => change(async () => {
    applySettings(await call("settings.save", part));
    return null;
  }, []);
  const size = Object.hasOwn(TEXT_SIZES, String(settings.text_size)) ? String(settings.text_size) : "medium";
  const language = LANGUAGES.some((item) => item.id === settings.language) ? settings.language : "system";
  return (
    <div className="scroll page narrow" data-scroll>
      <Head title={t.nav.settings} />
      <Section title={t.settings.look}>
        <Group label={t.settings.theme}>
          <Choice label={t.settings.theme} value={settings.theme === "light" || settings.theme === "dark" ? settings.theme : "system"}
            onChange={(theme) => save({ theme })}
            options={(["system", "light", "dark"] as const).map((value) => ({ value, label: t.settings.themes[value] }))} />
        </Group>
        <Group label={t.settings.textSize}>
          <Choice label={t.settings.textSize} value={size} onChange={(text_size) => save({ text_size })}
            options={(["small", "medium", "large", "extra_large"] as const).map((value) => ({ value, label: t.settings.sizes[value] }))} />
        </Group>
        <Field label={t.settings.language}>
          {(id) => (
            <Select id={id} label={t.settings.language} value={language} onChange={(value) => save({ language: value })}
              options={[{ value: "system", label: t.settings.themes.system }, ...LANGUAGES.map((item) => ({ value: item.id, label: item.name }))]} />
          )}
        </Field>
      </Section>
      <Section title={t.folders.title}>
        <SavedText key={settings.library_path} label={t.folders.store} hint={t.folders.storeHint} value={settings.library_path} onSave={(library_path) => save({ library_path })} />
        <LookIn />
      </Section>
      <Section title={t.reads.title} about={t.reads.about}>
        <ul className="reads">
          {[t.reads.agents, t.reads.folders, t.reads.links, t.reads.mcp, t.reads.own].map((text) => <li key={text}>{text}</li>)}
        </ul>
        <p className="muted">{t.reads.turnOff}</p>
        <Switch on={settings.read_logs === true} label={t.logs.on} onChange={allowLogs} />
        <p className="hint">{t.logs.text}</p>
        <div><Button small icon="trash" onClick={forgetCounts}>{t.logs.forget}</Button></div>
      </Section>
      <Section title={t.nav.skills}>
        <Group label={t.settings.mode} hint={settings.mode === "link" ? t.picker.linkHint : t.picker.copyHint}>
          <Choice label={t.settings.mode} value={settings.mode} onChange={(mode) => save({ mode: mode as Settings["mode"] })}
            options={[{ value: "link", label: t.picker.link }, { value: "copy", label: t.picker.copy }]} />
        </Group>
        <Tags />
      </Section>
      <AgentSkill />
      <Section title={t.settings.automatic}>
        <Field label={t.settings.check}>
          {(id) => (
            <Select id={id} label={t.settings.check} value={String(settings.check_every_hours)} onChange={(value) => save({ check_every_hours: Number(value) })}
              options={[...new Set([0, 6, 24, 168, settings.check_every_hours])].sort((a, b) => a - b).map((hours) => ({ value: String(hours), label: t.settings.every(hours) }))} />
          )}
        </Field>
        <Switch on={settings.auto_update} label={t.settings.autoUpdate} onChange={(auto_update) => save({ auto_update })} />
        <Switch on={settings.auto_backup} label={t.settings.autoBackup} onChange={(auto_backup) => save({ auto_backup })} />
        {service.data?.supported && (
          <>
            <Switch on={service.data.on} label={t.settings.service} onChange={async (on) => {
              await change(async () => {
                await call("service.set", { on });
                return null;
              }, []);
              await service.reload();
            }} />
            <p className="hint">{t.settings.serviceHint}</p>
          </>
        )}
      </Section>
      <Section title={t.settings.thisComputer}>
        <SavedText plain label={t.settings.device} hint={t.settings.deviceHint} value={settings.device} onSave={(device) => save({ device })} />
        <SavedText label={t.settings.proxy} hint={t.settings.proxyHint} value={settings.proxy ?? ""} onSave={(proxy) => save({ proxy: proxy || null })} optional />
      </Section>
      {info && (
        <Section title={t.settings.about}>
          <dl className="facts">
            <div><dt>{t.settings.version}</dt><dd>{info.version}{info.latest_version && info.latest_version !== info.version && (
              <> <a href={`${REPOSITORY}/releases`} target="_blank" rel="noopener noreferrer">{t.settings.newVersion(info.latest_version)}</a></>
            )}</dd></div>
            <div><dt>{t.settings.data}</dt><dd><Path path={info.data_folder} /> <CopyButton text={info.data_folder} /></dd></div>
          </dl>
          <p className="muted">{t.settings.private}</p>
        </Section>
      )}
    </div>
  );
}

async function forgetCounts() {
  if (!(await ask({ title: t.logs.forget, text: t.logs.forgetText, action: t.logs.forget, danger: true }))) return;
  await change(async () => {
    await call("usage.forget", {});
    return { text: t.logs.forgot };
  }, ["skills", "unused"]);
}

/** Folders full of skills that belong to no agent. */
function LookIn() {
  const folders = useStore((state) => state.projects)?.filter((project) => project.kind === "linked") ?? [];
  const [path, setPath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const add = async () => {
    if (!path.trim()) return;
    setError(null);
    try {
      await call("projects.add", { path: path.trim(), kind: "linked" });
    } catch (failure) {
      return setError(messageOf(failure));
    }
    setPath("");
    await change(async () => ({ text: t.folders.added(path.trim()) }), ["projects", "skills"]);
  };
  const remove = (folder: Project) => change(async () => {
    await call("projects.remove", { id: folder.id });
    return {
      text: t.folders.removed(folder.path),
      undo: async () => void (await call("projects.add", { path: folder.path, kind: "linked", name: folder.name })),
    };
  }, ["projects", "skills"]);
  return (
    <Group label={t.folders.look} hint={t.folders.lookHint}>
      {folders.length > 0 && (
        <ul className="lines framed">
          {folders.map((folder) => (
            <li key={folder.id}>
              <div><Path path={folder.path} /> {folder.exists
                ? <span className="muted">{t.skills.count(folder.skills.length)}</span>
                : <span className="muted">{t.projects.missing}</span>}</div>
              <Button small kind="quiet" icon="close" label={t.projects.remove(folder.name)} onClick={() => remove(folder)} />
            </li>
          ))}
        </ul>
      )}
      <form className="saved-text" onSubmit={(event) => {
        event.preventDefault();
        void add();
      }}>
        <TextField mono label={t.projects.lookIn} placeholder={t.folders.placeholder} value={path} onInput={setPath} />
        <Button icon="plus" disabled={!path.trim()} onClick={add}>{t.folders.add}</Button>
      </form>
      {error && <p className="error" role="alert">{error}</p>}
    </Group>
  );
}

/** Lets an agent manage skills with our command. */
function AgentSkill() {
  const [open, setOpen] = useState(false);
  const installed = useStore((state) => state.byId.has("lib:manage-skills"));
  const install = (targets: Target[]) => change(async () => {
    await call("agent_skill.install", { targets });
    return { text: t.settings.agentSkillAdded(targets.length) };
  });
  return (
    <Section title={t.settings.agentSkill} about={t.settings.agentSkillText}>
      <div className="flex flex-wrap items-center gap-3">
        <Button onClick={() => setOpen(true)}>{t.settings.agentSkillAdd}</Button>
        {installed && <a href={skillHref("lib:manage-skills")}>{t.settings.agentSkillOpen}</a>}
      </div>
      {open && (
        <PickAgentsDialog noMode title={t.settings.agentSkillAdd} action={t.picker.addTo} onClose={() => setOpen(false)} onPick={install} />
      )}
    </Section>
  );
}

function SavedText(props: { label: string; hint: string; value: string; plain?: boolean; optional?: boolean; onSave: (value: string) => Promise<unknown> }) {
  const [text, setText] = useState(props.value);
  const changed = text.trim() !== props.value;
  return (
    <form className="saved-text" onSubmit={(event) => {
      event.preventDefault();
      if (changed && (text.trim() || props.optional)) void props.onSave(text.trim());
    }}>
      <TextField mono={!props.plain} label={props.label} hint={props.hint} value={text} onInput={setText} />
      {changed && <Button kind="main" disabled={!text.trim() && !props.optional} onClick={() => props.onSave(text.trim())}>{t.common.save}</Button>}
    </form>
  );
}

function Tags() {
  const skills = useStore((state) => state.skills) ?? [];
  const [renaming, setRenaming] = useState<string | null>(null);
  const tags = useMemo(() => [...countBy(skills, (skill) => skill.tags)].sort(([a], [b]) => a.localeCompare(b)), [skills]);
  const remove = (tag: string) => change(async () => {
    const ids = skills.filter((skill) => skill.tags.includes(tag)).map((skill) => skill.id);
    await call("tags.delete", { tag });
    return { text: t.settings.tagDeleted(tag), undo: async () => void (await call("skills.label", { ids, add_tags: [tag] })) };
  });
  return (
    <Group label={t.skills.yourTags}>
      {tags.length === 0 ? <p className="muted">{t.settings.noTags}</p> : (
        <ul className="lines framed">
          {tags.map(([tag, count]) => (
            <li key={tag}>
              <div><strong>{tag}</strong> <span className="muted">{t.skills.count(count)}</span></div>
              <span className="line-actions">
                <Button small label={t.settings.renameTag(tag)} onClick={() => setRenaming(tag)}>{t.common.rename}</Button>
                <Button small kind="quiet" icon="trash" label={t.settings.deleteTag(tag)} onClick={() => remove(tag)} />
              </span>
            </li>
          ))}
        </ul>
      )}
      {renaming !== null && <RenameTag tag={renaming} onClose={() => setRenaming(null)} />}
    </Group>
  );
}

function RenameTag({ tag, onClose }: { tag: string; onClose: () => void }) {
  const [to, setTo] = useState(tag);
  const [error, setError] = useState<string | null>(null);
  const save = async () => {
    if (!to.trim() || to.trim() === tag) return onClose();
    try {
      await call("tags.rename", { tag, to: to.trim() });
    } catch (failure) {
      return setError(messageOf(failure));
    }
    onClose();
    await change(async () => null);
  };
  return (
    <Dialog title={t.settings.renameTag(tag)} onClose={onClose} onSubmit={save} footer={
      <>
        <Button onClick={onClose}>{t.common.cancel}</Button>
        <Button kind="main" onClick={save}>{t.common.rename}</Button>
      </>
    }>
      <TextField autoFocus label={t.common.name} value={to} onInput={setTo} />
      {error && <p className="error" role="alert">{error}</p>}
    </Dialog>
  );
}
