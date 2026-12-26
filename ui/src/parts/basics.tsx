// Small pieces every screen uses.

import type { ButtonHTMLAttributes, ComponentChildren } from "preact";
import { useEffect, useId, useRef, useState } from "preact/hooks";
import type { Finding } from "../api.ts";
import { number } from "../lib/format.ts";
import { say, sayError } from "../store.ts";
import { t } from "../text/index.ts";
import { Icon, type IconName } from "./icons.tsx";

type ButtonProps = Omit<ButtonHTMLAttributes<HTMLButtonElement>, "onClick" | "icon"> & {
  kind?: "main" | "plain" | "quiet" | "danger";
  icon?: IconName;
  /** For buttons that show only an icon. */
  label?: string;
  small?: boolean;
  onClick?: (event: MouseEvent) => unknown;
};

/** While the click's work runs, the button cannot be pressed again. */
export function Button({ kind = "plain", icon, label, small, onClick, children, disabled, ...rest }: ButtonProps) {
  const [busy, setBusy] = useState(false);
  const alive = useRef(true);
  useEffect(() => () => void (alive.current = false), []);
  const press = async (event: MouseEvent) => {
    if (busy) return;
    const result = onClick?.(event);
    if (!(result instanceof Promise)) return;
    setBusy(true);
    try {
      await result;
    } catch (error) {
      sayError(error);
    } finally {
      if (alive.current) setBusy(false);
    }
  };
  return (
    <button
      type="button"
      {...rest}
      class={`button ${kind}${small ? " small" : ""}${children ? "" : " only-icon"}`}
      aria-label={label}
      title={rest.title ?? label}
      aria-busy={busy || undefined}
      aria-disabled={busy || undefined}
      disabled={disabled}
      onClick={press}
    >
      {icon && <Icon name={icon} />}
      {children && <span>{children}</span>}
    </button>
  );
}

export function Switch(props: {
  on: boolean;
  label: string;
  hideLabel?: boolean;
  disabled?: boolean;
  title?: string;
  describedBy?: string;
  onChange: (on: boolean) => unknown;
}) {
  const [busy, setBusy] = useState(false);
  const alive = useRef(true);
  useEffect(() => () => void (alive.current = false), []);
  const flip = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await props.onChange(!props.on);
    } finally {
      if (alive.current) setBusy(false);
    }
  };
  return (
    <button
      type="button"
      role="switch"
      class="switch"
      aria-checked={props.on}
      aria-label={props.hideLabel ? props.label : undefined}
      aria-describedby={props.describedBy}
      aria-busy={busy || undefined}
      disabled={props.disabled}
      title={props.title}
      onClick={flip}
    >
      <span class="track" />
      {!props.hideLabel && <span class="switch-label">{props.label}</span>}
    </button>
  );
}

export function Check(props: {
  on: boolean;
  some?: boolean;
  label: ComponentChildren;
  hideLabel?: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ref.current) ref.current.indeterminate = Boolean(props.some && !props.on);
  });
  return (
    <label class={`check${props.disabled ? " disabled" : ""}`}>
      <input
        ref={ref}
        type="checkbox"
        checked={props.on}
        disabled={props.disabled}
        onChange={(event) => props.onChange(event.currentTarget.checked)}
      />
      <span class={props.hideLabel ? "hidden-text" : ""}>{props.label}</span>
    </label>
  );
}

export function Field(props: {
  label: string;
  hint?: ComponentChildren;
  children: (id: string, hintId: string | undefined) => ComponentChildren;
}) {
  const id = useId();
  const hintId = props.hint ? `${id}-hint` : undefined;
  return (
    <div class="field">
      <label for={id}>{props.label}</label>
      {props.children(id, hintId)}
      {props.hint && <p class="hint" id={hintId}>{props.hint}</p>}
    </div>
  );
}

export function TextField(props: {
  label: string;
  value: string;
  onInput: (value: string) => void;
  hint?: ComponentChildren;
  placeholder?: string;
  mono?: boolean;
  rows?: number;
  required?: boolean;
  disabled?: boolean;
  autoFocus?: boolean;
}) {
  const shared = {
    value: props.value,
    placeholder: props.placeholder,
    required: props.required,
    disabled: props.disabled,
    spellcheck: false,
    autocomplete: "off",
    "data-autofocus": props.autoFocus,
    class: `input${props.mono ? " mono" : ""}`,
    onInput: (event: { currentTarget: { value: string } }) => props.onInput(event.currentTarget.value),
  } as const;
  return (
    <Field label={props.label} hint={props.hint}>
      {(id, hintId) => props.rows
        ? <textarea {...shared} id={id} aria-describedby={hintId} rows={props.rows} />
        : <input {...shared} type="text" id={id} aria-describedby={hintId} />}
    </Field>
  );
}

export type Option = { value: string; label: string };

export function Select(props: {
  label: string;
  value: string;
  options: Option[];
  onChange: (value: string) => void;
  /** Draws the label inside the control, for filter rows. */
  inside?: boolean;
  id?: string;
}) {
  const active = props.inside && props.value !== props.options[0]?.value;
  const select = (
    <select
      id={props.id}
      class={props.inside ? "" : "input"}
      aria-label={props.inside ? props.label : undefined}
      value={props.value}
      onChange={(event) => props.onChange(event.currentTarget.value)}
    >
      {props.options.map((option) => (
        <option key={option.value} value={option.value} selected={option.value === props.value}>{option.label}</option>
      ))}
    </select>
  );
  if (!props.inside) return select;
  return (
    <span class={`filter${active ? " active" : ""}`}>
      <span class="filter-label" aria-hidden="true">{props.label}</span>
      {select}
      <Icon name="down" />
    </span>
  );
}

/** A short set of choices shown side by side. */
export function Choice(props: {
  label: string;
  value: string;
  options: Option[];
  onChange: (value: string) => void;
}) {
  const name = useId();
  return (
    <fieldset class="choice">
      <legend class="hidden-text">{props.label}</legend>
      {props.options.map((option) => (
        <label key={option.value} class={option.value === props.value ? "on" : ""}>
          <input
            type="radio"
            name={name}
            value={option.value}
            checked={option.value === props.value}
            onChange={() => props.onChange(option.value)}
          />
          <span>{option.label}</span>
        </label>
      ))}
    </fieldset>
  );
}

export type Tab = { id: string; label: string; count?: number; href: string };

export function Tabs({ tabs, value, label }: { tabs: Tab[]; value: string; label: string }) {
  return (
    <nav class="tabs" aria-label={label}>
      {tabs.map((tab) => (
        <a key={tab.id} href={tab.href} aria-current={tab.id === value ? "page" : undefined}>
          {tab.label}
          {tab.count !== undefined && <span class="count">{number(tab.count)}</span>}
        </a>
      ))}
    </nav>
  );
}

export function Head(props: { title: string; about?: ComponentChildren; children?: ComponentChildren }) {
  return (
    <header class="head">
      <div class="head-text">
        <h1 tabIndex={-1}>{props.title}</h1>
        {props.about && <p>{props.about}</p>}
      </div>
      {props.children && <div class="head-actions">{props.children}</div>}
    </header>
  );
}

export function Empty(props: { title: string; text?: ComponentChildren; children?: ComponentChildren }) {
  return (
    <div class="empty">
      <h2>{props.title}</h2>
      {props.text && <p>{props.text}</p>}
      {props.children && <div class="empty-actions">{props.children}</div>}
    </div>
  );
}

/** Loading, error, or the content once there is data. */
export function Loaded<T>(props: {
  data: T | null;
  error: string | null;
  retry: () => unknown;
  children: (data: T) => ComponentChildren;
}) {
  if (props.data !== null) return <>{props.children(props.data)}</>;
  if (props.error) {
    return (
      <Empty title={t.common.couldNotLoad} text={props.error}>
        <Button onClick={props.retry}>{t.common.tryAgain}</Button>
      </Empty>
    );
  }
  return <Loading />;
}

export function Loading() {
  return (
    <div class="loading" role="status">
      <span class="hidden-text">{t.common.loading}</span>
      <i /><i /><i /><i /><i />
    </div>
  );
}

export function Note(props: { tone?: "info" | "warning" | "danger"; children: ComponentChildren }) {
  const tone = props.tone ?? "info";
  return (
    <div class={`note ${tone}`}>
      {tone !== "info" && <Icon name="warning" />}
      <div>{props.children}</div>
    </div>
  );
}

export function Path({ path }: { path: string }) {
  return <span class="path" title={path}>{path.replace(/^\/(?:Users|home)\/[^/]+(?=\/|$)/, "~")}</span>;
}

export function CopyButton({ text }: { text: string }) {
  return (
    <Button small kind="quiet" onClick={async () => {
      await navigator.clipboard.writeText(text);
      say(t.common.copied);
    }}>{t.common.copy}</Button>
  );
}

/** What the safety check found, with the worst first. It never says "safe". */
export function Findings({ findings }: { findings: Finding[] }) {
  const rank = { danger: 0, warning: 1, info: 2 };
  const sorted = [...findings].sort((a, b) => rank[a.level] - rank[b.level]);
  if (sorted.length === 0) return <p class="muted">{t.safety.none}</p>;
  return (
    <ul class="findings">
      {sorted.map((finding, index) => (
        <li key={index} class={finding.level}>
          <p>
            <strong class="level">{t.safety.level[finding.level]}</strong> {finding.title}
          </p>
          <p class="muted">
            <span class="path">{finding.file}{finding.line === null ? "" : `:${finding.line}`}</span>
          </p>
          {finding.excerpt && <pre tabIndex={0}><code>{finding.excerpt}</code></pre>}
        </li>
      ))}
    </ul>
  );
}

/** Buttons to move an item, which also work from the keyboard. */
export function MoveButtons(props: { name: string; first: boolean; last: boolean; move: (by: -1 | 1) => unknown }) {
  return (
    <span class="move">
      <Button small kind="quiet" icon="up" label={t.common.moveUp(props.name)} disabled={props.first} onClick={() => props.move(-1)} />
      <Button small kind="quiet" icon="down" label={t.common.moveDown(props.name)} disabled={props.last} onClick={() => props.move(1)} />
    </span>
  );
}

export function moved<T>(items: T[], index: number, by: number): T[] {
  const next = [...items];
  const [item] = next.splice(index, 1);
  if (item !== undefined) next.splice(index + by, 0, item);
  return next;
}
