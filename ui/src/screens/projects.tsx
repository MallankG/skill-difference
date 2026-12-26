// Projects: skills that live inside project folders, compared to the library.

import { useState } from "preact/hooks";
import { call, type Project, type ProjectSkill } from "../api.ts";
import { Button, Check, Choice, Empty, Head, Loading, MoveButtons, moved, Note, Path, TextField } from "../parts/basics.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { Mark, useCodes } from "../parts/marks.tsx";
import { change, messageOf, reload, say, setState, useStore, withConfirm } from "../store.ts";
import { t } from "../text/index.ts";
import { skillHref } from "./skills.tsx";

export function ProjectsScreen() {
  const projects = useStore((state) => state.projects);
  const [dialog, setDialog] = useState<"add" | "find" | null>(null);
  const move = (index: number, by: number) => change(async () => {
    const next = moved(projects ?? [], index, by);
    setState({ projects: next });
    await call("projects.order", { ids: next.map((project) => project.id) });
    return null;
  }, ["projects"]);
  return (
    <div class="scroll page" data-scroll>
      <Head title={t.nav.projects} about={t.projects.about}>
        <Button icon="search" onClick={() => setDialog("find")}>{t.projects.find}</Button>
        <Button kind="main" icon="plus" onClick={() => setDialog("add")}>{t.projects.add}</Button>
      </Head>
      {projects === null ? <Loading /> : projects.length === 0 ? (
        <Empty title={t.projects.noneTitle} text={t.projects.noneText}>
          <Button onClick={() => setDialog("find")}>{t.projects.find}</Button>
        </Empty>
      ) : (
        <ul class="cards">
          {projects.map((project, index) => (
            <ProjectView key={project.id} project={project} first={index === 0} last={index === projects.length - 1} move={(by) => move(index, by)} />
          ))}
        </ul>
      )}
      {dialog === "add" && <AddProject onClose={() => setDialog(null)} />}
      {dialog === "find" && <FindProjects onClose={() => setDialog(null)} />}
    </div>
  );
}

function ProjectView({ project, first, last, move }: { project: Project; first: boolean; last: boolean; move: (by: -1 | 1) => unknown }) {
  const agents = useStore((state) => state.agents) ?? [];
  const byId = useStore((state) => state.byId);
  const codes = useCodes();
  const remove = () => change(async () => {
    await call("projects.remove", { id: project.id });
    return {
      text: t.projects.removed(project.name),
      undo: async () => void (await call("projects.add", { path: project.path, kind: project.kind, name: project.name })),
    };
  }, ["projects", "skills"]);
  const copy = (skill: ProjectSkill, way: "pull" | "push") => change(async () => {
    const action = way === "pull" ? t.projects.pull : t.projects.push;
    const result = await withConfirm(action, (confirm) => call(`projects.${way}`, { id: project.id, path: skill.path, ...confirm }));
    return result && { text: way === "pull" ? t.projects.pulled(skill.name) : t.projects.pushed(skill.name, project.name) };
  }, ["projects", "skills"]);
  const order: Record<ProjectSkill["status"], number> = { both_changed: 0, project_newer: 1, library_newer: 2, project_only: 3, same: 4 };
  const skills = [...project.skills].sort((a, b) => order[a.status] - order[b.status] || a.name.localeCompare(b.name));
  return (
    <li>
      <div class="block-head">
        <div>
          <h2>{project.name} {project.kind === "linked" && <span class="badge">{t.projects.linked}</span>}</h2>
          <Path path={project.path} />
        </div>
        <span class="line-actions">
          <MoveButtons name={project.name} first={first} last={last} move={move} />
          <Button small kind="quiet" icon="close" label={t.projects.remove(project.name)} onClick={remove} />
        </span>
      </div>
      {!project.exists ? <Note tone="warning">{t.projects.missing}</Note> : skills.length === 0 ? <p class="muted">{t.projects.empty}</p> : (
        <ul class="lines project-skills">
          {skills.map((skill) => {
            const id = `lib:${skill.slug}`;
            return (
              <li key={skill.path} class={skill.status}>
                <div>
                  {skill.slug && byId.has(id) ? <a href={skillHref(id)}><strong>{skill.name}</strong></a> : <strong>{skill.name}</strong>}
                  <span class="marks">
                    {skill.agents.map((agent) => (
                      <Mark key={agent} code={codes.get(agent) ?? "?"} state={skill.status === "same" ? "copy" : "differs"}
                        title={agents.find((item) => item.id === agent)?.name} />
                    ))}
                  </span>
                </div>
                <span class="project-status">{t.projects.statuses[skill.status]}</span>
                <span class="line-actions">
                  {skill.status !== "same" && skill.status !== "library_newer" && (
                    <Button small onClick={() => copy(skill, "pull")}>{t.projects.pull}</Button>
                  )}
                  {(skill.status === "library_newer" || skill.status === "both_changed") && (
                    <Button small onClick={() => copy(skill, "push")}>{t.projects.push}</Button>
                  )}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </li>
  );
}

function AddProject({ onClose }: { onClose: () => void }) {
  const [path, setPath] = useState("");
  const [name, setName] = useState("");
  const [kind, setKind] = useState<Project["kind"]>("project");
  const [error, setError] = useState<string | null>(null);
  const save = async () => {
    if (!path.trim()) return setError(t.projects.needsPath);
    try {
      await call("projects.add", { path: path.trim(), kind, ...(name.trim() ? { name: name.trim() } : {}) });
    } catch (failure) {
      return setError(messageOf(failure));
    }
    onClose();
    await reload("projects", "skills");
  };
  return (
    <Dialog
      title={t.projects.add}
      onClose={onClose}
      onSubmit={save}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          <Button kind="main" onClick={save}>{t.projects.add}</Button>
        </>
      }
    >
      <TextField autoFocus mono required label={t.common.folder} placeholder="~/code/my-app" value={path} onInput={setPath} />
      <TextField label={t.projects.nameOptional} value={name} onInput={setName} />
      <div class="field">
        <span class="field-label">{t.projects.kind}</span>
        <Choice label={t.projects.kind} value={kind} onChange={(next) => setKind(next as Project["kind"])}
          options={[{ value: "project", label: t.projects.kindProject }, { value: "linked", label: t.projects.kindLinked }]} />
        <p class="hint">{kind === "project" ? t.projects.kindProjectHint : t.projects.kindLinkedHint}</p>
      </div>
      {error && <p class="error" role="alert">{error}</p>}
    </Dialog>
  );
}

function FindProjects({ onClose }: { onClose: () => void }) {
  const known = useStore((state) => state.projects) ?? [];
  const [folder, setFolder] = useState("~");
  const [paths, setPaths] = useState<string[] | null>(null);
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [error, setError] = useState<string | null>(null);
  const find = async () => {
    setError(null);
    try {
      const found = (await call("projects.find", { folder: folder.trim() })).paths
        .filter((path) => !known.some((project) => project.path === path));
      setPaths(found);
      setChosen(new Set(found));
    } catch (failure) {
      setError(messageOf(failure));
    }
  };
  const add = async () => {
    let added = 0;
    try {
      for (const path of chosen) {
        await call("projects.add", { path });
        added += 1;
      }
      onClose();
    } catch (failure) {
      setError(messageOf(failure));
    }
    if (added > 0) say(t.projects.addedN(added));
    await reload("projects", "skills");
  };
  return (
    <Dialog
      title={t.projects.find}
      onClose={onClose}
      onSubmit={find}
      footer={
        <>
          <Button onClick={onClose}>{t.common.cancel}</Button>
          {paths && paths.length > 0
            ? <Button kind="main" disabled={chosen.size === 0} onClick={add}>{t.projects.addN(chosen.size)}</Button>
            : <Button kind="main" disabled={!folder.trim()} onClick={find}>{t.projects.look}</Button>}
        </>
      }
    >
      <TextField autoFocus mono label={t.projects.lookIn} hint={t.projects.findHint} value={folder} onInput={(value) => {
        setFolder(value);
        setPaths(null);
      }} />
      {paths && (paths.length === 0 ? <p role="status">{t.projects.foundNone}</p> : (
        <div class="pick-list" role="group" aria-label={t.projects.found(paths.length)}>
          {paths.map((path) => (
            <Check key={path} on={chosen.has(path)} label={<span class="path">{path}</span>} onChange={(on) => {
              const next = new Set(chosen);
              if (on) next.add(path);
              else next.delete(path);
              setChosen(next);
            }} />
          ))}
        </div>
      ))}
      {error && <p class="error" role="alert">{error}</p>}
    </Dialog>
  );
}
