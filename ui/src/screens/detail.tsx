// One skill: who has it, what it says, its files, history and source.

import { useEffect, useMemo, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { adopt, canChange, checkUpdates, deleteSkills, deploy, label, reveal, sayKept, switchOff, switchOn, undeploy, updateSkills } from "../actions.ts";
import { ApiError, call, type AgentRow, type SkillDetail, type SkillRow, type Source, type Target } from "../api.ts";
import { hasUpdate, sourceKey } from "../lib/filter.ts";
import { ago, bytes, dateTime, list, number } from "../lib/format.ts";
import { isTooLong, renderMarkdown, safeLink } from "../lib/markdown.ts";
import { presenceOf } from "../lib/presence.ts";
import { OWN_KEYS } from "../lib/utils.ts";
import { PickAgentsDialog } from "../parts/agent-picker.tsx";
import { Button, CopyButton, Empty, Findings, Loaded, Loading, Note, Path, Switch, Tabs, TextField } from "../parts/basics.tsx";
import { FileChanges } from "../parts/diff-view.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { Icon } from "../parts/icons.tsx";
import { Mark, useCodes } from "../parts/marks.tsx";
import { Menu, type MenuItem } from "../parts/menu.tsx";
import { go, href, replace, setGuard } from "../router.ts";
import { ask, change, messageOf, reload, say, sayError, useLoad, useStore, withConfirm } from "../store.ts";
import { t } from "../text/index.ts";
import { Badge } from "../ui/badge.tsx";
import { buttonVariants } from "../ui/button.tsx";
import { Input, Label, Textarea } from "../ui/input.tsx";
import { Badges, ExportDialog } from "./skills.tsx";

const TABS = ["overview", "document", "files", "versions", "updates"] as const;

export function Detail({ id, tab, rest }: { id: string; tab: string; rest: string[] }) {
  const row = useStore((state) => state.byId.get(id));
  const ready = useStore((state) => state.skills !== null);
  // Any change to the row means the files may have changed too.
  const { data, error, reload: again } = useLoad(() => call("skills.get", { id }), [id, row?.content_hash]);
  const [exporting, setExporting] = useState(false);
  const top = useRef<HTMLElement>(null);
  const name = useRef("");
  if (row) name.current = row.name;

  useEffect(() => {
    top.current?.querySelector<HTMLElement>("h2")?.focus({ preventScroll: true });
  }, []);
  const close = () => go("skills");
  const onKeyDown = (event: KeyboardEvent) => {
    const typing = (event.target as HTMLElement).closest(OWN_KEYS);
    if (event.key === "Escape" && !typing) close();
  };

  if (ready && !row) return <Gone name={name.current} />;
  const skill = row ?? data;
  if (!skill) return <section className="detail scroll" data-scroll>{error ? <Empty title={t.common.couldNotLoad} text={error} /> : <Loading />}</section>;

  const current = TABS.find((item) => item === tab) ?? "overview";
  const can = canChange(skill);
  const items: MenuItem[] = [
    { label: t.detail.reveal, icon: "folder", run: () => reveal(id).catch(sayError) },
    { label: t.skills.export, icon: "file", run: () => setExporting(true) },
  ];
  if (can && !skill.off_id) items.push({ label: t.skills.switchOff, icon: "off", run: () => switchOff([id]) });
  if (skill.managed_by === "disk" && !skill.off_id) {
    items.push({
      label: t.detail.adopt,
      icon: "skills",
      run: () => change(async () => {
        const next = await adopt(id);
        await reload("skills");
        replace("skills", next);
        return { text: t.detail.adopted(skill.name) };
      }),
    });
  }
  if (can) items.push({ label: t.common.delete, icon: "trash", danger: true, run: async () => {
    if (await deleteSkills([id])) close();
  } });

  return (
    <section className="detail scroll" data-scroll ref={top} aria-label={skill.name} onKeyDown={onKeyDown}>
      <header className="detail-head">
        <div className="detail-title">
          <a className={buttonVariants({ variant: "ghost", size: "icon-sm", className: "back" })} href="#/skills" aria-label={t.detail.back} title={t.detail.back}><Icon name="back" /></a>
          <h2 tabIndex={-1}>{skill.name}</h2>
          <button
            type="button"
            className={`star${skill.starred ? " on" : ""}`}
            aria-label={skill.starred ? t.skills.unstar(skill.name) : t.skills.star(skill.name)}
            aria-pressed={skill.starred}
            onClick={() => label([id], { starred: !skill.starred })}
          >
            <Icon name="star" filled={skill.starred} />
          </button>
          <span className="detail-tools">
            <Menu small label={t.detail.actions} items={items} />
            <a className={buttonVariants({ variant: "ghost", size: "icon-sm", className: "close" })} href="#/skills" aria-label={t.common.close} title={t.common.close}><Icon name="close" /></a>
          </span>
        </div>
        <p className="detail-meta">
          <Badges skill={skill} />
          <span>{t.managed[skill.managed_by]}</span>
          <Path path={skill.path} />
        </p>
        <Tabs
          label={t.detail.parts}
          value={current}
          tabs={TABS.map((item) => ({
            id: item,
            label: t.detail.tabs[item],
            href: item === "overview" ? href("skills", id) : href("skills", id, item),
            ...(item === "files" ? { count: skill.files } : {}),
          }))}
        />
      </header>
      <div className="detail-body">
        {current === "overview" && <Overview skill={skill} detail={data} />}
        {current === "document" && (
          <Loaded data={data} error={error} retry={again}>{(detail) => <Document detail={detail} />}</Loaded>
        )}
        {current === "files" && (
          <Loaded data={data} error={error} retry={again}>
            {(detail) => <Files detail={detail} path={rest.join("/")} onSaved={again} />}
          </Loaded>
        )}
        {current === "versions" && (
          <Loaded data={data} error={error} retry={again}>{(detail) => <Versions detail={detail} onRestored={again} />}</Loaded>
        )}
        {current === "updates" && <Updates skill={skill} />}
      </div>
      {exporting && <ExportDialog ids={[id]} onClose={() => setExporting(false)} />}
    </section>
  );
}

function Gone({ name }: { name: string }) {
  // Switching off, or moving to the library, gives a skill another id.
  const moved = useStore((state) => (name ? state.skills?.find((skill) => skill.name === name) : undefined));
  return (
    <section className="detail scroll" data-scroll>
      <Empty title={t.detail.goneTitle} text={t.detail.goneText}>
        {moved && <Button kind="main" onClick={() => replace("skills", moved.id)}>{t.detail.openOther(moved.name)}</Button>}
        <Button onClick={() => go("skills")}>{t.detail.back}</Button>
      </Empty>
    </section>
  );
}

// ---- Overview ----

function Overview({ skill, detail }: { skill: SkillRow; detail: SkillDetail | null }) {
  return (
    <>
      {skill.off_id && (
        <Note>
          {t.detail.isOff} <Button small onClick={() => switchOn(skill)}>{t.skills.switchOn}</Button>
        </Note>
      )}
      <Problems skill={skill} />
      <p className="about">{skill.description ?? t.skills.noDescription}</p>
      <AgentSwitches skill={skill} detail={detail} />
      <Facts skill={skill} />
      <Labels skill={skill} />
    </>
  );
}

function Problems({ skill }: { skill: SkillRow }) {
  if (skill.problems.length === 0) return null;
  const known = t.problems as Record<string, { title: string; fix: string }>;
  return (
    <Note tone="warning">
      <ul className="plain">
        {skill.problems.map((problem) => (
          <li key={problem.kind}>
            <strong>{known[problem.kind]?.title ?? problem.kind.replaceAll("_", " ")}</strong> {known[problem.kind]?.fix}
            {problem.detail && <code className="problem-detail">{problem.detail}</code>}
          </li>
        ))}
      </ul>
    </Note>
  );
}

function AgentSwitches({ skill, detail }: { skill: SkillRow; detail: SkillDetail | null }) {
  const agents = useStore((state) => state.shown);
  const projects = useStore((state) => state.projects) ?? [];
  const byName = useStore((state) => state.byName);
  const codes = useCodes();
  const [picking, setPicking] = useState(false);
  const plugin = skill.managed_by === "plugin";
  const locked = plugin || skill.off_id !== null;

  /** The library's own copy of the row, moving it there first if needed. */
  const libraryId = async () => {
    if (skill.managed_by === "library") return skill.id;
    const next = await adopt(skill.id);
    await reload("skills");
    replace("skills", next);
    say(t.detail.adopted(skill.name));
    return next;
  };
  const flip = async (agent: AgentRow, on: boolean) => {
    if (!on) return void (await undeploy([skill.id], [{ agent_id: agent.id }]));
    try {
      await deploy([await libraryId()], [{ agent_id: agent.id }]);
    } catch (error) {
      sayError(error);
    }
  };
  const inProjects = skill.locations.filter((place) => place.origin === "project");
  const everywhere = agents.filter((agent) => skill.agents.includes(agent.id)).length;

  return (
    <section className="part">
      <div className="part-head">
        <h3>{t.detail.agents} <span className="count">{t.detail.nOfM(everywhere, agents.length)}</span></h3>
        {!locked && <Button small icon="plus" onClick={() => setPicking(true)}>{t.detail.addMany}</Button>}
      </div>
      {plugin && <p className="muted">{t.detail.pluginText}</p>}
      <ul className="agent-switches">
        {agents.map((agent) => {
          const state = presenceOf(skill, agent.id, byName);
          const places = skill.locations.filter((place) => place.agents.includes(agent.id) && place.origin !== "project");
          const shared = [...new Set(places.flatMap((place) => detail?.shared_with[place.path] ?? place.agents))]
            .filter((id) => id !== agent.id)
            .map((id) => agents.find((item) => item.id === id)?.name)
            .filter((name) => name !== undefined);
          return (
            <li key={agent.id} className={state}>
              <Mark code={codes.get(agent.id) ?? ""} state={state} />
              <div>
                <span className="agent-name">{agent.name}</span>
                <span className="agent-state">{t.presence[state]}{shared.length > 0 && `, ${t.detail.sharedWith(list(shared))}`}</span>
              </div>
              <Switch
                on={places.length > 0 && skill.off_id === null}
                label={t.detail.useIn(agent.name)}
                hideLabel
                disabled={locked || state === "plugin"}
                title={plugin ? t.detail.pluginText : skill.off_id ? t.detail.isOff : undefined}
                onChange={(on) => flip(agent, on)}
              />
            </li>
          );
        })}
      </ul>
      {agents.length === 0 && <p className="muted">{t.agents.noneInstalled}</p>}
      {inProjects.length > 0 && (
        <>
          <h4>{t.detail.inProjects}</h4>
          <ul className="places">
            {inProjects.map((place) => {
              const project = projects.find((item) => item.id === place.project_id);
              const targets: Target[] = place.agents.map((agent_id) =>
                ({ agent_id, ...(place.project_id ? { project_id: place.project_id } : {}) }));
              return (
                <li key={place.path}>
                  <div>
                    <strong>{project?.name ?? t.nav.projects}</strong> <Path path={place.path} />
                  </div>
                  {!locked && targets.length > 0 && (
                    <Button small kind="quiet" onClick={() => undeploy([skill.id], targets)}>{t.common.remove}</Button>
                  )}
                </li>
              );
            })}
          </ul>
        </>
      )}
      {picking && (
        <PickAgentsDialog
          title={t.skills.addToAgentsTitle(1)}
          action={t.picker.addTo}
          onClose={() => setPicking(false)}
          onPick={async (targets, mode) => deploy([await libraryId()], targets, mode)}
        >
          {skill.managed_by === "disk" && <p>{t.skills.adoptFirst}</p>}
        </PickAgentsDialog>
      )}
    </section>
  );
}

function Facts({ skill }: { skill: SkillRow }) {
  const { usage, cost } = skill;
  const presets = useStore((state) => state.presets) ?? [];
  const inPresets = presets.filter((preset) => skill.presets.includes(preset.id) || (skill.slug !== null && preset.slugs.includes(skill.slug)));
  return (
    <section className="part">
      <h3>{t.detail.use}</h3>
      <dl className="facts">
        <div>
          <dt>{t.skills.lastUsed}</dt>
          <dd>
            {usage.quality === "none" ? t.usage.noData : usage.last_at ? <time title={dateTime(usage.last_at)}>{ago(usage.last_at)}</time> : t.usage.never}
          </dd>
        </div>
        <div>
          <dt>{t.skills.runs}</dt>
          <dd>{usage.quality === "none" ? t.usage.noDataHint : t.usage.runsText(number(usage.runs), number(usage.runs_30d), usage.quality === "estimate")}</dd>
        </div>
        <div>
          <dt>{t.skills.cost}</dt>
          <dd>{t.skills.costFull(number(cost.always), number(cost.on_use))}</dd>
        </div>
        <div><dt>{t.skills.size}</dt><dd>{t.detail.filesAndSize(skill.files, bytes(skill.bytes))}</dd></div>
        {inPresets.length > 0 && (
          <div><dt>{t.nav.presets}</dt><dd><a href="#/presets">{list(inPresets.map((preset) => preset.name))}</a></dd></div>
        )}
      </dl>
    </section>
  );
}

function Labels({ skill }: { skill: SkillRow }) {
  const all = useStore((state) => state.skills) ?? [];
  const [tag, setTag] = useState("");
  const [note, setNote] = useState(skill.note);
  const [saved, setSaved] = useState(true);
  const known = useMemo(() => [...new Set(all.flatMap((item) => item.tags))].filter((item) => !skill.tags.includes(item)), [all, skill.tags]);
  const add = async (event: FormEvent) => {
    event.preventDefault();
    const tags = tag.split(",").map((item) => item.trim()).filter(Boolean);
    if (tags.length > 0 && (await label([skill.id], { add_tags: tags }))) setTag("");
  };
  const saveNote = async () => {
    if (note !== skill.note) setSaved(await label([skill.id], { note }));
    else setSaved(true);
  };
  return (
    <section className="part">
      <h3>{t.detail.yours}</h3>
      <div className="field">
        <span className="field-label">{t.detail.tags}</span>
        <div className="tag-edit">
          {skill.tags.map((item) => (
            <Badge key={item} variant="secondary" className="tag">
              {item}
              <button type="button" aria-label={t.detail.removeTag(item)} title={t.detail.removeTag(item)}
                onClick={() => label([skill.id], { remove_tags: [item] })}><Icon name="close" /></button>
            </Badge>
          ))}
          <form onSubmit={add}>
            <Input className="h-7 w-36" list="known-tags" aria-label={t.detail.addTag} placeholder={t.detail.addTag} value={tag}
              onChange={(event) => setTag(event.currentTarget.value)} />
            <datalist id="known-tags">{known.map((item) => <option key={item} value={item} />)}</datalist>
            {tag.trim() && <Button small type="submit">{t.common.add}</Button>}
          </form>
        </div>
      </div>
      <div className="field">
        <Label htmlFor="skill-note">{t.detail.note}</Label>
        <Textarea id="skill-note" rows={2} value={note} placeholder={t.detail.noteHint}
          onChange={(event) => {
            setNote(event.currentTarget.value);
            setSaved(false);
          }}
          onBlur={saveNote} />
        {!saved && <Button small onClick={saveNote}>{t.detail.saveNote}</Button>}
      </div>
    </section>
  );
}

// ---- Document and files ----

function Document({ detail }: { detail: SkillDetail }) {
  const content = useMemo(() => renderMarkdown(detail.document), [detail.document]);
  if (!detail.document.trim()) return <Empty title={t.detail.emptyDocument} />;
  return (
    <>
      <div className="document">{content}</div>
      {isTooLong(detail.document) && <p className="muted">{t.detail.shortened}</p>}
    </>
  );
}

function Files({ detail, path, onSaved }: { detail: SkillDetail; path: string; onSaved: () => Promise<void> }) {
  const chosen = detail.file_list.find((file) => file.path === path);
  if (detail.file_list.length === 0) return <Empty title={t.detail.noFiles} />;
  if (path && chosen) return <FileView key={path} detail={detail} path={path} onSaved={onSaved} />;
  return (
    <ul className="lines framed file-list">
      {detail.file_list.map((file) => (
        <li key={file.path}>
          <a href={href("skills", detail.id, "files", ...file.path.split("/"))}><Icon name="file" /><span>{file.path}</span></a>
          {file.executable && <Badge variant="outline">{t.detail.program}</Badge>}
          <span className="muted">{bytes(file.bytes)}</span>
        </li>
      ))}
    </ul>
  );
}

function FileView({ detail, path, onSaved }: { detail: SkillDetail; path: string; onSaved: () => Promise<void> }) {
  const { data, error, reload: again } = useLoad(() => call("skills.read_file", { id: detail.id, path }), [detail.id, path]);
  const [draft, setDraft] = useState<string | null>(null);
  const [stale, setStale] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const hash = useRef(detail.content_hash);
  const editing = draft !== null;
  const dirty = editing && draft !== data?.text;

  useEffect(() => {
    if (!dirty) return;
    setGuard(() => ask({ title: t.detail.leaveTitle, text: t.detail.leaveText(path), action: t.detail.leave, danger: true }));
    return () => setGuard(null);
  }, [dirty]);

  const begin = () => {
    hash.current = detail.content_hash;
    setDraft(data?.text ?? "");
  };
  const save = async (force = false) => {
    setProblem(null);
    try {
      if (force) hash.current = (await call("skills.get", { id: detail.id })).content_hash;
      const result = await call("skills.edit", { id: detail.id, path, text: draft ?? "", expected_hash: hash.current });
      hash.current = result.content_hash;
      setStale(false);
      setGuard(null);
      setDraft(null);
      await again();
      say(t.detail.saved(path));
      sayKept(result.kept_copies);
      await Promise.all([reload("skills"), onSaved()]);
    } catch (failure) {
      if (failure instanceof ApiError && failure.code === "conflict") setStale(true);
      else setProblem(messageOf(failure));
    }
  };
  const discard = async () => {
    if (dirty && !(await ask({ title: t.detail.leaveTitle, text: t.detail.leaveText(path), action: t.detail.leave, danger: true }))) return;
    setDraft(null);
    setStale(false);
    await again();
  };

  return (
    <div className="file-view">
      <div className="file-bar">
        <a href={href("skills", detail.id, "files")}><Icon name="back" />{t.detail.allFiles}</a>
        <span className="path">{path}</span>
        <span className="file-actions">
          {editing ? (
            <>
              <Button small onClick={discard}>{t.common.cancel}</Button>
              <Button small kind="main" disabled={!dirty} onClick={() => save()}>{t.common.save}</Button>
            </>
          ) : data?.text != null && canChange(detail) && !detail.off_id && (
            <Button small onClick={begin}>{t.common.edit}</Button>
          )}
        </span>
      </div>
      {stale && (
        <Note tone="warning">
          <p><strong>{t.detail.staleTitle}</strong> {t.detail.staleText}</p>
          <p className="note-actions">
            <CopyButton text={draft ?? ""} />
            <Button small onClick={async () => {
              setDraft(null);
              setStale(false);
              await Promise.all([again(), onSaved()]);
            }}>{t.detail.loadNew}</Button>
            <Button small kind="danger" onClick={() => save(true)}>{t.detail.saveAnyway}</Button>
          </p>
        </Note>
      )}
      {problem && <Note tone="danger">{problem}</Note>}
      <Loaded data={data} error={error} retry={again}>
        {(file) => editing ? (
          <Textarea
            className="editor min-h-[60vh] font-mono text-[0.8125rem] leading-normal md:text-[0.8125rem]"
            aria-label={path}
            spellCheck={false}
            value={draft}
            onChange={(event) => setDraft(event.currentTarget.value)}
            onKeyDown={(event) => {
              if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
                event.preventDefault();
                if (dirty) void save();
              }
            }}
          />
        ) : file.text === null ? (
          <Empty title={file.reason === "too_large" ? t.detail.tooLarge : t.detail.binary} text={t.detail.useFolder}>
            <Button onClick={() => reveal(detail.id)}>{t.detail.reveal}</Button>
          </Empty>
        ) : (
          <pre className="source" tabIndex={0}><code>{file.text}</code></pre>
        )}
      </Loaded>
    </div>
  );
}

// ---- Versions ----

function Versions({ detail, onRestored }: { detail: SkillDetail; onRestored: () => Promise<void> }) {
  if (detail.versions.length === 0) {
    return <Empty title={t.versions.noneTitle} text={detail.managed_by === "library" ? t.versions.noneText : t.versions.notLibrary} />;
  }
  const reasons = t.versions.reasons as Record<string, string>;
  return (
    <>
      <p className="muted mb-3">{t.versions.about}</p>
      <ul className="lines framed">
        {detail.versions.map((version) => (
          <li key={version.id}>
            <div>
              <strong>{ago(version.at)}</strong>
              <span className="muted">{dateTime(version.at)}. {reasons[version.reason] ?? version.reason}</span>
            </div>
            {version.content_hash === detail.content_hash ? <span className="muted">{t.versions.same}</span> : (
              <Button small onClick={async () => {
                await change(async () => {
                  const { kept_copies } = await call("skills.restore_version", { id: detail.id, version_id: version.id });
                  sayKept(kept_copies);
                  return { text: t.versions.restored(ago(version.at)) };
                });
                await onRestored();
              }}>{t.versions.restore}</Button>
            )}
          </li>
        ))}
      </ul>
    </>
  );
}

// ---- Source and updates ----

function Updates({ skill }: { skill: SkillRow }) {
  const [editing, setEditing] = useState(false);
  const available = hasUpdate(skill);
  const { source } = skill;
  const statuses = t.updates.statuses as Record<string, string>;
  if (skill.managed_by !== "library") {
    return <Empty title={t.updates.notLibraryTitle} text={skill.managed_by === "plugin" ? t.detail.pluginText : t.updates.notLibraryText} />;
  }
  const page = source?.url ? safeLink(source.url) : null;
  return (
    <>
      <section className="part">
        <div className="part-head">
          <h3>{t.updates.source}</h3>
          <Button small onClick={() => setEditing(true)}>{source?.url ? t.common.change : t.updates.addSource}</Button>
        </div>
        {source?.url ? (
          <dl className="facts">
            <div><dt>{t.updates.kinds[source.kind]}</dt>
              <dd>{page ? <a href={page} target="_blank" rel="noopener noreferrer">{sourceKey(source) || source.url}</a> : <Path path={source.url} />}</dd></div>
            {source.subpath && <div><dt>{t.common.folder}</dt><dd className="path">{source.subpath}</dd></div>}
            {source.reference && <div><dt>{t.updates.branch}</dt><dd className="path">{source.reference}</dd></div>}
            {source.revision && <div><dt>{t.updates.revision}</dt><dd className="path">{source.revision.slice(0, 12)}</dd></div>}
          </dl>
        ) : <p className="muted">{t.updates.noSource}</p>}
      </section>
      <section className="part">
        <div className="part-head">
          <h3>{statuses[skill.update_status ?? "unknown"] ?? skill.update_status}</h3>
          {source?.url && <Button small icon="refresh" onClick={() => checkUpdates([skill.id])}>{t.updates.checkOne}</Button>}
        </div>
        {skill.update_detail && <p className="muted">{skill.update_detail}</p>}
        {available && <UpdatePreview key={skill.content_hash} skill={skill} />}
      </section>
      {editing && <SourceDialog skill={skill} onClose={() => setEditing(false)} />}
    </>
  );
}

function UpdatePreview({ skill }: { skill: SkillRow }) {
  const { data, error, reload: again } = useLoad(() => call("updates.preview", { id: skill.id }), [skill.id]);
  return (
    <Loaded data={data} error={error} retry={again}>
      {(preview) => (
        <>
          {preview.loses.length > 0 && (
            <Note tone="warning">
              <p>{t.updates.loses}</p>
              <ul className="details">{preview.loses.map((path) => <li key={path}>{path}</li>)}</ul>
            </Note>
          )}
          <h4>{t.safety.title}</h4>
          <Findings findings={preview.findings} />
          <h4>{t.updates.changes(preview.changes.length)}</h4>
          <FileChanges changes={preview.changes} />
          <p><Button kind="main" icon="update" onClick={() => updateSkills([skill.id])}>{t.updates.updateThis}</Button></p>
        </>
      )}
    </Loaded>
  );
}

function SourceDialog({ skill, onClose }: { skill: SkillRow; onClose: () => void }) {
  const [url, setUrl] = useState(skill.source?.url ?? "");
  const [subpath, setSubpath] = useState(skill.source?.subpath ?? "");
  const [reference, setReference] = useState(skill.source?.reference ?? "");
  const save = (source: Source | null) => change(async () => {
    const result = await withConfirm(t.common.save, () => call("updates.set_source", { id: skill.id, source }));
    if (result) onClose();
    return result && { text: source ? t.updates.sourceSaved : t.updates.sourceRemoved };
  });
  const submit = () => {
    if (!url.trim()) return undefined;
    const local = /^[~/.]|^[a-z]:\\/i.test(url.trim());
    return save({
      kind: local ? "local" : skill.source?.url === url.trim() ? skill.source.kind : "git",
      url: url.trim(),
      subpath: subpath.trim() || null,
      reference: reference.trim() || null,
      revision: null,
    });
  };
  return (
    <Dialog
      title={t.updates.source}
      onClose={onClose}
      onSubmit={submit}
      footer={
        <>
          {skill.source?.url && <Button kind="quiet" onClick={() => save(null)}>{t.updates.removeSource}</Button>}
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" disabled={!url.trim()} onClick={submit}>{t.common.save}</Button>
        </>
      }
    >
      <TextField autoFocus mono label={t.updates.address} hint={t.updates.addressHint} value={url} onInput={setUrl} />
      <TextField mono label={t.updates.subpath} value={subpath} onInput={setSubpath} />
      <TextField mono label={t.updates.branch} value={reference} onInput={setReference} />
    </Dialog>
  );
}
