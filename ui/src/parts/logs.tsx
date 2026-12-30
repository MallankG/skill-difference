// Asks before anything reads the logs of agents, which hold conversations.

import { applySettings, change, useStore } from "../store.ts";
import { call } from "../api.ts";
import { t } from "../text/index.ts";
import { Button, Empty, Note } from "./basics.tsx";

export function allowLogs(yes: boolean) {
  return change(async () => {
    applySettings(await call("settings.save", { read_logs: yes }));
    if (yes) await call("usage.refresh", {});
    return null;
  }, ["skills", "unused"]);
}

/** Shown only until the person has answered. */
export function AskLogs() {
  const open = useStore((state) => state.settings !== null && state.settings.read_logs === null);
  if (!open) return null;
  return (
    <Note>
      <p><strong>{t.logs.title}</strong></p>
      <p>{t.logs.text}</p>
      <p className="note-actions">
        <Button small kind="main" onClick={() => allowLogs(true)}>{t.logs.yes}</Button>
        <Button small onClick={() => allowLogs(false)}>{t.logs.no}</Button>
      </p>
    </Note>
  );
}

/** In place of counts, when the person said no. */
export function LogsOff() {
  return <Empty title={t.logs.off} text={t.logs.offText}><Button onClick={() => allowLogs(true)}>{t.logs.yes}</Button></Empty>;
}
