// What a search for a need found: your own skills first, then skills.sh, each
// with what speaks for it and against it.

import { useState } from "react";
import type { Candidate, Found, Yours } from "../api.ts";
import { compact, list } from "../lib/format.ts";
import { concerns } from "../lib/found.ts";
import { switchOn } from "../actions.ts";
import { skillHref } from "../screens/skills.tsx";
import { useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { Badge } from "../ui/badge.tsx";
import { Button, Empty, Note, Section } from "./basics.tsx";
import { NewSkill } from "./new-skill.tsx";

export function FoundSkills({ found, onLook }: { found: Found; onLook: (from: string) => unknown }) {
  const [creating, setCreating] = useState(false);
  return (
    <>
      {found.yours.length > 0 && (
        <Section flush title={t.find.yours} about={t.find.yoursAbout}>
          <ul className="lines">{found.yours.map((skill) => <YourSkill key={skill.id} skill={skill} />)}</ul>
        </Section>
      )}
      {found.error ? <Note tone="warning">{found.error}</Note> : found.skills.length === 0 ? (
        <Empty title={t.find.noneTitle} text={t.find.noneText}>
          <Button icon="plus" onClick={() => setCreating(true)}>{t.create.title}</Button>
        </Empty>
      ) : (
        <Section flush title={t.find.market} about={t.find.marketAbout}>
          <ol className="lines market">
            {found.skills.map((skill) => <MarketRow key={skill.id} skill={skill} onLook={onLook} />)}
          </ol>
        </Section>
      )}
      {creating && <NewSkill onClose={() => setCreating(false)} />}
    </>
  );
}

function YourSkill({ skill }: { skill: Yours }) {
  const row = useStore((state) => state.byId.get(skill.id));
  const agents = useStore((state) => state.agents) ?? [];
  const isOff = row ? row.off_id !== null : skill.is_off;
  const names = (row?.agents ?? skill.agents).map((id) => agents.find((agent) => agent.id === id)?.name ?? id);
  return (
    <li>
      <div>
        <a href={skillHref(skill.id)}><strong>{skill.name}</strong></a>
        <span className="muted clamp">{skill.description ?? t.skills.noDescription}</span>
        <span className="muted">{t.find.fits(list(skill.matched))}</span>
      </div>
      <span className="line-actions">
        {isOff ? (
          <>
            <Badge variant="outline">{t.find.off}</Badge>
            {row && <Button small onClick={() => switchOn(row)}>{t.skills.switchOn}</Button>}
          </>
        ) : names.length === 0 ? <Badge variant="outline">{t.find.noAgent}</Badge> : (
          <span className="muted">{names.length > 3 ? `${names.slice(0, 3).join(", ")} +${names.length - 3}` : names.join(", ")}</span>
        )}
      </span>
    </li>
  );
}

function MarketRow({ skill, onLook }: { skill: Candidate; onLook: (from: string) => unknown }) {
  const wrong = concerns(skill);
  return (
    <li>
      <div>
        <strong>{skill.name}</strong>
        <a className="muted" href={skill.page} target="_blank" rel="noreferrer" aria-label={t.find.page(skill.name)}>{skill.source}</a>
        <span className="found-facts">
          <span className="muted">{t.install.installs(skill.installs, compact(skill.installs))}</span>
          {skill.repo && <span className="muted">{t.find.stars(compact(skill.repo.stars))}</span>}
          {skill.is_known && <Badge variant="secondary" title={t.find.knownHint}>{t.find.known}</Badge>}
          {wrong.archived && <Badge variant="warning">{t.find.archived}</Badge>}
          {wrong.oldSince !== null && <Badge variant="outline">{t.find.old(wrong.oldSince)}</Badge>}
          {wrong.few && <Badge variant="outline" title={t.find.fewHint}>{t.find.few}</Badge>}
          {skill.matched.length > 0 && <span className="muted">{t.find.fits(list(skill.matched))}</span>}
        </span>
      </div>
      {skill.installed_id
        ? <a href={skillHref(skill.installed_id)}><Badge variant="success">{t.find.installed}</Badge></a>
        : <Button small label={t.install.lookAt(skill.name)} onClick={() => onLook(skill.from)}>{t.install.look}</Button>}
    </li>
  );
}
