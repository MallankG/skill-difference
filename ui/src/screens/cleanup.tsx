// Quick tidying: unused, duplicates, problems, and what costs most.

import { useEffect, useMemo, useState } from "react";
import type { ReactNode } from "react";
import { adopt, canChange, deleteSkills, removeBrokenLinks, switchOff } from "../actions.ts";
import { call, type DuplicateGroup, type SkillDetail, type SkillRow, type Target } from "../api.ts";
import { diffLines, foldSame } from "../lib/diff.ts";
import { compareSkills, isBroken } from "../lib/filter.ts";
import { ago, bytes, day, list, number } from "../lib/format.ts";
import { Badges, problemText, skillHref } from "./skills.tsx";
import { Button, Check, Empty, Field, Head, Loaded, Loading, Note, Path, Section, Select, Tabs } from "../parts/basics.tsx";
import { AskLogs, LogsOff } from "../parts/logs.tsx";
import { DiffView } from "../parts/diff-view.tsx";
import { Marks, useCodes } from "../parts/marks.tsx";
import { VirtualList } from "../parts/virtual.tsx";
import { href } from "../router.ts";
import { change, useLoad, useStore, withConfirm } from "../store.ts";
import { t } from "../text/index.ts";
import { Badge } from "../ui/badge.tsx";
import { buttonVariants } from "../ui/button.tsx";

const PARTS = ["unused", "duplicates", "problems", "cost"] as const;

export function CleanupScreen({ part }: { part: string | undefined }) {
  const current = PARTS.find((item) => item === part) ?? "unused";
  const skills = useStore((state) => state.skills);
  const [days, setDays] = useState(90);
  const unused = useLoad(() => call("insights.unused", { days }), [days, skills]);
  const duplicates = useLoad(() => call("insights.duplicates", {}), [skills]);
  const problems = useMemo(() => (skills ?? []).filter((skill) => skill.problems.length > 0), [skills]);
  const counts = {
    unused: unused.data?.ids.length,
    duplicates: duplicates.data?.length,
    problems: skills ? problems.length : undefined,
    cost: undefined,
  };
  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.cleanup} about={t.cleanup.about} />
      <Tabs
        label={t.nav.cleanup}
        value={current}
        tabs={PARTS.map((id) => ({
          id,
          label: t.cleanup.parts[id],
          href: href("cleanup", id),
          ...(counts[id] === undefined ? {} : { count: counts[id] }),
        }))}
      />
      {skills === null ? <Loading /> : (
        <>
          {current === "unused" && (
            <Loaded data={unused.data} error={unused.error} retry={unused.reload}>
              {(data) => <Unused {...data} days={days} onDays={setDays} />}
            </Loaded>
          )}
          {current === "duplicates" && (
            <Loaded data={duplicates.data} error={duplicates.error} retry={duplicates.reload}>
              {(groups) => <Duplicates groups={groups} />}
            </Loaded>
          )}
          {current === "problems" && <ProblemList skills={problems} />}
          {current === "cost" && <Cost skills={skills} />}
        </>
      )}
    </div>
  );
}

function useRows(ids: string[]): SkillRow[] {
  const byId = useStore((state) => state.byId);
  return useMemo(() => ids.flatMap((id) => byId.get(id) ?? []), [ids, byId]);
}

/** A list with check boxes and the two things that tidy up. */
function TidyList(props: { rows: SkillRow[]; value: (skill: SkillRow) => ReactNode; valueLabel: string }) {
  const { rows } = props;
  const agents = useStore((state) => state.shown);
  const codes = useCodes();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const allowed = rows.filter(canChange);
  const ids = allowed.filter((skill) => chosen.has(skill.id)).map((skill) => skill.id);
  const all = allowed.length > 0 && ids.length === allowed.length;
  return (
    <div className="tidy">
      <div className="tidy-bar" data-sticky>
        <Check on={all} some={ids.length > 0} label={ids.length > 0 ? t.skills.selected(ids.length) : t.skills.selectAll}
          onChange={(on) => setChosen(new Set(on ? allowed.map((skill) => skill.id) : []))} />
        <span className="tidy-actions">
          <Button small icon="off" disabled={ids.length === 0} onClick={() => switchOff(ids)}>{t.skills.switchOffN(ids.length)}</Button>
          <Button small kind={ids.length > 0 ? "danger" : "plain"} icon="trash" disabled={ids.length === 0} onClick={() => deleteSkills(ids)}>{t.skills.deleteN(ids.length)}</Button>
        </span>
        <span className="tidy-value muted">{props.valueLabel}</span>
      </div>
      <VirtualList
        items={rows}
        height={tidyHeight}
        render={(skill, _index, top, size) => (
          <div key={skill.id} className="tidy-row" style={{ top: `${top}px`, height: `${size}px` }}>
            <Check
              on={chosen.has(skill.id)}
              disabled={!canChange(skill)}
              hideLabel
              label={t.skills.select(skill.name)}
              onChange={(on) => {
                const next = new Set(chosen);
                if (on) next.add(skill.id);
                else next.delete(skill.id);
                setChosen(next);
              }}
            />
            <span className="cell-name">
              <span className="row-title"><a href={skillHref(skill.id)}>{skill.name}</a><Badges skill={skill} /></span>
              <span className="row-about">{skill.description ?? t.skills.noDescription}</span>
            </span>
            <Marks skill={skill} agents={agents.slice(0, 12)} codes={codes} />
            <span className="tidy-value">{props.value(skill)}</span>
          </div>
        )}
      />
    </div>
  );
}

const tidyHeight = () => 3.125;

function Unused(props: { ids: string[]; unknown_ids: string[]; tracked_since: string | null; days: number; onDays: (days: number) => void }) {
  const allowed = useStore((state) => state.settings?.read_logs);
  const rows = useRows(props.ids);
  const unknown = useRows(props.unknown_ids);
  const sorted = useMemo(() => [...rows].sort((a, b) => a.usage.runs - b.usage.runs || a.name.localeCompare(b.name)), [rows]);
  const tracked = props.tracked_since ? Math.floor((Date.now() - Date.parse(props.tracked_since)) / 86_400_000) : 0;
  const isShort = tracked < props.days;
  const none = unknown.length === 0 ? t.cleanup.noUnusedText : props.tracked_since === null ? t.cleanup.nothingKnown : isShort ? t.cleanup.tooShort : t.cleanup.noUnusedText;
  if (!allowed) return allowed === false ? <LogsOff /> : <AskLogs />;
  return (
    <>
      <div className="lead">
        <Field label={t.cleanup.notUsedIn}>
          {(id) => (
            <Select id={id} label={t.cleanup.notUsedIn} value={String(props.days)} onChange={(value) => props.onDays(Number(value))}
              options={[30, 60, 90, 180].map((days) => ({ value: String(days), label: t.cleanup.days(days) }))} />
          )}
        </Field>
        <p className="muted">{props.tracked_since ? t.cleanup.trackedSince(day(props.tracked_since, true)) : t.cleanup.notTracked}</p>
      </div>
      {props.tracked_since && isShort && (
        <Note tone="warning">{t.cleanup.shortHistory(tracked, props.days)}</Note>
      )}
      {sorted.length === 0
        ? <Empty title={t.cleanup.noUnusedTitle} text={none} />
        : <TidyList rows={sorted} valueLabel={t.skills.lastUsed} value={(skill) => ago(skill.usage.last_at) || t.usage.never} />}
      {unknown.length > 0 && (
        <details className="unknown" open={sorted.length === 0 && unknown.length <= 60}>
          <summary>{t.cleanup.unknown(unknown.length)}</summary>
          <p className="muted">{t.cleanup.unknownText}</p>
          <ul className="chips">{unknown.map((skill) => <li key={skill.id}><a href={skillHref(skill.id)}>{skill.name}</a></li>)}</ul>
        </details>
      )}
    </>
  );
}

function ProblemList({ skills }: { skills: SkillRow[] }) {
  const known = t.problems as Record<string, { title: string; fix: string }>;
  if (skills.length === 0) return <Empty title={t.cleanup.noProblemsTitle} text={t.cleanup.noProblemsText} />;
  const kinds = [...new Set(skills.flatMap((skill) => skill.problems.map((problem) => problem.kind)))].filter((kind) => kind !== "broken_link");
  return (
    <>
      <BrokenLinks links={skills.filter(isBroken)} />
      {kinds.map((kind) => {
        const rows = skills.filter((skill) => skill.problems.some((problem) => problem.kind === kind));
        return (
          <Section
            key={kind}
            flush
            title={<>{problemText(kind).replace(/[.。]$/, "")} <span className="count">{rows.length}</span></>}
            about={known[kind]?.fix}
          >
            <ul className="lines">
              {rows.map((skill) => (
                <li key={skill.id}>
                  <div>
                    <a href={skillHref(skill.id)}><strong>{skill.name}</strong></a>
                    <Path path={skill.path} />
                    {skill.problems.filter((problem) => problem.kind === kind && problem.detail).map((problem) => (
                      <code key={problem.detail} className="problem-detail">{problem.detail}</code>
                    ))}
                  </div>
                  {canChange(skill) && (
                    <span className="line-actions">
                      <a className={buttonVariants({ variant: "outline", size: "sm" })} href={href("skills", skill.id, "files", "SKILL.md")}>{t.cleanup.openFile}</a>
                      <Button small onClick={() => deleteSkills([skill.id])}>{t.common.delete}</Button>
                    </span>
                  )}
                </li>
              ))}
            </ul>
          </Section>
        );
      })}
    </>
  );
}

/** One line for each folder: a tool that is gone can leave hundreds of links. */
function BrokenLinks({ links }: { links: SkillRow[] }) {
  const folders = useMemo(() => {
    const found = new Map<string, SkillRow[]>();
    for (const link of links) {
      const folder = link.path.replace(/[/\\][^/\\]*$/, "");
      found.set(folder, [...(found.get(folder) ?? []), link]);
    }
    return [...found].sort((a, b) => b[1].length - a[1].length || a[0].localeCompare(b[0]));
  }, [links]);
  if (links.length === 0) return null;
  return (
    <Section
      flush
      title={<>{t.filter.statuses.broken} <span className="count">{links.length}</span></>}
      about={t.problems.broken_link.fix}
      actions={<Button small icon="trash" onClick={removeBrokenLinks}>{t.skills.brokenRemove(links.length)}</Button>}
    >
      <ul className="lines">
        {folders.map(([folder, inside]) => (
          <li key={folder}>
            <details className="broken-folder">
              <summary><Path path={folder} /> <span className="count">{inside.length}</span></summary>
              <ul className="chips">{inside.map((link) => <li key={link.id}><a href={skillHref(link.id)}>{link.name}</a></li>)}</ul>
            </details>
            <Button small onClick={() => deleteSkills(inside.map((link) => link.id))}>{t.skills.brokenRemove(inside.length)}</Button>
          </li>
        ))}
      </ul>
    </Section>
  );
}

function Cost({ skills }: { skills: SkillRow[] }) {
  const agents = useStore((state) => state.shown);
  const [agent, setAgent] = useState("");
  const rows = useMemo(() => skills
    .filter((skill) => !skill.off_id && !isBroken(skill) && (agent ? skill.agents.includes(agent) : skill.agents.length > 0))
    .sort(compareSkills("cost")), [skills, agent]);
  const total = rows.reduce((sum, skill) => sum + skill.cost.always, 0);
  const most = rows[0]?.cost.always || 1;
  const name = agents.find((item) => item.id === agent)?.name;
  return (
    <>
      <div className="lead">
        <Field label={t.filter.agent}>
          {(id) => (
            <Select id={id} label={t.filter.agent} value={agent} onChange={setAgent}
              options={[{ value: "", label: t.picker.all }, ...agents.map((item) => ({ value: item.id, label: item.name }))]} />
          )}
        </Field>
        <p className="muted">{name ? t.cleanup.costOne(number(total), name) : t.cleanup.costAll}</p>
      </div>
      {rows.length === 0 ? <Empty title={t.cleanup.noCost} /> : (
        <TidyList rows={rows} valueLabel={t.cleanup.tokens} value={(skill) => (
          <span className="cost-bar" title={t.skills.costFull(number(skill.cost.always), number(skill.cost.on_use))}>
            <i style={{ width: `${(skill.cost.always / most) * 100}%` }} />
            <b>{number(skill.cost.always)}</b>
          </span>
        )} />
      )}
    </>
  );
}

// ---- Duplicates ----

function Duplicates({ groups }: { groups: DuplicateGroup[] }) {
  const [open, setOpen] = useState<string | null>(null);
  if (groups.length === 0) return <Empty title={t.cleanup.noDuplicatesTitle} text={t.cleanup.noDuplicatesText} />;
  return (
    <>
      <p className="muted lead-text">{t.cleanup.duplicatesAbout}</p>
      <ul className="groups">
        {groups.map((group) => {
          const key = `${group.kind} ${group.ids[0]}`;
          return (
            <li key={key} className={open === key ? "open" : ""}>
              <button type="button" className="group-head" aria-expanded={open === key} onClick={() => setOpen(open === key ? null : key)}>
                <strong>{group.name}</strong>
                <Badge variant={group.kind === "identical" ? "secondary" : "warning"}>{group.kind === "identical" ? t.cleanup.identical : t.cleanup.sameName}</Badge>
                <span className="muted">{t.cleanup.copies(group.ids.length)}</span>
                <span className="group-action">{open === key ? t.common.close : t.cleanup.compare}</span>
              </button>
              {open === key && <Compare ids={group.ids} />}
            </li>
          );
        })}
      </ul>
    </>
  );
}

function Compare({ ids }: { ids: string[] }) {
  const rows = useRows(ids);
  const [left, setLeft] = useState(ids[0]!);
  const [right, setRight] = useState(ids[1]!);
  const pair = useLoad(() => Promise.all([call("skills.get", { id: left }), call("skills.get", { id: right })]), [left, right]);
  const options = rows.map((skill, index) => ({ value: skill.id, label: `${index + 1}. ${skill.path}` }));
  return (
    <div className="compare">
      {ids.length > 2 && (
        <div className="compare-pick">
          <Select inside label={t.cleanup.left} value={left} options={options.filter((item) => item.value !== right)} onChange={setLeft} />
          <Select inside label={t.cleanup.right} value={right} options={options.filter((item) => item.value !== left)} onChange={setRight} />
        </div>
      )}
      <Loaded data={pair.data} error={pair.error} retry={pair.reload}>
        {([a, b]) => <Pair a={a} b={b} />}
      </Loaded>
    </div>
  );
}

function Pair({ a, b }: { a: SkillDetail; b: SkillDetail }) {
  const agents = useStore((state) => state.shown);
  const codes = useCodes();
  const [share, setShare] = useState(true);
  const lines = useMemo(() => diffLines(a.document, b.document), [a, b]);
  const same = lines?.every((line) => line.kind === "same") ?? false;
  const files = useMemo(() => fileDifference(a, b), [a, b]);
  const newest = [a, b].map((skill) => (skill.usage.quality === "none" ? NaN : Date.parse(skill.usage.last_at ?? "")));

  const column = (skill: SkillDetail, other: SkillDetail) => (
    <div className="compare-side">
      <h3><a href={skillHref(skill.id)}>{skill.name}</a> <Badge variant="secondary">{t.managed[skill.managed_by]}</Badge></h3>
      <Path path={skill.path} />
      <Marks skill={skill} agents={agents} codes={codes} />
      <dl className="facts">
        <div><dt>{t.skills.lastUsed}</dt><dd>{skill.usage.quality === "none" ? t.usage.noData : ago(skill.usage.last_at) || t.usage.never}</dd></div>
        <div><dt>{t.skills.runs}</dt><dd>{skill.usage.quality === "none" ? "–" : number(skill.usage.runs)}</dd></div>
        <div><dt>{t.skills.size}</dt><dd>{t.detail.filesAndSize(skill.files, bytes(skill.bytes))}</dd></div>
      </dl>
      <Button kind="main" disabled={!canChange(other) || (share && missing(skill, other).length > 0 && !canChange(skill))}
        title={canChange(other) ? undefined : t.detail.pluginText} onClick={() => keepOne(skill, other, share)}>
        {t.cleanup.keepThis}
      </Button>
      {share && missing(skill, other).length > 0 && <p className="keep-adds">{t.cleanup.alsoAdds(list(missingNames(skill, other)))}</p>}
    </div>
  );

  const missingNames = (skill: SkillDetail, other: SkillDetail) =>
    missing(skill, other).map((id) => agents.find((agent) => agent.id === id)?.name ?? id);
  const gaps = missing(a, b).length + missing(b, a).length > 0;
  return (
    <>
      <div className="compare-sides">
        {column(a, b)}
        <span className={`compare-sign ${same && files.length === 0 ? "equal" : ""}`} aria-hidden="true">{same && files.length === 0 ? "=" : "≠"}</span>
        {column(b, a)}
      </div>
      {gaps && <Check on={share} label={t.cleanup.shareKept} onChange={setShare} />}
      {newest.every((time) => !Number.isNaN(time)) && newest[0] !== newest[1] && (
        <p className="muted">{t.cleanup.usedLater(((newest[0]! > newest[1]!) ? a : b).path)}</p>
      )}
      <h4>{t.cleanup.instructions}</h4>
      {lines === null ? <p className="muted">{t.cleanup.tooDifferent}</p> : same ? <p>{t.cleanup.sameText}</p> : <DiffView lines={foldSame(lines)} />}
      <h4>{t.cleanup.otherFiles}</h4>
      {files.length === 0 ? <p>{t.cleanup.sameFiles}</p> : (
        <ul className="details">{files.map((file) => <li key={file.path}><span className="path">{file.path}</span> {t.cleanup.fileStates[file.state]}</li>)}</ul>
      )}
    </>
  );
}

function fileDifference(a: SkillDetail, b: SkillDetail) {
  const left = new Map(a.file_list.map((file) => [file.path, file.bytes]));
  const right = new Map(b.file_list.map((file) => [file.path, file.bytes]));
  const found: { path: string; state: "left" | "right" | "size" }[] = [];
  for (const [path, size] of left) {
    if (!right.has(path)) found.push({ path, state: "left" });
    else if (right.get(path) !== size) found.push({ path, state: "size" });
  }
  for (const path of right.keys()) if (!left.has(path)) found.push({ path, state: "right" });
  return found.sort((x, y) => x.path.localeCompare(y.path));
}

/** Agents that would lose the skill when `other` goes. */
function missing(keep: SkillRow, other: SkillRow): string[] {
  return other.agents.filter((agent) => !keep.agents.includes(agent));
}

function keepOne(keep: SkillDetail, other: SkillDetail, share: boolean) {
  return change(async () => {
    const targets: Target[] = share ? missing(keep, other).map((agent_id) => ({ agent_id })) : [];
    // The other one goes first: both may need the same folder name.
    const gone = await withConfirm(t.skills.deleteN(1), (confirm) => call("skills.delete", { ids: [other.id], ...confirm }));
    if (!gone) return null;
    let kept = keep.id;
    let shared = false;
    try {
      if (targets.length > 0) {
        if (keep.managed_by === "disk") kept = await adopt(keep.id);
        await call("skills.deploy", { ids: [kept], targets });
        shared = true;
      }
    } catch (error) {
      await call("trash.restore", { id: gone.undo_id });
      throw error;
    }
    return {
      text: t.cleanup.kept(keep.name),
      undo: async () => {
        // Undo in the opposite order, so the old place is free again.
        if (shared) await call("skills.undeploy", { ids: [kept], targets });
        await call("trash.restore", { id: gone.undo_id });
      },
    };
  }, ["skills", "unused"]);
}

export function useReloadAfterUndo(again: () => unknown) {
  useEffect(() => {
    const listener = () => void again();
    document.addEventListener("skill-difference-changed", listener);
    return () => document.removeEventListener("skill-difference-changed", listener);
  }, [again]);
}

