// Chooses agents, for this whole computer or for one project.

import { useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import type { Mode, Target } from "../api.ts";
import { useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { Button, Check, Choice, Field, Select } from "./basics.tsx";
import { Dialog } from "./dialog.tsx";
import { Mark, useCodes } from "./marks.tsx";

const REMEMBER = "skill-difference-agents";

export type Picked = { agents: string[]; project: string; mode: Mode | null };

function remembered(): string[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(REMEMBER) ?? "[]");
    return Array.isArray(value) ? value.filter((id) => typeof id === "string") : [];
  } catch {
    return [];
  }
}

export function usePicked() {
  const shown = useStore((state) => state.shown);
  const [picked, setPicked] = useState<Picked>({ agents: remembered(), project: "", mode: null });
  const agents = picked.agents.filter((id) => shown.some((agent) => agent.id === id));
  const targets: Target[] = agents.map((agent_id) =>
    picked.project ? { agent_id, project_id: picked.project } : { agent_id });
  const remember = () => localStorage.setItem(REMEMBER, JSON.stringify(agents));
  return { picked: { ...picked, agents }, setPicked, targets, remember };
}

export function AgentPicker(props: { picked: Picked; onChange: (picked: Picked) => void; noMode?: boolean }) {
  const { picked, onChange } = props;
  const shown = useStore((state) => state.shown);
  const projects = useStore((state) => state.projects) ?? [];
  const mode = useStore((state) => state.settings?.mode) ?? "link";
  const codes = useCodes();
  const project = projects.find((item) => item.id === picked.project);
  // Some agents have no known folder inside projects.
  const usable = picked.project ? shown.filter((agent) => agent.project_dir !== null) : shown;
  const all = usable.length > 0 && usable.every((agent) => picked.agents.includes(agent.id));
  if (shown.length === 0) return <p class="muted">{t.agents.noneInstalled}</p>;
  return (
    <div class="picker">
      <fieldset>
        <legend>{t.picker.agents}</legend>
        <Check
          on={all}
          some={picked.agents.length > 0}
          label={t.picker.all}
          onChange={(on) => onChange({ ...picked, agents: on ? usable.map((agent) => agent.id) : [] })}
        />
        <div class="picker-agents">
          {usable.map((agent) => {
            const on = picked.agents.includes(agent.id);
            return (
              <Check
                key={agent.id}
                on={on}
                label={<><Mark code={codes.get(agent.id) ?? ""} state={on ? "link" : "copy"} /> {agent.name}</>}
                onChange={(next) => onChange({
                  ...picked,
                  agents: next ? [...picked.agents, agent.id] : picked.agents.filter((id) => id !== agent.id),
                })}
              />
            );
          })}
        </div>
      </fieldset>
      {projects.length > 0 && (
        <Field label={t.picker.where} hint={project ? project.path : undefined}>
          {(id) => (
            <Select
              id={id}
              label={t.picker.where}
              value={picked.project}
              options={[
                { value: "", label: t.picker.everywhere },
                ...projects.filter((item) => item.exists).map((item) => ({ value: item.id, label: item.name })),
              ]}
              onChange={(next) => onChange({ ...picked, project: next })}
            />
          )}
        </Field>
      )}
      {!props.noMode && (
        <div class="field">
          <span class="field-label">{t.picker.how}</span>
          <Choice
            label={t.picker.how}
            value={picked.mode ?? mode}
            options={[{ value: "link", label: t.picker.link }, { value: "copy", label: t.picker.copy }]}
            onChange={(next) => onChange({ ...picked, mode: next as Mode })}
          />
          <p class="hint">{(picked.mode ?? mode) === "link" ? t.picker.linkHint : t.picker.copyHint}</p>
        </div>
      )}
    </div>
  );
}

export function PickAgentsDialog(props: {
  title: string;
  action: (agents: number) => string;
  children?: ComponentChildren;
  danger?: boolean;
  noMode?: boolean;
  onClose: () => void;
  onPick: (targets: Target[], mode: Mode | undefined) => Promise<unknown>;
}) {
  const { picked, setPicked, targets, remember } = usePicked();
  return (
    <Dialog
      title={props.title}
      onClose={props.onClose}
      footer={
        <>
          <Button onClick={props.onClose}>{t.common.cancel}</Button>
          <Button
            kind={props.danger ? "danger" : "main"}
            disabled={targets.length === 0}
            onClick={async () => {
              remember();
              props.onClose();
              await props.onPick(targets, picked.mode ?? undefined);
            }}
          >
            {targets.length === 0 ? t.picker.chooseAgents : props.action(targets.length)}
          </Button>
        </>
      }
    >
      {props.children}
      <AgentPicker picked={picked} onChange={setPicked} noMode={props.noMode} />
    </Dialog>
  );
}
