// What was removed, and what happened lately.

import { useEffect } from "react";
import { call, type Parked } from "../api.ts";
import { csv } from "../lib/csv.ts";
import { ago, dateTime } from "../lib/format.ts";
import { Button, Empty, Head, Loaded, Path, Tabs } from "../parts/basics.tsx";
import { ask, change, sayError, useLoad, useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { useReloadAfterUndo } from "./cleanup.tsx";

export function TrashScreen({ part }: { part: string | undefined }) {
  const activity = part === "activity";
  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.trash} about={t.trash.about} />
      <Tabs label={t.nav.trash} value={activity ? "activity" : "trash"} tabs={[
        { id: "trash", label: t.trash.trash, href: "#/trash" },
        { id: "activity", label: t.trash.activity, href: "#/trash/activity" },
      ]} />
      {activity ? <Activity /> : <Trash />}
    </div>
  );
}

function Trash() {
  const skills = useStore((state) => state.skills);
  const { data, error, reload } = useLoad(() => call("trash.list", {}), []);
  useReloadAfterUndo(reload);
  useEffect(() => {
    void reload();
  }, [skills]);
  const restore = async (item: Parked) => {
    await change(async () => {
      await call("trash.restore", { id: item.id });
      return { text: t.trash.restored(item.label) };
    }, ["skills", "unused", "projects"]);
    await reload();
  };
  const deleteForever = async (items: Parked[]) => {
    const yes = await ask({
      title: t.trash.foreverTitle(items.length),
      text: t.trash.foreverText,
      details: items.map((item) => item.label),
      action: t.trash.forever,
      danger: true,
    });
    if (!yes) return;
    await change(async () => {
      for (const item of items) await call("trash.delete_forever", { id: item.id });
      return { text: t.trash.deletedForever(items.length) };
    }, []);
    await reload();
  };
  return (
    <Loaded data={data} error={error} retry={reload}>
      {(all) => {
        const items = all.filter((item) => item.kind !== "off");
        if (items.length === 0) return <Empty title={t.trash.emptyTitle} text={t.trash.emptyText} />;
        return (
          <>
            <p className="mb-3"><Button icon="trash" onClick={() => deleteForever(items)}>{t.trash.empty(items.length)}</Button></p>
            <ul className="lines framed">
              {items.map((item) => (
                <li key={item.id}>
                  <div>
                    <strong>{item.label}</strong>
                    <span className="muted" title={dateTime(item.at)}>{t.trash.deleted(ago(item.at))}</span>
                    {item.items.slice(0, 3).map((place) => <Path key={place.original} path={place.original} />)}
                    {item.items.length > 3 && <span className="muted">{t.common.andMore(item.items.length - 3)}</span>}
                  </div>
                  <span className="line-actions">
                    <Button small icon="restore" onClick={() => restore(item)}>{t.trash.restore}</Button>
                    <Button small kind="quiet" onClick={() => deleteForever([item])}>{t.trash.forever}</Button>
                  </span>
                </li>
              ))}
            </ul>
          </>
        );
      }}
    </Loaded>
  );
}

function Activity() {
  const { data, error, reload } = useLoad(() => call("activity.list", { limit: 200 }), []);
  const actions = t.activity as Record<string, string>;
  return (
    <Loaded data={data} error={error} retry={reload}>
      {(rows) => rows.length === 0 ? <Empty title={t.trash.noActivity} /> : (
        <>
        <p className="mb-3"><Button icon="install" onClick={saveActivity}>{t.trash.save}</Button></p>
        <ul className="lines framed activity">
          {rows.map((row, index) => (
            <li key={index}>
              <time title={dateTime(row.at)}>{ago(row.at)}</time>
              <div><strong>{actions[row.action] ?? row.action.replaceAll(/[_.]/g, " ")}</strong> <span>{row.detail}</span></div>
            </li>
          ))}
        </ul>
        </>
      )}
    </Loaded>
  );
}

/** Saves all of it, not only what the page shows. */
async function saveActivity() {
  try {
    const rows = await call("activity.list", { limit: 100_000 });
    const text = csv([["at", "action", "detail"], ...rows.map((row) => [row.at, row.action, row.detail])]);
    // The mark at the start tells Excel that this is Unicode.
    const address = URL.createObjectURL(new Blob(["\ufeff", text], { type: "text/csv" }));
    const link = document.createElement("a");
    link.href = address;
    link.download = `skill-difference-activity-${new Date().toISOString().slice(0, 10)}.csv`;
    link.click();
    setTimeout(() => URL.revokeObjectURL(address), 10_000);
  } catch (error) {
    sayError(error);
  }
}
