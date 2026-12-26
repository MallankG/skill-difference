// Presets: named sets of skills that are added or removed together.

import { useMemo, useState } from "react";
import { adopt, canChange } from "../actions.ts";
import { call, type Preset } from "../api.ts";
import { PickAgentsDialog } from "../parts/agent-picker.tsx";
import { Button, Check, Empty, Head, Loading, MoveButtons, moved, Section, TextField } from "../parts/basics.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { Menu } from "../parts/menu.tsx";
import { change, messageOf, reload, setState, useStore, withConfirm } from "../store.ts";
import { t } from "../text/index.ts";
import { skillHref } from "./skills.tsx";

type Open = { kind: "edit"; preset: Preset | null } | { kind: "add" | "remove"; preset: Preset } | null;

export function PresetsScreen() {
  const presets = useStore((state) => state.presets);
  const skills = useStore((state) => state.skills) ?? [];
  const [open, setOpen] = useState<Open>(null);
  const names = useMemo(() => new Map(skills.flatMap((skill) => (skill.slug ? [[skill.slug, skill] as const] : []))), [skills]);
  const close = () => setOpen(null);
  const remove = (preset: Preset) => change(async () => {
    await call("presets.delete", { id: preset.id });
    return {
      text: t.presets.deleted(preset.name),
      undo: async () => {
        await call("presets.save", { name: preset.name, description: preset.description, icon: preset.icon, slugs: preset.slugs });
      },
    };
  }, ["presets", "skills"]);
  const move = (index: number, by: number) => change(async () => {
    const next = moved(presets ?? [], index, by);
    setState({ presets: next });
    await call("presets.order", { ids: next.map((preset) => preset.id) });
    return null;
  }, ["presets"]);

  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.presets} about={t.presets.about}>
        <Button kind="main" icon="plus" onClick={() => setOpen({ kind: "edit", preset: null })}>{t.presets.create}</Button>
      </Head>
      {presets === null ? <Loading /> : presets.length === 0 ? (
        <Empty title={t.presets.noneTitle} text={t.presets.noneText} />
      ) : (
        <ul className="cards">
          {presets.map((preset, index) => (
            <li key={preset.id}>
              <Section
                title={<>{preset.icon && <span className="mr-1.5" aria-hidden="true">{preset.icon}</span>}{preset.name}</>}
                about={preset.description || undefined}
                actions={<>
                  <Button small icon="plus" onClick={() => setOpen({ kind: "add", preset })}>{t.skills.addToAgents}</Button>
                  <MoveButtons name={preset.name} first={index === 0} last={index === presets.length - 1} move={(by) => move(index, by)} />
                  <Menu small label={t.presets.actions(preset.name)} items={[
                    { label: t.common.edit, run: () => setOpen({ kind: "edit", preset }) },
                    { label: t.presets.removeFrom, run: () => setOpen({ kind: "remove", preset }) },
                    { label: t.common.delete, danger: true, icon: "trash", run: () => remove(preset) },
                  ]} />
                </>}
              >
              {preset.slugs.length === 0 ? <p className="muted">{t.presets.empty}</p> : (
                <ul className="chips">
                  {preset.slugs.map((slug) => {
                    const skill = names.get(slug);
                    return <li key={slug}>{skill ? <a href={skillHref(skill.id)}>{skill.name}</a> : slug}</li>;
                  })}
                </ul>
              )}
              </Section>
            </li>
          ))}
        </ul>
      )}
      {open?.kind === "edit" && <EditPreset preset={open.preset} onClose={close} />}
      {open?.kind === "add" && (
        <PickAgentsDialog title={t.presets.addTitle(open.preset.name)} action={t.picker.addTo} onClose={close}
          onPick={(targets, mode) => change(async () => {
            await call("presets.add_to", { id: open.preset.id, targets, ...(mode ? { mode } : {}) });
            return { text: t.skills.added(open.preset.slugs.length, "", targets.length) };
          }, ["skills", "projects"])} />
      )}
      {open?.kind === "remove" && (
        <PickAgentsDialog danger noMode title={t.presets.removeTitle(open.preset.name)} action={t.picker.removeFrom} onClose={close}
          onPick={(targets) => change(async () => {
            const result = await withConfirm(t.skills.removeFrom, (confirm) =>
              call("presets.remove_from", { id: open.preset.id, targets, ...confirm }));
            return result && { text: t.presets.removed(open.preset.name), undo: result.undo_ids };
          }, ["skills", "projects"])} />
      )}
    </div>
  );
}

function EditPreset({ preset, onClose }: { preset: Preset | null; onClose: () => void }) {
  const skills = useStore((state) => state.skills) ?? [];
  const selected = useStore((state) => state.selected);
  const [name, setName] = useState(preset?.name ?? "");
  const [about, setAbout] = useState(preset?.description ?? "");
  const [search, setSearch] = useState("");
  const [error, setError] = useState<string | null>(null);
  // A new preset starts with whatever is selected in the skill list.
  const [chosen, setChosen] = useState<ReadonlySet<string>>(() => new Set(preset
    ? skills.filter((skill) => skill.slug && preset.slugs.includes(skill.slug)).map((skill) => skill.id)
    : skills.filter((skill) => selected.has(skill.id) && canChange(skill)).map((skill) => skill.id)));
  const usable = skills.filter((skill) => canChange(skill) && !skill.off_id);
  const words = search.trim().toLowerCase();
  const visible = usable.filter((skill) => skill.name.toLowerCase().includes(words));
  const outside = [...chosen].some((id) => id.startsWith("disk:"));
  const save = async () => {
    if (!name.trim()) return setError(t.presets.needsName);
    try {
      const slugs: string[] = [];
      for (const id of chosen) {
        const slug = skills.find((skill) => skill.id === id)?.slug;
        slugs.push(slug ?? (await adopt(id)).replace(/^lib:/, ""));
      }
      const kept = preset?.slugs.filter((slug) => slugs.includes(slug)) ?? [];
      await call("presets.save", {
        ...(preset ? { id: preset.id, icon: preset.icon } : {}),
        name: name.trim(),
        description: about.trim(),
        slugs: [...kept, ...slugs.filter((slug) => !kept.includes(slug))],
      });
    } catch (failure) {
      return setError(messageOf(failure));
    }
    onClose();
    await reload("presets", "skills");
  };
  return (
    <Dialog
      wide
      title={preset ? t.presets.editTitle : t.presets.create}
      onClose={onClose}
      onSubmit={save}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" onClick={save}>{t.presets.save(chosen.size)}</Button>
        </>
      }
    >
      <TextField autoFocus required label={t.common.name} value={name} onInput={setName} />
      <TextField label={t.presets.description} value={about} onInput={setAbout} />
      <TextField label={t.presets.pick} placeholder={t.skills.search} value={search} onInput={setSearch} />
      <div className="pick-list" tabIndex={0} role="group" aria-label={t.presets.pick}>
        {visible.slice(0, 200).map((skill) => (
          <Check key={skill.id} on={chosen.has(skill.id)} label={skill.name} onChange={(on) => {
            const next = new Set(chosen);
            if (on) next.add(skill.id);
            else next.delete(skill.id);
            setChosen(next);
          }} />
        ))}
        {visible.length > 200 && <p className="muted">{t.presets.searchMore}</p>}
        {visible.length === 0 && <p className="muted">{t.skills.noMatchTitle}</p>}
      </div>
      {outside && <p className="hint">{t.skills.adoptFirst}</p>}
      {error && <p className="error" role="alert">{error}</p>}
    </Dialog>
  );
}
