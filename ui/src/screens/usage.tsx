// How often skills run, by week, with a table for what the bars stand for.

import { useMemo, useState } from "react";
import { call, type ChartRow } from "../api.ts";
import { day, number, weekOf, weeksBetween } from "../lib/format.ts";
import { isBroken } from "../lib/filter.ts";
import { niceMax } from "../lib/parse.ts";
import { Button, Choice, Empty, Field, Group, Head, Loaded, Section, Select } from "../parts/basics.tsx";
import { AskLogs, LogsOff } from "../parts/logs.tsx";
import { useWidth } from "../parts/virtual.tsx";
import { change, useLoad, useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { skillHref } from "./skills.tsx";

type By = "skill" | "agent" | "project";

export function UsageScreen() {
  const allowed = useStore((state) => state.settings?.read_logs);
  if (allowed) return <Counts />;
  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.usage} about={t.usage.about} />
      {allowed === false ? <LogsOff /> : <AskLogs />}
    </div>
  );
}

function Counts() {
  const [days, setDays] = useState(90);
  const [by, setBy] = useState<By>("skill");
  const [only, setOnly] = useState<string | null>(null);
  const { data, error, reload } = useLoad(() => call("usage.chart", { days, by }), [days, by]);
  const agents = useStore((state) => state.agents) ?? [];
  const skills = useStore((state) => state.skills) ?? [];
  const nameOf = (key: string) => (by === "agent" ? agents.find((agent) => agent.id === key)?.name : null) ?? (key || t.usage.noProject);
  const linkOf = (key: string) => {
    if (by !== "skill") return null;
    // Logs call the skill of a plugin `plugin:skill`.
    const inPlugin = key.split(":")[1];
    const skill = skills.find((item) => !isBroken(item) && (item.slug === key || item.name === key))
      ?? skills.find((item) => inPlugin !== undefined && item.managed_by === "plugin" && item.name === inPlugin);
    return skill ? skillHref(skill.id) : null;
  };
  const refresh = () => change(async () => {
    const result = await call("usage.refresh", {});
    await reload();
    return { text: t.usage.read(result.logs_read) };
  }, ["skills", "unused"]);
  const silent = agents.filter((agent) => agent.installed && agent.enabled && agent.usage === "none").map((agent) => agent.name);

  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.usage} about={t.usage.about}>
        <Button icon="refresh" onClick={refresh}>{t.usage.refresh}</Button>
      </Head>
      <div className="lead">
        <Field label={t.usage.period}>
          {(id) => (
            <Select id={id} label={t.usage.period} value={String(days)} onChange={(value) => setDays(Number(value))}
              options={[30, 90, 180, 365].map((value) => ({ value: String(value), label: t.cleanup.days(value) }))} />
          )}
        </Field>
        <Group label={t.usage.by}>
          <Choice label={t.usage.by} value={by} onChange={(value) => {
            setBy(value as By);
            setOnly(null);
          }} options={(["skill", "agent", "project"] as const).map((value) => ({ value, label: t.usage.bys[value] }))} />
        </Group>
      </div>
      <Loaded data={data} error={error} retry={reload}>
        {(rows) => rows.length === 0 ? <Empty title={t.usage.noneTitle} text={t.usage.noneText}><Button onClick={refresh}>{t.usage.refresh}</Button></Empty> : (
          <>
            <Weeks rows={only === null ? rows : rows.filter((row) => row.key === only)} days={days} title={only === null ? t.usage.allRuns : nameOf(only)} />
            <Totals known={skills.length > 0} rows={rows} nameOf={nameOf} linkOf={linkOf} only={only} onOnly={setOnly} by={by} />
          </>
        )}
      </Loaded>
      {silent.length > 0 && <p className="muted">{t.usage.silent(silent.join(", "))}</p>}
    </div>
  );
}

const HEIGHT = 220;
const TOP = 12;
const BOTTOM = 22;

function Weeks({ rows, days, title }: { rows: ChartRow[]; days: number; title: string }) {
  const [box, width] = useWidth<HTMLElement>();
  const [at, setAt] = useState<number | null>(null);
  const weeks = useMemo(() => {
    const today = new Date();
    const start = new Date(today.getTime() - (days - 1) * 86_400_000).toISOString().slice(0, 10);
    const totals = new Map(weeksBetween(start, today.toISOString()).map((week) => [week, 0]));
    for (const row of rows) {
      const week = weekOf(row.day);
      if (totals.has(week)) totals.set(week, totals.get(week)! + row.runs);
    }
    return [...totals];
  }, [rows, days]);
  const total = weeks.reduce((sum, [, runs]) => sum + runs, 0);
  const max = niceMax(Math.max(1, ...weeks.map(([, runs]) => runs)));
  const left = String(number(max)).length * 7 + 12;
  const plot = HEIGHT - TOP - BOTTOM;
  const step = Math.max(1, (width - left) / weeks.length);
  const bar = Math.min(28, Math.max(2, step - 3));
  const every = Math.ceil(64 / step);
  const y = (runs: number) => TOP + plot - (runs / max) * plot;
  const shown = at === null ? null : weeks[at];
  return (
    <Section title={title} about={shown ? t.usage.weekValue(day(shown[0]), number(shown[1])) : t.usage.total(number(total))}>
    <figure className="chart" ref={box}>
      {width > 0 && (
        <svg
          width={width}
          height={HEIGHT}
          role="img"
          aria-label={t.usage.chartLabel(title, number(total), weeks.length)}
          tabIndex={0}
          onPointerMove={(event) => {
            const x = event.clientX - event.currentTarget.getBoundingClientRect().left - left;
            const index = Math.floor(x / step);
            setAt(index >= 0 && index < weeks.length ? index : null);
          }}
          onPointerLeave={() => setAt(null)}
          onBlur={() => setAt(null)}
          onKeyDown={(event) => {
            const by = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
            if (!by) return;
            event.preventDefault();
            setAt(Math.min(weeks.length - 1, Math.max(0, at === null ? weeks.length - 1 : at + by)));
          }}
        >
          {[0, max / 2, max].map((value) => (
            <g key={value}>
              <line className={value === 0 ? "axis" : "grid"} x1={left} x2={width} y1={y(value)} y2={y(value)} />
              <text className="axis-label" x={left - 8} y={y(value) + 4} textAnchor="end">{number(value)}</text>
            </g>
          ))}
          {weeks.map(([week, runs], index) => {
            const x = left + index * step + (step - bar) / 2;
            const top = y(runs);
            const round = Math.min(3, bar / 2, TOP + plot - top);
            return (
              <g key={week} className={at === index ? "on" : ""}>
                {runs > 0 && <path className="bar" d={`M${x} ${TOP + plot}V${top + round}q0-${round} ${round}-${round}h${bar - 2 * round}q${round} 0 ${round} ${round}V${TOP + plot}z`} />}
                {index % every === 0 && index * step + 40 < width - left && (
                  <text className="axis-label" x={x} y={HEIGHT - 6}>{day(week)}</text>
                )}
              </g>
            );
          })}
        </svg>
      )}
      <details className="chart-table">
        <summary>{t.usage.asTable}</summary>
        <table>
          <thead><tr><th scope="col">{t.usage.week}</th><th scope="col">{t.skills.runs}</th></tr></thead>
          <tbody>{weeks.map(([week, runs]) => <tr key={week}><td>{day(week, true)}</td><td>{number(runs)}</td></tr>)}</tbody>
        </table>
      </details>
    </figure>
    </Section>
  );
}


function Totals(props: {
  /** False until the skills are there. */
  known: boolean;
  rows: ChartRow[];
  by: By;
  only: string | null;
  onOnly: (key: string | null) => void;
  nameOf: (key: string) => string;
  linkOf: (key: string) => string | null;
}) {
  const [all, setAll] = useState(false);
  const totals = useMemo(() => {
    const sums = new Map<string, number>();
    for (const row of props.rows) sums.set(row.key, (sums.get(row.key) ?? 0) + row.runs);
    return [...sums].sort((a, b) => b[1] - a[1]);
  }, [props.rows]);
  const most = totals[0]?.[1] ?? 1;
  const visible = all ? totals : totals.slice(0, 12);
  return (
    <Section>
      <table className="totals">
        <thead><tr><th scope="col">{t.usage.bys[props.by]}</th><th scope="col">{t.skills.runs}</th><td /></tr></thead>
        <tbody>
          {visible.map(([key, runs]) => {
            const link = props.linkOf(key);
            const on = props.only === key;
            return (
              <tr key={key} className={on ? "on" : ""}>
                <th scope="row">{link ? <a href={link}>{props.nameOf(key)}</a> : props.nameOf(key)}
                  {props.known && props.by === "skill" && !link && <span className="muted not-in-list">{t.usage.notInList}</span>}
                </th>
                <td><span className="total-bar"><i style={{ width: `${(runs / most) * 100}%` }} /><b>{number(runs)}</b></span></td>
                <td><Button small kind="quiet" aria-pressed={on} onClick={() => props.onOnly(on ? null : key)}>{on ? t.usage.showAll : t.usage.showOnly}</Button></td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {totals.length > 12 && !all && <Button onClick={() => setAll(true)}>{t.usage.more(totals.length - 12)}</Button>}
    </Section>
  );
}
