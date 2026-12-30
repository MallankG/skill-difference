// What can be done to skills. Used by the list, the detail page, the clean-up
// page and the command palette, so each action behaves the same everywhere.

import { ApiError, call, type Confirm, type Mode, type SkillRow, type Target } from "./api.ts";
import { agree, ask, change, confirmTitle, forEach, getState, messageOf, reload, say, sayError, withConfirm } from "./store.ts";
import { t } from "./text/index.ts";

export function skillOf(id: string): SkillRow | undefined {
  return getState().byId.get(id);
}

/** Plugins own their files, so this tool leaves them alone. */
export function canChange(skill: SkillRow | undefined): boolean {
  return skill !== undefined && skill.managed_by !== "plugin";
}

function changeable(ids: string[]): string[] {
  const allowed = ids.filter((id) => canChange(skillOf(id)));
  if (allowed.length < ids.length && allowed.length === 0) say(t.skills.pluginOnly, { tone: "error" });
  return allowed;
}

function nameOf(ids: string[]): string {
  return ids.length === 1 ? (skillOf(ids[0]!)?.name ?? "") : "";
}

export async function deleteSkills(ids: string[]): Promise<boolean> {
  const allowed = changeable(ids);
  if (allowed.length === 0) return false;
  const name = nameOf(allowed);
  return change(async () => {
    const result = await withConfirm(t.skills.deleteN(allowed.length), (confirm) =>
      call("skills.delete", { ids: allowed, ...confirm }));
    return result && { text: t.skills.deleted(allowed.length, name), undo: [result.undo_id] };
  }, ["skills", "unused"]);
}

/** Every link to a folder that is gone, in one step. */
export async function removeBrokenLinks(): Promise<boolean> {
  return change(async () => {
    const { undo_id, count } = await call("skills.remove_broken_links", {});
    return { text: t.skills.brokenRemoved(count), undo: [undo_id] };
  }, ["skills", "agents", "unused"]);
}

export async function switchOff(ids: string[]): Promise<boolean> {
  const allowed = changeable(ids).filter((id) => skillOf(id)?.off_id === null);
  if (allowed.length === 0) return false;
  const name = nameOf(allowed);
  return change(async () => {
    const { done, failed } = await forEach(allowed, t.skills.switchOffN(allowed.length), (id, confirm) =>
      call("skills.switch_off", { id, ...confirm }));
    failed.slice(0, 1).forEach(sayError);
    return done.length > 0
      ? { text: t.skills.switchedOff(done.length, name), undo: done.map((item) => item.undo_id) }
      : null;
  }, ["skills", "unused"]);
}

export async function switchOn(skill: SkillRow): Promise<boolean> {
  return change(async () => {
    await call("skills.switch_on", { id: skill.off_id! });
    return { text: t.skills.switchedOn(skill.name) };
  }, ["skills", "unused"]);
}

/** Adds skills to agents. Skills outside the library are copied into it first. */
export async function deploy(ids: string[], targets: Target[], mode?: Mode): Promise<boolean> {
  const allowed = changeable(ids);
  if (allowed.length === 0 || targets.length === 0) return false;
  const name = nameOf(allowed);
  return change(async () => {
    await call("skills.deploy", { ids: allowed, targets, ...(mode ? { mode } : {}) });
    return { text: t.skills.added(allowed.length, name, targets.length) };
  }, ["skills", "projects"]);
}

export async function undeploy(ids: string[], targets: Target[]): Promise<boolean> {
  const name = nameOf(ids);
  const agent = getState().agents?.find((item) => item.id === targets[0]?.agent_id)?.name ?? "";
  return change(async () => {
    const result = await withConfirm(t.skills.removeFrom, (confirm) =>
      call("skills.undeploy", { ids, targets, ...confirm }));
    return result && { text: t.skills.removed(name, agent), undo: result.undo_ids };
  }, ["skills", "projects"]);
}

/** Moves a skill into the library. Its id changes, so return the new one. */
export async function adopt(id: string): Promise<string> {
  const { slugs } = await call("skills.adopt", { ids: [id] });
  if (!slugs[0]) throw new ApiError("not_found", t.common.couldNotLoad);
  return `lib:${slugs[0]}`;
}

export async function updateSkills(ids: string[]): Promise<boolean> {
  const allowed = ids.filter((id) => skillOf(id)?.managed_by === "library");
  if (allowed.length === 0) {
    say(t.updates.noneToUpdate);
    return false;
  }
  return change(async () => {
    let results = await call("updates.apply", { ids: allowed });
    const confirm: Confirm = {};
    const waiting = results.filter((result) => result.status === "needs_confirmation");
    if (waiting.length > 0) {
      const needs = waiting.flatMap((result) => result.needs ?? []);
      agree(confirm, needs);
      const yes = await ask({
        title: confirmTitle(needs),
        ...(needs.includes("edited") ? { text: t.updates.losesEdits } : {}),
        details: waiting.map((result) => (result.detail ? `${result.slug}: ${result.detail}` : result.slug)),
        action: t.updates.updateN(waiting.length),
        danger: true,
      });
      results = results.filter((result) => result.status !== "needs_confirmation");
      if (yes) {
        const wanted = new Set(waiting.map((result) => result.slug));
        results.push(...await call("updates.apply", {
          ids: allowed.filter((id) => wanted.has(skillOf(id)?.slug ?? "")),
          confirm,
        }));
      }
    }
    const failed = results.filter((result) => result.status === "error" || result.status === "needs_confirmation");
    if (failed.length > 0) {
      say(t.updates.failed(failed.length), {
        tone: "error",
        details: failed.map((result) => `${result.slug}: ${result.detail ?? ""}`),
      });
    }
    const kept = results.flatMap((result) => result.kept_copies);
    if (kept.length > 0) sayKept(kept);
    const updated = results.filter((result) => result.status === "updated").length;
    if (updated > 0) return { text: t.updates.updated(updated) };
    return failed.length > 0 || waiting.length > 0 ? null : { text: t.updates.allCurrent };
  });
}

/** Copies an agent uses that the person edited are never overwritten. */
export function sayKept(paths: string[]) {
  if (paths.length > 0) say(t.updates.kept(paths.length), { tone: "error", details: paths });
}

export async function checkUpdates(ids?: string[]): Promise<void> {
  await change(async () => {
    const results = await call("updates.check", ids ? { ids } : {});
    const found = results.filter((result) => result.status === "available").length;
    const failed = results.filter((result) => result.status === "error" || result.status === "gone").length;
    return { text: [t.updates.found(found), failed > 0 ? t.updates.notChecked(failed) : ""].filter(Boolean).join(" ") };
  });
}

export async function label(
  ids: string[],
  body: { note?: string; starred?: boolean; add_tags?: string[]; remove_tags?: string[] },
): Promise<boolean> {
  try {
    await call("skills.label", { ids, ...body });
    await reload("skills");
    return true;
  } catch (error) {
    sayError(error);
    return false;
  }
}

export async function exportSkills(ids: string[], folder: string): Promise<boolean> {
  const paths: string[] = [];
  for (const id of ids) {
    try {
      paths.push((await call("skills.export", { id, folder })).path);
    } catch (error) {
      say(t.skills.exportFailed(paths.length, ids.length, messageOf(error)), { tone: "error" });
      return false;
    }
  }
  say(t.skills.exported(paths.length, folder));
  return true;
}

export async function reveal(id: string) {
  await call("skills.reveal", { id });
}
