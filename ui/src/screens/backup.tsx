// Backup to a Git repository, and what to do when two computers disagree.

import { useState } from "react";
import { ApiError, call, type BackupStatus } from "../api.ts";
import { ago, dateTime } from "../lib/format.ts";
import { Button, Empty, Head, Loaded, Note, Section, Switch, TextField } from "../parts/basics.tsx";
import { skillHref } from "./skills.tsx";
import { applySettings, ask, change, say, useLoad } from "../store.ts";
import { t } from "../text/index.ts";

export function BackupScreen() {
  const { data, error, reload } = useLoad(() => call("backup.status", {}), []);
  return (
    <div className="scroll page narrow" data-scroll>
      <Head title={t.nav.backup} about={t.backup.about} />
      <Loaded data={data} error={error} retry={reload}>
        {(status) => status.connected ? <Connected status={status} onChange={reload} /> : <Connect onDone={reload} />}
      </Loaded>
    </div>
  );
}

function Connect({ onDone }: { onDone: () => Promise<void> }) {
  const [url, setUrl] = useState("");
  const [branch, setBranch] = useState("");
  const connect = async () => {
    if (!url.trim()) return;
    await change(async () => {
      const body = { url: url.trim(), ...(branch.trim() ? { branch: branch.trim() } : {}) };
      try {
        await call("backup.connect", body);
      } catch (error) {
        if (!(error instanceof ApiError) || !error.needs.includes("public")) throw error;
        const yes = await ask({ title: t.backup.publicTitle, text: error.message, action: t.backup.connect, danger: true });
        if (!yes) return null;
        await call("backup.connect", { ...body, allow_public: true });
      }
      return { text: t.backup.connected };
    });
    await onDone();
  };
  return (
    <Section title={t.backup.connectTitle} about={t.backup.connectText}>
      <form className="content" onSubmit={(event) => {
        event.preventDefault();
        void connect();
      }}>
      <TextField mono required label={t.backup.address} placeholder="git@github.com:you/my-skills.git" value={url} onInput={setUrl} />
      <TextField mono label={t.backup.branch} placeholder="main" value={branch} onInput={setBranch} />
      <Button kind="main" disabled={!url.trim()} onClick={connect}>{t.backup.connect}</Button>
      </form>
    </Section>
  );
}

function Connected({ status, onChange }: { status: BackupStatus; onChange: () => Promise<void> }) {
  const history = useLoad(() => call("backup.history", {}), [status.last_at]);
  const run = async () => {
    await change(async () => {
      const result = await call("backup.run", {});
      if (result.skipped.length > 0) {
        say(t.backup.skipped(result.skipped.length), {
          tone: "error",
          details: result.skipped.map((item) => `${item.slug}: ${item.reason}`),
        });
      }
      return { text: result.conflicts.length > 0 ? t.backup.ranConflicts(result.conflicts.length) : t.backup.ran(result.pulled.length) };
    }, ["skills"]);
    await onChange();
  };
  const allow = async (slug: string) => {
    await change(async () => {
      await call("backup.allow", { slug });
      return { text: t.backup.allowed(slug) };
    }, []);
    await onChange();
  };
  const resolve = async (slug: string, keep: "mine" | "theirs" | "both") => {
    await change(async () => {
      await call("backup.resolve", { slug, keep });
      return { text: t.backup.resolved(slug) };
    }, ["skills"]);
    await onChange();
  };
  const disconnect = async () => {
    if (!(await ask({ title: t.backup.disconnectTitle, text: t.backup.disconnectText, action: t.backup.disconnect }))) return;
    await change(async () => {
      await call("backup.disconnect", {});
      return { text: t.backup.disconnected };
    }, []);
    await onChange();
  };
  const restore = async (id: string, at: string) => {
    const yes = await ask({ title: t.backup.restoreTitle(ago(at)), text: t.backup.restoreText, action: t.backup.restore });
    if (!yes) return;
    await change(async () => {
      await call("backup.restore", { id });
      return { text: t.backup.restored(ago(at)) };
    }, ["skills", "presets"]);
    await onChange();
  };
  const pending = Number(status.pending ?? 0);
  return (
    <>
      <Section
        title={status.error ? t.backup.failed : status.conflicts.length + status.held.length > 0 ? t.backup.needsYou : pending > 0 ? t.backup.pending : t.backup.upToDate}
        about={status.last_at ? t.backup.last(ago(status.last_at)) : t.backup.neverRun}
        actions={<Button kind="main" icon="backup" onClick={run}>{t.backup.run}</Button>}
      >
        {status.error && <Note tone="danger">{status.error}</Note>}
        <dl className="facts">
          <div><dt>{t.backup.address}</dt><dd className="path">{status.url}</dd></div>
          <div><dt>{t.backup.branch}</dt><dd className="path">{status.branch}</dd></div>
          <div><dt>{t.settings.device}</dt><dd>{status.device}</dd></div>
        </dl>
        <Switch on={status.auto} label={t.settings.autoBackup} onChange={async (on) => {
          await change(async () => {
            applySettings(await call("settings.save", { auto_backup: on }));
            return null;
          }, []);
          await onChange();
        }} />
        <Button small onClick={disconnect}>{t.backup.disconnect}</Button>
      </Section>
      {status.conflicts.length > 0 && (
        <Section flush title={t.backup.conflicts} about={t.backup.conflictsText}>
          <ul className="lines">
            {status.conflicts.map(({ slug }) => (
              <li key={slug}>
                <div><a href={skillHref(`lib:${slug}`)}><strong>{slug}</strong></a></div>
                <span className="line-actions">
                  <Button small onClick={() => resolve(slug, "mine")}>{t.backup.mine}</Button>
                  <Button small onClick={() => resolve(slug, "theirs")}>{t.backup.theirs}</Button>
                  <Button small onClick={() => resolve(slug, "both")}>{t.backup.both}</Button>
                </span>
              </li>
            ))}
          </ul>
        </Section>
      )}
      {status.held.length > 0 && (
        <Section flush title={t.backup.held} about={t.backup.heldText}>
          <ul className="lines">
            {status.held.map(({ slug, reason }) => (
              <li key={slug}>
                <div>
                  <a href={skillHref(`lib:${slug}`)}><strong>{slug}</strong></a>
                  <span className="muted">{reason}</span>
                </div>
                <Button small onClick={() => allow(slug)}>{t.backup.allow}</Button>
              </li>
            ))}
          </ul>
        </Section>
      )}
      <Section flush title={t.backup.history}>
        <Loaded data={history.data} error={history.error} retry={history.reload}>
          {(items) => items.length === 0 ? <Empty title={t.backup.noHistory} /> : (
            <ul className="lines">
              {items.map((item, index) => (
                <li key={item.id}>
                  <div>
                    <strong title={dateTime(item.at)}>{ago(item.at)}</strong>
                    <span className="muted">{[item.device, item.message].filter(Boolean).join(": ")}</span>
                  </div>
                  {index > 0 && <Button small onClick={() => restore(item.id, item.at)}>{t.backup.restore}</Button>}
                </li>
              ))}
            </ul>
          )}
        </Loaded>
      </Section>
    </>
  );
}
