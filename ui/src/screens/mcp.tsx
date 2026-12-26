// MCP servers of each agent. Secret values never reach this page.

import { useEffect, useState } from "react";
import { call, type McpAgent, type McpServer } from "../api.ts";
import { fromLines } from "../lib/parse.ts";
import { Button, Choice, Empty, Field, Group, Head, Loaded, Note, Path, Section, Select, Switch, TextField } from "../parts/basics.tsx";
import { Dialog } from "../parts/dialog.tsx";
import { change, messageOf, useLoad, useStore } from "../store.ts";
import { t } from "../text/index.ts";
import { useReloadAfterUndo } from "./cleanup.tsx";

const NEW: McpServer = { name: "", on: true, transport: "stdio", command: "", args: [], url: null, env: {}, headers: {} };

export function McpScreen({ agent: wanted }: { agent: string | undefined }) {
  const agents = useStore((state) => state.agents) ?? [];
  const { data, error, reload } = useLoad(() => call("mcp.list", {}), []);
  const [open, setOpen] = useState<{ agent: string; server: McpServer | null } | null>(null);
  useReloadAfterUndo(reload);
  useEffect(() => {
    if (wanted && data) document.getElementById(`mcp-${wanted}`)?.scrollIntoView();
  }, [wanted, data !== null]);
  const nameOf = (id: string) => agents.find((agent) => agent.id === id)?.name ?? id;

  const flip = async (agent: McpAgent, server: McpServer, on: boolean) => {
    await change(async () => {
      await call("mcp.switch", { agent_id: agent.agent_id, name: server.name, on });
      return { text: on ? t.mcp.switchedOn(server.name, nameOf(agent.agent_id)) : t.mcp.switchedOff(server.name, nameOf(agent.agent_id)) };
    }, []);
    await reload();
  };
  const remove = async (agent: McpAgent, server: McpServer) => {
    await change(async () => {
      const { undo_id } = await call("mcp.remove", { agent_id: agent.agent_id, name: server.name });
      return { text: t.mcp.removed(server.name, nameOf(agent.agent_id)), undo: async () => void (await call("mcp.undo", { undo_id })) };
    }, []);
    await reload();
  };

  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.mcp} about={t.mcp.about}>
        {data && data.length > 0 && (
          <Button kind="main" icon="plus" onClick={() => setOpen({ agent: data[0]!.agent_id, server: null })}>{t.mcp.add}</Button>
        )}
      </Head>
      <Loaded data={data} error={error} retry={reload}>
        {(list) => list.length === 0 ? <Empty title={t.mcp.noneTitle} text={t.mcp.noneText} /> : (
          <>
            {list.map((agent) => (
              <Section
                key={agent.agent_id}
                id={`mcp-${agent.agent_id}`}
                flush={agent.servers.length > 0}
                title={nameOf(agent.agent_id)}
                about={<Path path={agent.file} />}
                actions={!agent.error && (
                    <Button small icon="plus" label={t.mcp.addTo(nameOf(agent.agent_id))} onClick={() => setOpen({ agent: agent.agent_id, server: null })}>{t.common.add}</Button>
                  )}
              >
                {agent.error && <Note tone="warning">{t.mcp.unreadable} {agent.error}</Note>}
                {agent.servers.length === 0 && !agent.error && <p className="muted">{t.mcp.empty}</p>}
                {agent.servers.length > 0 && (
                <ul className="lines">
                  {agent.servers.map((server) => (
                    <li key={server.name} className={server.on ? "" : "is-off"}>
                      <Switch on={server.on} hideLabel label={t.mcp.use(server.name)} onChange={(on) => flip(agent, server, on)} />
                      <div>
                        <strong>{server.name}</strong>
                        <span className="path">{server.transport === "http" ? server.url : [server.command, ...server.args].filter(Boolean).join(" ")}</span>
                        <Secrets values={{ ...server.env, ...server.headers }} />
                      </div>
                      <span className="line-actions">
                        <Button small label={t.mcp.editTitle(server.name)} onClick={() => setOpen({ agent: agent.agent_id, server })}>{t.common.edit}</Button>
                        <Button small kind="quiet" icon="trash" label={t.mcp.remove(server.name)} onClick={() => remove(agent, server)} />
                      </span>
                    </li>
                  ))}
                </ul>
                )}
              </Section>
            ))}
            {open && (
              <ServerDialog
                agents={list.filter((agent) => !agent.error)}
                agent={open.agent}
                server={open.server}
                nameOf={nameOf}
                onClose={() => setOpen(null)}
                onSaved={reload}
              />
            )}
          </>
        )}
      </Loaded>
    </div>
  );
}

function Secrets({ values }: { values: Record<string, string> }) {
  const names = Object.keys(values);
  if (names.length === 0) return null;
  return <span className="muted env">{names.map((name) => <code key={name}>{name}={values[name]}</code>)}</span>;
}

function toLines(values: Record<string, string>, mark: string): string {
  return Object.entries(values).map(([name, value]) => `${name}${mark}${value}`).join("\n");
}


function ServerDialog(props: {
  agents: McpAgent[];
  agent: string;
  server: McpServer | null;
  nameOf: (id: string) => string;
  onClose: () => void;
  onSaved: () => Promise<void>;
}) {
  const start = props.server ?? NEW;
  const [agent, setAgent] = useState(props.agent);
  const [name, setName] = useState(start.name);
  const [transport, setTransport] = useState(start.transport);
  const [command, setCommand] = useState(start.command ?? "");
  const [args, setArgs] = useState(start.args.join("\n"));
  const [url, setUrl] = useState(start.url ?? "");
  const [env, setEnv] = useState(toLines(start.env, "="));
  const [headers, setHeaders] = useState(toLines(start.headers, ": "));
  const [error, setError] = useState<string | null>(null);
  const http = transport === "http";
  const save = async () => {
    const envValues = fromLines(env, "=");
    const headerValues = fromLines(headers, ":");
    if (!name.trim() || !(http ? url.trim() : command.trim())) return setError(http ? t.mcp.needsUrl : t.mcp.needsCommand);
    if (!envValues || !headerValues) return setError(t.mcp.badLines);
    const taken = props.agents.find((item) => item.agent_id === agent)?.servers.some((item) => item.name === name.trim());
    if (!props.server && taken) return setError(t.mcp.taken(name.trim()));
    try {
      await call("mcp.save", {
        agent_id: agent,
        name: name.trim(),
        server: {
          name: name.trim(),
          on: start.on,
          transport,
          command: http ? null : command.trim(),
          args: http ? [] : args.split("\n").filter((line) => line.trim() !== ""),
          url: http ? url.trim() : null,
          env: http ? {} : envValues,
          headers: http ? headerValues : {},
        },
      });
    } catch (failure) {
      return setError(messageOf(failure));
    }
    props.onClose();
    await change(async () => ({ text: t.mcp.saved(name.trim(), props.nameOf(agent)) }), []);
    await props.onSaved();
  };
  return (
    <Dialog
      title={props.server ? t.mcp.editTitle(props.server.name) : t.mcp.add}
      onClose={props.onClose}
      onSubmit={save}
      footer={
        <>
          <Button onClick={props.onClose}>{t.common.cancel}</Button>
          <Button kind="main" onClick={save}>{t.common.save}</Button>
        </>
      }
    >
      {!props.server && (
        <Field label={t.filter.agent}>
          {(id) => (
            <Select id={id} label={t.filter.agent} value={agent} onChange={setAgent}
              options={props.agents.map((item) => ({ value: item.agent_id, label: props.nameOf(item.agent_id) }))} />
          )}
        </Field>
      )}
      <TextField autoFocus required label={t.common.name} disabled={props.server !== null} value={name} onInput={setName} />
      <Group label={t.mcp.kind}>
        <Choice label={t.mcp.kind} value={transport} onChange={(value) => setTransport(value as McpServer["transport"])}
          options={[{ value: "stdio", label: t.mcp.stdio }, { value: "http", label: t.mcp.http }]} />
      </Group>
      {http ? (
        <>
          <TextField mono required label={t.mcp.url} placeholder="https://" value={url} onInput={setUrl} />
          <TextField mono rows={3} label={t.mcp.headers} hint={t.mcp.secretHint} value={headers} onInput={setHeaders} placeholder="Authorization: Bearer …" />
        </>
      ) : (
        <>
          <TextField mono required label={t.mcp.command} placeholder="npx" value={command} onInput={setCommand} />
          <TextField mono rows={3} label={t.mcp.args} hint={t.mcp.argsHint} value={args} onInput={setArgs} />
          <TextField mono rows={3} label={t.mcp.env} hint={t.mcp.secretHint} value={env} onInput={setEnv} placeholder="API_KEY=…" />
        </>
      )}
      {error && <p className="error" role="alert">{error}</p>}
    </Dialog>
  );
}
