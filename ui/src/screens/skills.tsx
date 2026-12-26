// The first screen: every skill, who has it, and quick ways to act on many.

import { useCallback, useEffect, useMemo, useRef, useState } from "preact/hooks";
import { checkUpdates, deleteSkills, deploy, exportSkills, label, switchOff, updateSkills } from "../actions.ts";
import type { AgentRow, SkillRow } from "../api.ts";
import {
  countBy, filterSkills, FROM_HERE, FROM_PLUGIN, groupKey, hasUpdate, matchesStatus, NO_FILTERS, rangeIds, toItems,
  type Filters, type ListItem, type SortKey, type Status,
} from "../lib/filter.ts";
import { ago, bytes, compact, number } from "../lib/format.ts";
import { PickAgentsDialog } from "../parts/agent-picker.tsx";
import { Button, Check, Empty, Head, Loading, Note, Path, Select, TextField } from "../parts/basics.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { Icon } from "../parts/icons.tsx";
import { Legend, MarkHeads, Marks, useCodes } from "../parts/marks.tsx";
import { Menu } from "../parts/menu.tsx";
import { useWidth, VirtualList } from "../parts/virtual.tsx";
import { go, href } from "../router.ts";
import { getState, reload, reloadAll, setState, useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { Detail } from "./detail.tsx";

const STATUSES: Status[] = ["all", "problems", "update", "unused", "off", "untagged", "starred"];

function setFilters(change: Partial<Filters>) {
  setState({ filters: { ...getState().filters, ...change } });
}

export function groupName(key: string): string {
  return key === FROM_HERE ? t.skills.fromHere : key === FROM_PLUGIN ? t.skills.fromPlugins : key;
}

export function SkillsScreen({ open, tab, rest }: { open: string | undefined; tab: string | undefined; rest: string[] }) {
  const skills = useStore((state) => state.skills);
  const [boxRef, width] = useWidth<HTMLDivElement>();
  // The list stays beside the detail only when both have enough room.
  const roomy = width / (Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16) >= 60;
  return (
    <div class={`skills${open ? " with-detail" : ""}${roomy ? " beside" : ""}`} ref={boxRef}>
      {(!open || roomy) && (
        <div class="scroll skills-list" data-scroll>
          {skills === null ? <FirstLoad /> : <List skills={skills} open={open} />}
        </div>
      )}
      {open && <Detail key={open} id={open} tab={tab ?? "overview"} rest={rest} />}
    </div>
  );
}

function FirstLoad() {
  const error = useStore((state) => state.error);
  if (!error) return <><Head title={t.nav.skills} /><Loading /></>;
  return (
    <Empty title={t.common.couldNotLoad} text={error}>
      <Button kind="main" onClick={reloadAll}>{t.common.tryAgain}</Button>
    </Empty>
  );
}

function List({ skills, open }: { skills: SkillRow[]; open: string | undefined }) {
  const filters = useStore((state) => state.filters);
  const unused = useStore((state) => state.unused);
  const agents = useStore((state) => state.shown);
  const selected = useStore((state) => state.selected);
  const unreadable = useStore((state) => state.unreadable);
  const error = useStore((state) => state.error);
  const codes = useCodes();
  const [showFilters, setShowFilters] = useState(false);
  const [tableRef, width] = useWidth<HTMLDivElement>();

  const found = useMemo(() => filterSkills(skills, filters, unused), [skills, filters, unused]);
  const items = useMemo(() => toItems(found, filters.group), [found, filters.group]);
  const ids = useMemo(() => items.flatMap((item) => (item.kind === "skill" ? [item.skill.id] : [])), [items]);

  const updates = skills.filter(hasUpdate);
  const extra = [filters.agent, filters.tag, filters.source, filters.managed].filter(Boolean).length;

  return (
    <>
      <Head title={t.nav.skills}>
        {updates.length > 0 && (
          <Button icon="update" title={t.updates.updateN(updates.length)} onClick={() => updateSkills(updates.map((skill) => skill.id))}>
            {t.updates.updateN(updates.length)}
          </Button>
        )}
        <Button icon="refresh" title={t.updates.check} onClick={() => checkUpdates()}>{t.updates.check}</Button>
        <Button kind="main" icon="plus" onClick={() => go("install")}>{t.nav.install}</Button>
      </Head>
      {error && <Note tone="danger">{error} <Button small onClick={() => reload("skills")}>{t.common.tryAgain}</Button></Note>}
      {unreadable.length > 0 && (
        <details class="aside">
            <summary>{t.skills.unreadable(unreadable.length)}</summary>
            <ul class="details">
              {unreadable.map((folder) => <li key={folder.path}><Path path={folder.path} /> {folder.reason}</li>)}
            </ul>
          </details>
      )}

      <div class="toolbar" data-sticky>
        <div class="toolbar-line">
          <label class="search">
            <Icon name="search" />
            <span class="hidden-text">{t.skills.search}</span>
            <input
              id="skill-search"
              type="search"
              placeholder={t.skills.search}
              value={filters.search}
              autocomplete="off"
              spellcheck={false}
              onInput={(event) => setFilters({ search: event.currentTarget.value })}
              onKeyDown={(event) => {
                if (event.key === "Escape" && filters.search) {
                  event.preventDefault();
                  event.stopPropagation();
                  setFilters({ search: "" });
                } else if (event.key === "ArrowDown") {
                  event.preventDefault();
                  document.querySelector<HTMLElement>(".row[tabindex='0']")?.focus();
                }
              }}
            />
            <kbd aria-hidden="true">/</kbd>
          </label>
          <button
            type="button"
            class="button plain filter-toggle"
            aria-expanded={showFilters}
            onClick={() => setShowFilters(!showFilters)}
          >
            <span>{t.filter.filters}{extra > 0 ? ` (${extra})` : ""}</span>
          </button>
          <div class={`filters${showFilters ? " open" : ""}`}>
            <FilterRow skills={skills} agents={agents} filters={filters} />
          </div>
        </div>
        <div class="status-line">
          <StatusRow skills={skills} filters={filters} unused={unused} />
          <Legend agents={agents} codes={codes} />
        </div>
      </div>

      {skills.length === 0 ? (
        <Empty title={t.skills.noneTitle} text={t.skills.noneText}>
          <Button kind="main" onClick={() => go("install")}>{t.skills.findSkills}</Button>
          <Button onClick={() => go("agents")}>{t.skills.seeAgents}</Button>
        </Empty>
      ) : found.length === 0 ? (
        <Empty title={t.skills.noMatchTitle} text={filters.search ? t.skills.noMatchText(filters.search) : t.skills.noMatchFilters}>
          <Button onClick={() => setState({ filters: { ...NO_FILTERS, sort: filters.sort, group: filters.group } })}>
            {t.filter.clear}
          </Button>
        </Empty>
      ) : (
        <div ref={tableRef}>
          <Table items={items} ids={ids} agents={agents} codes={codes} selected={selected} open={open} width={width} />
        </div>
      )}
      <p class="hidden-text" role="status">{t.skills.count(found.length)}</p>
      <SelectionBar ids={ids} />
    </>
  );
}

function FilterRow({ skills, agents, filters }: { skills: SkillRow[]; agents: AgentRow[]; filters: Filters }) {
  const { tags, sources } = useMemo(() => ({
    tags: [...countBy(skills, (skill) => skill.tags)].sort(([a], [b]) => a.localeCompare(b)),
    sources: [...countBy(skills, (skill) => [groupKey(skill)])].sort((a, b) => b[1] - a[1]),
  }), [skills]);
  const any = (label: string) => ({ value: "", label });
  return (
    <>
      <Select inside label={t.filter.agent} value={filters.agent} onChange={(agent) => setFilters({ agent })}
        options={[any(t.filter.any), ...agents.map((agent) => ({ value: agent.id, label: agent.name }))]} />
      {tags.length > 0 && (
        <Select inside label={t.filter.tag} value={filters.tag} onChange={(tag) => setFilters({ tag })}
          options={[any(t.filter.any), ...tags.map(([tag, count]) => ({ value: tag, label: `${tag} (${count})` }))]} />
      )}
      <Select inside label={t.filter.source} value={filters.source} onChange={(source) => setFilters({ source })}
        options={[any(t.filter.any), ...sources.map(([key, count]) => ({ value: key, label: `${groupName(key)} (${count})` }))]} />
      <Select inside label={t.filter.managed} value={filters.managed} onChange={(managed) => setFilters({ managed })}
        options={[any(t.filter.any), ...(["library", "disk", "plugin"] as const).map((key) => ({ value: key, label: t.managed[key] }))]} />
      <Select inside label={t.filter.sort} value={filters.sort} onChange={(sort) => setFilters({ sort: sort as SortKey })}
        options={(["name", "last_used", "runs", "size", "cost"] as const).map((key) => ({ value: key, label: t.filter.sorts[key] }))} />
      <Check on={filters.group} label={t.filter.group} onChange={(group) => setFilters({ group })} />
    </>
  );
}

function StatusRow({ skills, filters, unused }: { skills: SkillRow[]; filters: Filters; unused: ReadonlySet<string> }) {
  const counts = useMemo(() => STATUSES.map((status) =>
    [status, skills.filter((skill) => matchesStatus(skill, status, unused)).length] as const), [skills, unused]);
  return (
    <div class="statuses" role="group" aria-label={t.filter.status}>
      {counts.filter(([status, count]) => count > 0 || status === "all" || status === filters.status).map(([status, count]) => (
        <button key={status} type="button" aria-pressed={filters.status === status} class={status} onClick={() => setFilters({ status })}>
          {t.filter.statuses[status]} <span class="count">{number(count)}</span>
        </button>
      ))}
    </div>
  );
}

// ---- The table ----

type Layout = "wide" | "compact" | "narrow";
const GROUP_HEIGHT = 2.25;
const ROW_HEIGHT: Record<Layout, number> = { wide: 3.125, compact: 3.125, narrow: 4.75 };

function Table(props: {
  items: ListItem[];
  ids: string[];
  agents: AgentRow[];
  codes: Map<string, string>;
  selected: ReadonlySet<string>;
  open: string | undefined;
  width: number;
}) {
  const { items, ids, selected, open } = props;
  const [current, setCurrent] = useState<string | null>(open ?? null);
  const [reveal, setReveal] = useState<{ index: number; turn: number } | null>(null);
  const anchor = useRef<string | null>(null);
  const table = useRef<HTMLDivElement>(null);
  const wantFocus = useRef(false);
  const hadFocus = useRef(false);
  const lastIndex = useRef(0);

  const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
  const units = props.width / rem;
  const layout: Layout = units >= 46 ? "wide" : units >= 27 ? "compact" : "narrow";
  // As many agents as fit. The rest are counted at the end.
  const room = layout === "wide" ? units - 36 : layout === "compact" ? units * 0.42 : units - 6;
  const fits = Math.max(3, Math.floor(room / 1.75));
  const agents = props.agents.length > fits ? props.agents.slice(0, fits - 1) : props.agents;
  const hidden = props.agents.slice(agents.length);

  const height = useCallback((item: ListItem) => (item.kind === "group" ? GROUP_HEIGHT : ROW_HEIGHT[layout]), [layout]);
  // When the current row goes away, the one that takes its place is next.
  const place = current ? ids.indexOf(current) : -1;
  const active = place >= 0 ? current : (ids[Math.min(lastIndex.current, ids.length - 1)] ?? null);
  if (place >= 0) lastIndex.current = place;
  const indexOf = (id: string | null) => items.findIndex((item) => item.kind === "skill" && item.skill.id === id);

  useEffect(() => {
    if (!open) return;
    setCurrent(open);
    setReveal({ index: indexOf(open), turn: Date.now() });
  }, [open]);
  useEffect(() => {
    // Coming back from a skill, start where the person left.
    const last = lastOpened;
    if (!open && last && ids.includes(last)) {
      setCurrent(last);
      wantFocus.current = true;
      setReveal({ index: indexOf(last), turn: Date.now() });
      lastOpened = null;
    }
  }, [open]);
  useEffect(() => {
    const lost = hadFocus.current && (document.activeElement === null || document.activeElement === document.body);
    if (!wantFocus.current && !lost) return;
    const row = table.current?.querySelector<HTMLElement>(".row[tabindex='0']");
    if (row) {
      wantFocus.current = false;
      row.focus({ preventScroll: true });
    }
  });

  const select = (next: Iterable<string>) => setState({ selected: new Set(next) });
  const toggle = (id: string) => {
    const next = new Set(selected);
    if (!next.delete(id)) next.add(id);
    anchor.current = id;
    select(next);
  };
  const extend = (id: string) => {
    select([...selected, ...rangeIds(ids, anchor.current ?? active ?? id, id)]);
  };
  const show = (id: string) => {
    lastOpened = id;
    setCurrent(id);
    go("skills", id);
  };
  const moveTo = (index: number, shift: boolean) => {
    const id = ids[Math.max(0, Math.min(ids.length - 1, index))];
    if (!id) return;
    if (shift) {
      anchor.current ??= active;
      extend(id);
    } else {
      anchor.current = id;
    }
    wantFocus.current = true;
    setCurrent(id);
    setReveal({ index: indexOf(id), turn: Date.now() });
  };

  const onKeyDown = (event: KeyboardEvent) => {
    if (!active || !(event.target as HTMLElement).classList.contains("row")) return;
    const index = ids.indexOf(active);
    const page = 10;
    const moves: Record<string, number> = {
      ArrowDown: index + 1, ArrowUp: index - 1, PageDown: index + page, PageUp: index - page, Home: 0, End: ids.length - 1,
    };
    const next = moves[event.key];
    if (next !== undefined) moveTo(next, event.shiftKey);
    else if (event.key === " ") event.shiftKey ? extend(active) : toggle(active);
    else if (event.key === "Enter") show(active);
    else if (event.key.toLowerCase() === "a" && (event.ctrlKey || event.metaKey)) select(ids);
    else if (event.key === "Escape" && selected.size > 0) select([]);
    else if (event.key === "Delete") void deleteSkills(selected.size > 0 ? [...selected] : [active]);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const allOn = ids.length > 0 && ids.every((id) => selected.has(id));
  return (
    <div
      ref={table}
      class={`table ${layout}`}
      style={{ "--marks": `${agents.length * 1.75 + (hidden.length > 0 ? 1.75 : 0)}rem` }}
      role="grid"
      aria-label={t.nav.skills}
      aria-multiselectable="true"
      aria-rowcount={items.length + 1}
      onKeyDown={onKeyDown}
      onFocusIn={(event) => (hadFocus.current = (event.target as HTMLElement).classList.contains("row"))}
      onFocusOut={(event) => {
        if (event.relatedTarget) hadFocus.current = false;
      }}
    >
      <div class="table-head" role="row" aria-rowindex={1}>
        <span role="columnheader" class="cell-check">
          <Check on={allOn} some={selected.size > 0} hideLabel label={t.skills.selectAll}
            onChange={(on) => select(on ? ids : [])} />
        </span>
        <span role="columnheader" class="cell-name">{t.skills.name}</span>
        <span role="columnheader" class="cell-marks">
          <MarkHeads agents={agents} codes={props.codes} />
        </span>
        <span role="columnheader" class="cell-used">{t.skills.lastUsed}</span>
        <span role="columnheader" class="cell-runs">{t.skills.runs}</span>
        <span role="columnheader" class="cell-cost" title={t.skills.costHint}>{t.skills.cost}</span>
      </div>
      <VirtualList
        items={items}
        height={height}
        keep={indexOf(active)}
        reveal={reveal}
        render={(item, index, top, size) => item.kind === "group" ? (
          <div key={`group ${item.key}`} class="group-row" role="row" aria-rowindex={index + 2} style={{ top: `${top}px`, height: `${size}px` }}>
            <span role="gridcell">{groupName(item.key)} <span class="count">{number(item.count)}</span></span>
          </div>
        ) : (
          <Row
            key={item.skill.id}
            skill={item.skill}
            index={index}
            top={top}
            size={size}
            agents={agents}
            hidden={hidden}
            codes={props.codes}
            chosen={selected.has(item.skill.id)}
            open={item.skill.id === open}
            active={item.skill.id === active}
            onCheck={(shift) => (shift ? extend(item.skill.id) : toggle(item.skill.id))}
            onOpen={() => show(item.skill.id)}
            onFocus={() => setCurrent(item.skill.id)}
          />
        )}
      />
    </div>
  );
}

let lastOpened: string | null = null;

function Row(props: {
  skill: SkillRow;
  index: number;
  top: number;
  size: number;
  agents: AgentRow[];
  hidden: AgentRow[];
  codes: Map<string, string>;
  chosen: boolean;
  open: boolean;
  active: boolean;
  onCheck: (shift: boolean) => void;
  onOpen: () => void;
  onFocus: () => void;
}) {
  const { skill } = props;
  const more = props.hidden.filter((agent) => skill.agents.includes(agent.id));
  return (
    <div
      class={`row${props.chosen ? " chosen" : ""}${props.open ? " open" : ""}${skill.off_id ? " is-off" : ""}`}
      role="row"
      aria-rowindex={props.index + 2}
      aria-selected={props.chosen}
      tabIndex={props.active ? 0 : -1}
      onFocus={props.onFocus}
      style={{ top: `${props.top}px`, height: `${props.size}px` }}
      onMouseDown={(event) => {
        // Shift-click selects rows, not text.
        if (event.shiftKey) event.preventDefault();
      }}
      onClick={(event) => {
        if ((event.target as HTMLElement).closest(".cell-check, .star")) return;
        if (event.shiftKey) props.onCheck(true);
        else if (event.metaKey || event.ctrlKey) props.onCheck(false);
        else props.onOpen();
      }}
    >
      <span
        role="gridcell"
        class="cell-check"
        onClick={(event) => props.onCheck(event.shiftKey)}
      >
        <span class="box" role="checkbox" aria-checked={props.chosen} aria-label={t.skills.select(skill.name)} />
      </span>
      <span role="gridcell" class="cell-name">
        <span class="row-title">
          <strong>{skill.name}</strong>
          <Badges skill={skill} />
          <button
            type="button"
            tabIndex={-1}
            class={`star${skill.starred ? " on" : ""}`}
            aria-label={skill.starred ? t.skills.unstar(skill.name) : t.skills.star(skill.name)}
            onClick={() => label([skill.id], { starred: !skill.starred })}
          >
            <Icon name="star" filled={skill.starred} />
          </button>
        </span>
        <span class="row-about">{skill.description ?? t.skills.noDescription}</span>
      </span>
      <span role="gridcell" class="cell-marks">
        <Marks skill={skill} agents={props.agents} codes={props.codes} />
        {props.hidden.length > 0 && (
          <span class="more-agents" title={more.map((agent) => agent.name).join(", ")}>
            {more.length > 0 ? `+${more.length}` : ""}
          </span>
        )}
      </span>
      <UsedCell skill={skill} />
      <span role="gridcell" class="cell-cost" title={t.skills.costFull(number(skill.cost.always), number(skill.cost.on_use))}>
        {compact(skill.cost.always)}
      </span>
    </div>
  );
}

function UsedCell({ skill }: { skill: SkillRow }) {
  const { usage } = skill;
  if (usage.quality === "none") {
    return (
      <>
        <span role="gridcell" class="cell-used muted" title={t.usage.noDataHint}>{t.usage.noData}</span>
        <span role="gridcell" class="cell-runs muted" aria-label={t.usage.noData}>–</span>
      </>
    );
  }
  return (
    <>
      <span role="gridcell" class="cell-used">{ago(usage.last_at) || t.usage.never}</span>
      <span role="gridcell" class="cell-runs" title={usage.quality === "estimate" ? t.usage.estimate : undefined}>
        {usage.quality === "estimate" && usage.runs > 0 ? "~" : ""}{compact(usage.runs)}
      </span>
    </>
  );
}

export function Badges({ skill }: { skill: SkillRow }) {
  return (
    <>
      {skill.problems.length > 0 && (
        <span class="badge problem" title={skill.problems.map((problem) => problemText(problem.kind)).join("\n")}>
          <Icon name="warning" />{t.skills.problem}
        </span>
      )}
      {hasUpdate(skill) && <span class="badge update">{t.skills.update}</span>}
      {skill.off_id && <span class="badge off">{t.skills.off}</span>}
    </>
  );
}

export function problemText(kind: string): string {
  return (t.problems as Record<string, { title: string }>)[kind]?.title ?? kind.replaceAll("_", " ");
}

// ---- Acting on several skills ----

function SelectionBar({ ids }: { ids: string[] }) {
  const selected = useStore((state) => state.selected);
  const [dialog, setDialog] = useState<"agents" | "tag" | "export" | null>(null);
  if (selected.size === 0) return null;
  const chosen = [...selected];
  const count = chosen.length;
  const outside = chosen.filter((id) => !ids.includes(id)).length;
  const clear = () => setState({ selected: new Set() });
  const canUpdate = chosen.some((id) => {
    const skill = getState().byId.get(id);
    return skill !== undefined && hasUpdate(skill);
  });
  return (
    <div class="selection-bar" role="region" aria-label={t.skills.selection}>
      <p>
        <strong>{t.skills.selected(count)}</strong>
        {outside > 0 && <span class="muted"> {t.skills.notShown(outside)}</span>}
      </p>
      <div class="selection-actions">
        <Button icon="plus" onClick={() => setDialog("agents")}>{t.skills.addToAgents}</Button>
        <Button icon="off" onClick={() => switchOff(chosen)}>{t.skills.switchOff}</Button>
        <Button icon="tag" onClick={() => setDialog("tag")}>{t.skills.tag}</Button>
        <Menu label={t.common.more} items={[
          { label: t.skills.update, icon: "update", disabled: !canUpdate, run: () => updateSkills(chosen) },
          { label: t.skills.export, icon: "folder", run: () => setDialog("export") },
        ]} />
        <Button kind="danger" icon="trash" onClick={() => deleteSkills(chosen)}>{t.skills.deleteN(count)}</Button>
      </div>
      <Button kind="quiet" icon="close" label={t.skills.clearSelection} onClick={clear} />
      {dialog === "agents" && (
        <PickAgentsDialog title={t.skills.addToAgentsTitle(count)} action={t.picker.addTo} onClose={() => setDialog(null)}
          onPick={(targets, mode) => deploy(chosen, targets, mode)}>
          {chosen.some((id) => id.startsWith("disk:")) && <p>{t.skills.adoptFirst}</p>}
        </PickAgentsDialog>
      )}
      {dialog === "tag" && <TagDialog ids={chosen} onClose={() => setDialog(null)} />}
      {dialog === "export" && <ExportDialog ids={chosen} onClose={() => setDialog(null)} />}
    </div>
  );
}

function TagDialog({ ids, onClose }: { ids: string[]; onClose: () => void }) {
  const skills = useStore((state) => state.skills) ?? [];
  const [text, setText] = useState("");
  const all = [...new Set(skills.flatMap((skill) => skill.tags))].sort((a, b) => a.localeCompare(b));
  const chosen = skills.filter((skill) => ids.includes(skill.id));
  const start = (tag: string) => chosen.filter((skill) => skill.tags.includes(tag)).length;
  const [changes, setChanges] = useState<Map<string, boolean>>(new Map());
  const save = async () => {
    const add = new Set(text.split(",").map((tag) => tag.trim()).filter(Boolean));
    const remove: string[] = [];
    changes.forEach((on, tag) => (on ? add.add(tag) : remove.push(tag)));
    if (add.size + remove.length > 0 && !(await label(ids, { add_tags: [...add], remove_tags: remove }))) return;
    onClose();
  };
  return (
    <Dialog
      title={t.skills.tagTitle(ids.length)}
      onClose={onClose}
      onSubmit={save}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" onClick={save}>{t.common.save}</Button>
        </>
      }
    >
      <TextField autoFocus label={t.skills.newTags} hint={t.skills.newTagsHint} value={text} onInput={setText} />
      {all.length > 0 && (
        <fieldset class="tag-list">
          <legend>{t.skills.yourTags}</legend>
          {all.map((tag) => {
            const count = start(tag);
            const on = changes.get(tag) ?? count === chosen.length;
            return (
              <Check key={tag} on={on} some={!changes.has(tag) && count > 0} label={tag}
                onChange={(next) => setChanges(new Map(changes).set(tag, next))} />
            );
          })}
        </fieldset>
      )}
    </Dialog>
  );
}

export function ExportDialog({ ids, onClose }: { ids: string[]; onClose: () => void }) {
  const [folder, setFolder] = useState("~/Downloads");
  const size = ids.reduce((sum, id) => sum + (getState().byId.get(id)?.bytes ?? 0), 0);
  const submit = async () => {
    if (folder.trim() && (await exportSkills(ids, folder.trim()))) onClose();
  };
  return (
    <Dialog
      title={t.skills.exportTitle(ids.length)}
      onClose={onClose}
      onSubmit={submit}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" disabled={!folder.trim()} onClick={submit}>{t.skills.export}</Button>
        </>
      }
    >
      <p>{t.skills.exportText(bytes(size))}</p>
      <TextField autoFocus mono label={t.common.folder} value={folder} onInput={setFolder} />
    </Dialog>
  );
}

export function skillHref(id: string): string {
  return href("skills", id);
}
