import { useMemo, useState } from "preact/hooks";
import { call, type Settings, type Target } from "../api.ts";
import { countBy } from "../lib/filter.ts";
import { Button, Choice, CopyButton, Empty, Field, Head, Path, Select, Switch, TextField } from "../parts/basics.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { skillHref } from "./skills.tsx";
import { PickAgentsDialog } from "../parts/agent-picker.tsx";
import { applySettings, change, messageOf, start, TEXT_SIZES, useLoad, useStore } from "../store.ts";
import { LANGUAGES, t } from "../text/index.ts";

const REPOSITORY = "https://github.com/MallankG/skill-difference";

export function SettingsScreen() {
  const settings = useStore((state) => state.settings);
  const info = useStore((state) => state.info);
  const service = useLoad(() => call("service.status", {}), []);
  if (!settings) {
    return (
      <div class="scroll page narrow" data-scroll>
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
    <div class="scroll page narrow" data-scroll>
      <Head title={t.nav.settings} />
      <section class="block settings">
        <h2>{t.settings.look}</h2>
        <Row label={t.settings.theme}>
          <Choice label={t.settings.theme} value={settings.theme === "light" || settings.theme === "dark" ? settings.theme : "system"}
            onChange={(theme) => save({ theme })}
            options={(["system", "light", "dark"] as const).map((value) => ({ value, label: t.settings.themes[value] }))} />
        </Row>
        <Row label={t.settings.textSize}>
          <Choice label={t.settings.textSize} value={size} onChange={(text_size) => save({ text_size })}
            options={(["small", "medium", "large", "extra_large"] as const).map((value) => ({ value, label: t.settings.sizes[value] }))} />
        </Row>
        <Field label={t.settings.language}>
          {(id) => (
            <Select id={id} label={t.settings.language} value={language} onChange={(value) => save({ language: value })}
              options={[{ value: "system", label: t.settings.themes.system }, ...LANGUAGES.map((item) => ({ value: item.id, label: item.name }))]} />
          )}
        </Field>
      </section>
      <section class="block settings">
        <h2>{t.nav.skills}</h2>
        <Row label={t.settings.mode} hint={settings.mode === "link" ? t.picker.linkHint : t.picker.copyHint}>
          <Choice label={t.settings.mode} value={settings.mode} onChange={(mode) => save({ mode: mode as Settings["mode"] })}
            options={[{ value: "link", label: t.picker.link }, { value: "copy", label: t.picker.copy }]} />
        </Row>
        <SavedText label={t.settings.library} hint={t.settings.libraryHint} value={settings.library_path} onSave={(library_path) => save({ library_path })} />
        <Tags />
      </section>
      <AgentSkill />
      <section class="block settings">
        <h2>{t.settings.automatic}</h2>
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
            <p class="hint">{t.settings.serviceHint}</p>
          </>
        )}
      </section>
      <section class="block settings">
        <h2>{t.settings.thisComputer}</h2>
        <SavedText plain label={t.settings.device} hint={t.settings.deviceHint} value={settings.device} onSave={(device) => save({ device })} />
        <SavedText label={t.settings.proxy} hint={t.settings.proxyHint} value={settings.proxy ?? ""} onSave={(proxy) => save({ proxy: proxy || null })} optional />
      </section>
      {info && (
        <section class="block settings">
          <h2>{t.settings.about}</h2>
          <dl class="facts">
            <div><dt>{t.settings.version}</dt><dd>{info.version}{info.latest_version && info.latest_version !== info.version && (
              <> <a href={`${REPOSITORY}/releases`} target="_blank" rel="noopener noreferrer">{t.settings.newVersion(info.latest_version)}</a></>
            )}</dd></div>
            <div><dt>{t.settings.data}</dt><dd><Path path={info.data_folder} /> <CopyButton text={info.data_folder} /></dd></div>
          </dl>
          <p class="muted">{t.settings.private}</p>
        </section>
      )}
    </div>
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
    <section class="block settings">
      <h2>{t.settings.agentSkill}</h2>
      <p class="muted">{t.settings.agentSkillText}</p>
      <div class="empty-actions">
        <Button onClick={() => setOpen(true)}>{t.settings.agentSkillAdd}</Button>
        {installed && <a href={skillHref("lib:manage-skills")}>{t.settings.agentSkillOpen}</a>}
      </div>
      {open && (
        <PickAgentsDialog noMode title={t.settings.agentSkillAdd} action={t.picker.addTo} onClose={() => setOpen(false)} onPick={install} />
      )}
    </section>
  );
}

function Row(props: { label: string; hint?: string; children: preact.ComponentChildren }) {
  return (
    <div class="field">
      <span class="field-label">{props.label}</span>
      {props.children}
      {props.hint && <p class="hint">{props.hint}</p>}
    </div>
  );
}

function SavedText(props: { label: string; hint: string; value: string; plain?: boolean; optional?: boolean; onSave: (value: string) => Promise<unknown> }) {
  const [text, setText] = useState(props.value);
  const changed = text.trim() !== props.value;
  return (
    <form class="saved-text" onSubmit={(event) => {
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
    <div class="field">
      <span class="field-label">{t.skills.yourTags}</span>
      {tags.length === 0 ? <p class="muted">{t.settings.noTags}</p> : (
        <ul class="lines">
          {tags.map(([tag, count]) => (
            <li key={tag}>
              <div><strong>{tag}</strong> <span class="muted">{t.skills.count(count)}</span></div>
              <span class="line-actions">
                <Button small label={t.settings.renameTag(tag)} onClick={() => setRenaming(tag)}>{t.common.rename}</Button>
                <Button small kind="quiet" icon="trash" label={t.settings.deleteTag(tag)} onClick={() => remove(tag)} />
              </span>
            </li>
          ))}
        </ul>
      )}
      {renaming !== null && <RenameTag tag={renaming} onClose={() => setRenaming(null)} />}
    </div>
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
      {error && <p class="error" role="alert">{error}</p>}
    </Dialog>
  );
}
