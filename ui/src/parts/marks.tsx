// The row of agent marks: one square per agent, always in the same order, so
// the eye can compare skills down the list.

import { useMemo } from "preact/hooks";
import type { AgentRow, SkillRow } from "../api.ts";
import { agentCodes, presenceOf, type Presence } from "../lib/presence.ts";
import { useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { Popover } from "./menu.tsx";

export function useCodes(): Map<string, string> {
  const agents = useStore((state) => state.agents);
  const shown = useStore((state) => state.shown);
  return useMemo(() => {
    // Agents that are shown get the first pick of letters.
    const rest = (agents ?? []).filter((agent) => !shown.includes(agent));
    return agentCodes([...shown, ...rest]);
  }, [agents, shown]);
}

export function Mark({ code, state, title }: { code: string; state: Presence; title?: string }) {
  return <span class={`mark ${state}`} title={title} aria-hidden="true"><b>{code}</b></span>;
}

export function Marks({ skill, agents, codes }: { skill: SkillRow; agents: AgentRow[]; codes: Map<string, string> }) {
  const byName = useStore((state) => state.byName);
  const states = agents.map((agent) => [agent, presenceOf(skill, agent.id, byName)] as const);
  const spoken = states
    .filter(([, state]) => state !== "absent")
    .map(([agent, state]) => `${agent.name}: ${t.presence[state]}`)
    .join(". ");
  return (
    <span class="marks">
      <span class="hidden-text">{spoken || t.presence.nowhere}</span>
      {states.map(([agent, state]) => (
        <Mark key={agent.id} code={codes.get(agent.id) ?? ""} state={state} title={`${agent.name}: ${t.presence[state]}`} />
      ))}
    </span>
  );
}

/** The agents' letters above the marks. */
export function MarkHeads({ agents, codes }: { agents: AgentRow[]; codes: Map<string, string> }) {
  return (
    <span class="marks heads">
      {agents.map((agent) => <abbr key={agent.id} title={agent.name}>{codes.get(agent.id)}</abbr>)}
    </span>
  );
}

const LEGEND: Presence[] = ["link", "copy", "edited", "differs", "plugin", "off", "absent"];

export function Legend({ agents, codes }: { agents: AgentRow[]; codes: Map<string, string> }) {
  const sample = codes.get(agents[0]?.id ?? "") ?? "CC";
  return (
    <Popover label={t.presence.legend} text={t.presence.legend} class="legend">
      <dl class="legend-list">
        {LEGEND.map((state) => (
          <div key={state}>
            <dt><Mark code={sample} state={state} /></dt>
            <dd>{t.presence.explain[state]}</dd>
          </div>
        ))}
      </dl>
      <hr />
      <ul class="legend-agents">
        {agents.map((agent) => <li key={agent.id}><b>{codes.get(agent.id)}</b> {agent.name}</li>)}
      </ul>
    </Popover>
  );
}
