// Getting skills: one field for an address or a search, the skills.sh boards,
// and a look inside before anything is installed.

import { useEffect, useRef, useState } from "react";
import { call, type Finding, type MarketSkill, type Preview, type PreviewSkill } from "../api.ts";
import { detect } from "../lib/detect.ts";
import { sourceKey } from "../lib/filter.ts";
import { bytes, compact, list } from "../lib/format.ts";
import { AgentPicker, usePicked } from "../parts/agent-picker.tsx";
import { Button, Check, Choice, Empty, Findings, Head, Loaded, Loading, Note, Section } from "../parts/basics.tsx";
import { FoundSkills } from "../parts/found.tsx";
import { Icon } from "../parts/icons.tsx";
import { go } from "../router.ts";
import { ask, change, messageOf, sayError, useLoad, useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { Badge } from "../ui/badge.tsx";
import { Input } from "../ui/input.tsx";

type Board = "hot" | "trending" | "all";

const EXAMPLES = { test: "test a web app", review: "code review", slides: "make slides", notes: "release notes" };

/** `project` asks for ideas for that project instead of a search. */
export function InstallScreen({ project }: { project?: string | undefined }) {
  const [text, setText] = useState("");
  const [preview, setPreview] = useState<Preview | null>(null);
  const [looking, setLooking] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const kind = detect(text);
  const open = useRef<string | null>(null);
  const turn = useRef(0);
  const field = useRef<HTMLInputElement>(null);

  // Leaving the page throws away what was downloaded for the preview.
  const cancel = () => {
    turn.current += 1;
    if (open.current) call("install.cancel", { preview_id: open.current }).catch(() => {});
    open.current = null;
  };
  useEffect(() => cancel, []);

  const look = async (from: string) => {
    cancel();
    const mine = turn.current;
    setError(null);
    setPreview(null);
    setLooking(from);
    try {
      const found = await call("install.preview", { from });
      if (mine !== turn.current) {
        call("install.cancel", { preview_id: found.preview_id }).catch(() => {});
        return;
      }
      open.current = found.preview_id;
      setPreview(found);
    } catch (failure) {
      if (mine === turn.current) setError(messageOf(failure));
    }
    if (mine === turn.current) setLooking(null);
  };
  /** Takes the text from the field itself, which may be newer than the last drawing. */
  const submit = (entered: string) => {
    const kind = detect(entered);
    if (kind === "empty" || kind === "search") {
      setQuery(entered.trim());
      if (project) go("install");
    }
    else void look(entered.trim());
  };
  const back = () => {
    cancel();
    setPreview(null);
    setLooking(null);
  };

  if (preview) {
    return <PreviewPage preview={preview} onBack={back} onDone={() => {
      open.current = null;
      setPreview(null);
      go("skills");
    }} />;
  }
  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.install} about={t.install.about} />
      <form className="install-field" onSubmit={(event) => {
        event.preventDefault();
        submit(field.current!.value);
      }}>
        <Input
          ref={field}
          className="h-10"
          type="text"
          aria-label={t.install.field}
          aria-describedby="install-hint"
          placeholder={t.install.placeholder}
          value={text}
          autoComplete="off"
          spellCheck={false}
          onChange={(event) => setText(event.currentTarget.value)}
        />
        <Button kind="main" type="submit" className="h-10" icon={kind === "search" || kind === "empty" ? "search" : undefined} disabled={looking !== null}>
          {kind === "search" || kind === "empty" ? t.common.search : t.install.look}
        </Button>
        <p className="hint" id="install-hint">{t.install.hints[kind]}</p>
        {kind === "empty" && !project && (
          <p className="examples">
            <span className="muted">{t.find.examples}</span>
            {(Object.keys(EXAMPLES) as (keyof typeof EXAMPLES)[]).map((key) => (
              <Button key={key} small onClick={() => {
                // skills.sh knows English words best.
                setText(EXAMPLES[key]);
                submit(EXAMPLES[key]);
              }}>{t.find.example[key]}</Button>
            ))}
          </p>
        )}
      </form>
      {error && <Note tone="danger"><strong>{t.install.failed}</strong> {error}</Note>}
      {looking !== null ? (
        <div className="looking" role="status">
          <p>{t.install.looking(looking)}</p>
          <Loading />
          <Button onClick={back}>{t.common.cancel}</Button>
        </div>
      ) : (
        <>
          {!query && !project && <NewInRepos onLook={look} />}
          {project ? <IdeasFor id={project} onLook={look} /> : query ? (
            <Results query={query} onLook={look} onClear={() => {
              setQuery("");
              setText("");
            }} />
          ) : <Market onLook={look} />}
        </>
      )}
    </div>
  );
}

function NewInRepos({ onLook }: { onLook: (from: string) => Promise<void> }) {
  const { data, reload } = useLoad(() => call("repos.list", {}), []);
  const repos = (data ?? []).filter((repo) => repo.new_skills.length > 0);
  if (repos.length === 0) return null;
  return (
    <Section flush title={t.install.newInRepos}>
      <ul className="lines">
        {repos.map((repo) => (
          <li key={repo.url}>
            <div>
              <strong>{shortUrl(repo.url)}</strong>
              <ul className="chips">
                {repo.new_skills.map((skill) => (
                  <li key={skill.subpath}>
                    {skill.name}
                    <button type="button" aria-label={t.install.dismiss(skill.name)} title={t.install.dismiss(skill.name)}
                      onClick={() => call("repos.dismiss", { url: repo.url, subpath: skill.subpath }).then(reload, sayError)}>
                      <Icon name="close" />
                    </button>
                  </li>
                ))}
              </ul>
            </div>
            <Button small onClick={() => onLook(repo.url)}>{t.install.look}</Button>
          </li>
        ))}
      </ul>
    </Section>
  );
}

function shortUrl(url: string): string {
  return sourceKey({ kind: "git", url, reference: null, subpath: null, revision: null });
}

function Results({ query, onLook, onClear }: { query: string; onLook: (from: string) => Promise<void>; onClear: () => void }) {
  const { data, error, loading, reload } = useLoad(() => call("market.find", { need: query }), [query]);
  return (
    <>
      <div className="results-head">
        <h2>{t.install.resultsFor(query)}</h2>
        <Button small onClick={onClear}>{t.install.clearSearch}</Button>
      </div>
      {loading ? <Loading /> : (
        <Loaded data={data} error={error} retry={reload}>
          {(found) => <FoundSkills found={found} onLook={onLook} />}
        </Loaded>
      )}
    </>
  );
}

/** Skills that fit what a project is made with. */
function IdeasFor({ id, onLook }: { id: string; onLook: (from: string) => Promise<void> }) {
  const name = useStore((state) => state.projects?.find((project) => project.id === id)?.name) ?? "";
  const { data, error, loading, reload } = useLoad(() => call("projects.ideas", { id }), [id]);
  const back = <Button small onClick={() => go("install")}>{t.find.back}</Button>;
  return (
    <>
      <div className="results-head">
        <div>
          <h2>{t.find.ideasTitle(name)}</h2>
          <p className="muted">{t.find.ideasAbout}</p>
        </div>
        {back}
      </div>
      {loading ? <Loading /> : (
        <Loaded data={data} error={error} retry={reload}>
          {(ideas) => ideas.uses.length === 0 ? <Empty title={t.find.usesNone} text={t.find.usesNoneText}>{back}</Empty> : (
            <>
              <p className="uses">
                <span className="muted">{t.find.uses}</span>
                {ideas.uses.map((one) => <Badge key={one.name} variant="secondary" title={one.file}>{one.name}</Badge>)}
              </p>
              <FoundSkills found={ideas} onLook={onLook} />
            </>
          )}
        </Loaded>
      )}
    </>
  );
}

function Market({ onLook }: { onLook: (from: string) => Promise<void> }) {
  const [board, setBoard] = useState<Board>("hot");
  const { data, error, loading, reload } = useLoad<MarketSkill[]>(() => call("market.board", { board }), [board]);
  return (
    <Section
      flush={!loading && error === null && data !== null && data.length > 0}
      title="skills.sh"
      actions={(
        <Choice label={t.install.board} value={board} onChange={(value) => setBoard(value as Board)}
          options={(["hot", "trending", "all"] as const).map((value) => ({ value, label: t.install.boards[value] }))} />
      )}
    >
      {loading ? <Loading /> : (
        <Loaded data={data} error={error} retry={reload}>
          {(skills) => skills.length === 0 ? <Empty title={t.install.noResults} text={t.install.noResultsText} /> : (
            <ol className="lines market">
              {skills.map((skill) => (
                <li key={skill.id}>
                  <div>
                    <strong>{skill.name}</strong>
                    <span className="muted">{skill.source}</span>
                  </div>
                  <span className="market-installs muted">{t.install.installs(skill.installs, compact(skill.installs))}</span>
                  <Button small label={t.install.lookAt(skill.name)} onClick={() => onLook(skill.from)}>{t.install.look}</Button>
                </li>
              ))}
            </ol>
          )}
        </Loaded>
      )}
    </Section>
  );
}

// ---- Preview ----

function worst(findings: Finding[]): "danger" | "warning" | "none" {
  if (findings.some((finding) => finding.level === "danger")) return "danger";
  return findings.some((finding) => finding.level === "warning") ? "warning" : "none";
}

function PreviewPage({ preview, onBack, onDone }: { preview: Preview; onBack: () => void; onDone: () => void }) {
  const only = preview.skills.length === 1 && !preview.skills[0]!.installed ? [preview.skills[0]!.subpath] : [];
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set(only));
  const [names, setNames] = useState<Record<string, string>>({});
  const [problem, setProblem] = useState<string | null>(null);
  const { picked, setPicked, targets, remember } = usePicked();
  const shown = useStore((state) => state.shown);
  const title = useRef<HTMLDivElement>(null);
  useEffect(() => title.current?.querySelector<HTMLElement>("h1")?.focus(), []);

  const picks = preview.skills.filter((skill) => chosen.has(skill.subpath));
  const risky = picks.filter((skill) => worst(skill.findings) === "danger");
  const order = { danger: 0, warning: 1, none: 2 };
  const skills = [...preview.skills].sort((a, b) => order[worst(a.findings)] - order[worst(b.findings)]);
  const all = preview.skills.length > 0 && chosen.size === preview.skills.length;

  const install = async () => {
    setProblem(null);
    if (risky.length > 0) {
      const yes = await ask({
        title: t.install.riskTitle(risky.length),
        text: t.install.riskText,
        details: risky.flatMap((skill) => skill.findings
          .filter((finding) => finding.level === "danger")
          .map((finding) => `${skill.name}: ${finding.title} (${finding.file})`)),
        agree: t.install.riskAgree,
        action: t.install.installN(picks.length),
        danger: true,
      });
      if (!yes) return;
    }
    let failure: string | null = null;
    await change(async () => {
      try {
        const { slugs } = await call("install.confirm", {
          preview_id: preview.preview_id,
          choices: picks.map((skill) => {
            const name = names[skill.subpath]?.trim();
            return name && name !== skill.slug ? { subpath: skill.subpath, name } : { subpath: skill.subpath };
          }),
          targets,
          ...(picked.mode ? { mode: picked.mode } : {}),
        });
        remember();
        onDone();
        const agents = shown.filter((agent) => picked.agents.includes(agent.id)).map((agent) => agent.name);
        return { text: t.install.done(slugs.length, slugs.length === 1 ? picks[0]!.name : "", agents.length > 0 ? list(agents) : "") };
      } catch (error) {
        failure = messageOf(error);
        return null;
      }
    }, ["skills", "projects"]);
    if (failure) setProblem(failure);
  };

  return (
    <div className="scroll page" data-scroll ref={title}>
      <Head title={t.install.choose} about={<span className="path">{preview.source.url}</span>}>
        <Button icon="back" onClick={onBack}>{t.common.back}</Button>
      </Head>
      {preview.skills.length === 0 ? (
        <Empty title={t.install.emptyTitle} text={t.install.emptyText}><Button onClick={onBack}>{t.common.back}</Button></Empty>
      ) : (
        <div className="preview">
          <div className="preview-skills">
            {preview.skills.length > 1 && (
              <Check on={all} some={chosen.size > 0} label={t.install.chooseAll(preview.skills.length)}
                onChange={(on) => setChosen(new Set(on ? preview.skills.map((skill) => skill.subpath) : []))} />
            )}
            <ul>
              {skills.map((skill) => (
                <PreviewItem
                  key={skill.subpath}
                  skill={skill}
                  on={chosen.has(skill.subpath)}
                  name={names[skill.subpath] ?? skill.slug}
                  onName={(name) => setNames({ ...names, [skill.subpath]: name })}
                  onChange={(on) => {
                    const next = new Set(chosen);
                    if (on) next.add(skill.subpath);
                    else next.delete(skill.subpath);
                    setChosen(next);
                  }}
                />
              ))}
            </ul>
          </div>
          <aside className="preview-side"><Section title={t.install.forAgents}>
            <AgentPicker picked={picked} onChange={setPicked} />
            {problem && <Note tone="danger">{problem}</Note>}
            <Button kind="main" className="w-full" disabled={picks.length === 0} onClick={install}>{t.install.installN(picks.length)}</Button>
            {picks.length > 0 && targets.length === 0 && <p className="hint">{t.install.libraryOnly}</p>}
          </Section></aside>
        </div>
      )}
    </div>
  );
}

function PreviewItem(props: { skill: PreviewSkill; on: boolean; name: string; onName: (name: string) => void; onChange: (on: boolean) => void }) {
  const { skill } = props;
  const level = worst(skill.findings);
  const count = skill.findings.length;
  return (
    <li className={`preview-item ${level}`}>
      <Check on={props.on} label={<strong>{skill.name}</strong>} onChange={props.onChange} />
      <p className="about">{skill.description ?? t.skills.noDescription}</p>
      <p className="muted">
        {t.detail.filesAndSize(skill.files, bytes(skill.bytes))}
        {skill.installed && <> <Badge variant="secondary">{t.install.already}</Badge></>}
      </p>
      {props.on && (
        <label className="inline-field">
          <span>{t.install.saveAs}</span>
          <Input className="h-8 max-w-72 font-mono" value={props.name} spellCheck={false} onChange={(event) => props.onName(event.currentTarget.value)} />
        </label>
      )}
      {count === 0 ? <p className="muted">{t.safety.none}</p> : (
        <details open={level === "danger"}>
          <summary className={level}>{level !== "none" && <Icon name="warning" />}{t.safety.found(count)}</summary>
          <Findings findings={skill.findings} />
        </details>
      )}
    </li>
  );
}
