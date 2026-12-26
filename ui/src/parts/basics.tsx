// Small pieces every screen uses. They add words, waiting and errors to the
// components in ../ui.

import { LoaderCircle } from "lucide-react";
import { useEffect, useId, useRef, useState, type ComponentProps, type MouseEvent, type ReactNode } from "react";
import type { Finding } from "../api.ts";
import { number } from "../lib/format.ts";
import { cn } from "../lib/utils.ts";
import { say, sayError } from "../store.ts";
import { t } from "../text/index.ts";
import { Alert } from "../ui/alert.tsx";
import { Badge } from "../ui/badge.tsx";
import { Button as BaseButton } from "../ui/button.tsx";
import { Card, CardContent, CardDescription, CardHeader } from "../ui/card.tsx";
import { Checkbox } from "../ui/checkbox.tsx";
import { Input, Label, Textarea } from "../ui/input.tsx";
import { Select as SelectRoot, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select.tsx";
import { Switch as BaseSwitch } from "../ui/switch.tsx";
import { TABS_LIST, TABS_TRIGGER } from "../ui/tabs.ts";
import { ToggleGroup, ToggleGroupItem } from "../ui/toggle-group.tsx";
import { Icon, type IconName } from "./icons.tsx";

type ButtonProps = Omit<ComponentProps<"button">, "onClick"> & {
  kind?: "main" | "plain" | "quiet" | "danger";
  icon?: IconName;
  /** For buttons that show only an icon. */
  label?: string;
  small?: boolean;
  onClick?: (event: MouseEvent<HTMLButtonElement>) => unknown;
};

const VARIANTS = { main: "default", plain: "outline", quiet: "ghost", danger: "destructive" } as const;

/** While the click's work runs, the button cannot be pressed again. */
export function Button({ kind = "plain", icon, label, small, onClick, children, ...rest }: ButtonProps) {
  const [busy, setBusy] = useState(false);
  const alive = useAlive();
  const press = async (event: MouseEvent<HTMLButtonElement>) => {
    if (busy) {
      event.preventDefault();
      return;
    }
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
    <BaseButton
      type="button"
      variant={VARIANTS[kind]}
      size={children ? (small ? "sm" : "default") : small ? "icon-sm" : "icon"}
      {...rest}
      aria-label={label}
      title={rest.title ?? label}
      aria-busy={busy || undefined}
      aria-disabled={busy || undefined}
      onClick={press}
    >
      {busy ? <LoaderCircle className="animate-spin" aria-hidden="true" /> : icon && <Icon name={icon} />}
      {children && <span>{children}</span>}
    </BaseButton>
  );
}

/** False once the component is gone, when its state must not change any more. */
function useAlive() {
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => void (alive.current = false);
  }, []);
  return alive;
}

export function Switch(props: {
  on: boolean;
  label: string;
  hideLabel?: boolean;
  disabled?: boolean;
  title?: string;
  onChange: (on: boolean) => unknown;
}) {
  const [busy, setBusy] = useState(false);
  const alive = useAlive();
  const id = useId();
  const flip = async (on: boolean) => {
    if (busy) return;
    setBusy(true);
    try {
      await props.onChange(on);
    } finally {
      if (alive.current) setBusy(false);
    }
  };
  const control = (
    <BaseSwitch
      id={id}
      checked={props.on}
      aria-label={props.hideLabel ? props.label : undefined}
      aria-busy={busy || undefined}
      disabled={props.disabled}
      title={props.title}
      onCheckedChange={flip}
    />
  );
  if (props.hideLabel) return control;
  return (
    <div className="switch-line">
      <Label htmlFor={id}>{props.label}</Label>
      {control}
    </div>
  );
}

export function Check(props: {
  on: boolean;
  some?: boolean;
  label: ReactNode;
  hideLabel?: boolean;
  disabled?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className={cn("check", props.disabled && "opacity-60")}>
      <Checkbox
        checked={props.on ? true : props.some ? "indeterminate" : false}
        disabled={props.disabled}
        onCheckedChange={(on) => props.onChange(on === true)}
      />
      <span className={props.hideLabel ? "sr-only" : "min-w-0"}>{props.label}</span>
    </label>
  );
}

export function Field(props: {
  label: string;
  hint?: ReactNode;
  children: (id: string, hintId: string | undefined) => ReactNode;
}) {
  const id = useId();
  const hintId = props.hint ? `${id}-hint` : undefined;
  return (
    <div className="field">
      <Label htmlFor={id}>{props.label}</Label>
      {props.children(id, hintId)}
      {props.hint && <div className="hint" id={hintId}>{props.hint}</div>}
    </div>
  );
}

/** Like `Field`, for a group of controls that has no single one to name. */
export function Group(props: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <div className="field">
      <span className="field-label">{props.label}</span>
      {props.children}
      {props.hint && <p className="hint">{props.hint}</p>}
    </div>
  );
}

export function TextField(props: {
  label: string;
  value: string;
  onInput: (value: string) => void;
  hint?: ReactNode;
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
    spellCheck: false,
    autoComplete: "off",
    "data-autofocus": props.autoFocus,
    className: props.mono ? "font-mono" : "",
    onChange: (event: { currentTarget: { value: string } }) => props.onInput(event.currentTarget.value),
  } as const;
  return (
    <Field label={props.label} hint={props.hint}>
      {(id, hintId) => props.rows
        ? <Textarea {...shared} id={id} aria-describedby={hintId} rows={props.rows} />
        : <Input {...shared} type="text" id={id} aria-describedby={hintId} />}
    </Field>
  );
}

export type Option = { value: string; label: string };

/** The component below does not take an empty value, so ours gets a name. */
const NONE = "(none)";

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
  return (
    <SelectRoot value={props.value || NONE} onValueChange={(value) => props.onChange(value === NONE ? "" : value)}>
      <SelectTrigger
        id={props.id}
        size={props.inside ? "sm" : "default"}
        aria-label={props.inside ? props.label : undefined}
        className={props.inside ? cn("filter gap-1.5 border-dashed px-2.5", active && "border-solid bg-accent dark:bg-input/60") : ""}
      >
        {props.inside && <span className="text-muted-foreground" aria-hidden="true">{props.label}</span>}
        <span className={cn("truncate", props.inside && "max-w-40 font-medium")}><SelectValue /></span>
      </SelectTrigger>
      <SelectContent>
        {props.options.map((option) => <SelectItem key={option.value} value={option.value || NONE}>{option.label}</SelectItem>)}
      </SelectContent>
    </SelectRoot>
  );
}

/** A short set of choices shown side by side. */
export function Choice(props: {
  label: string;
  value: string;
  options: Option[];
  onChange: (value: string) => void;
}) {
  return (
    // Pressing the chosen one again gives an empty value, which means nothing here.
    <ToggleGroup type="single" className="choice" aria-label={props.label} value={props.value} onValueChange={(value: string) => value && props.onChange(value)}>
      {props.options.map((option) => <ToggleGroupItem key={option.value} value={option.value}>{option.label}</ToggleGroupItem>)}
    </ToggleGroup>
  );
}

export type Tab = { id: string; label: string; count?: number; href: string };

export function Tabs({ tabs, value, label }: { tabs: Tab[]; value: string; label: string }) {
  return (
    <nav className={cn("tabs", TABS_LIST)} aria-label={label}>
      {tabs.map((tab) => (
        <a key={tab.id} href={tab.href} className={TABS_TRIGGER} aria-current={tab.id === value ? "page" : undefined}>
          {tab.label}
          {tab.count !== undefined && <span className="count">{number(tab.count)}</span>}
        </a>
      ))}
    </nav>
  );
}

export function Head(props: { title: string; about?: ReactNode; children?: ReactNode }) {
  return (
    <header className="head">
      <div className="head-text">
        <h1 tabIndex={-1}>{props.title}</h1>
        {props.about && <p>{props.about}</p>}
      </div>
      {props.children && <div className="head-actions">{props.children}</div>}
    </header>
  );
}

/** A card with a title. `flush` lets a list reach the edges. */
export function Section(props: {
  title?: ReactNode;
  about?: ReactNode;
  actions?: ReactNode;
  id?: string;
  flush?: boolean;
  className?: string;
  children?: ReactNode;
}) {
  const hasContent = props.children !== undefined && props.children !== null && props.children !== false;
  return (
    <Card id={props.id} className={cn("panel", props.flush && hasContent && "gap-3 pb-0", props.className)}>
      {props.title && (
        <CardHeader>
          <div className="min-w-0">
            <h2>{props.title}</h2>
            {props.about && <CardDescription className="mt-1">{props.about}</CardDescription>}
          </div>
          {props.actions && <div className="line-actions">{props.actions}</div>}
        </CardHeader>
      )}
      {hasContent && <CardContent className={props.flush ? "px-0" : "content"}>{props.children}</CardContent>}
    </Card>
  );
}

export function Empty(props: { title: string; text?: ReactNode; children?: ReactNode }) {
  return (
    <div className="empty">
      <h2>{props.title}</h2>
      {props.text && <p>{props.text}</p>}
      {props.children && <div className="empty-actions">{props.children}</div>}
    </div>
  );
}

/** Loading, error, or the content once there is data. */
export function Loaded<T>(props: {
  data: T | null;
  error: string | null;
  retry: () => unknown;
  children: (data: T) => ReactNode;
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
    <div className="loading" role="status">
      <span className="sr-only">{t.common.loading}</span>
      {["w-2/5", "w-full", "w-11/12", "w-full", "w-3/4"].map((width, index) => (
        <div key={index} className={cn("h-5 animate-pulse rounded-md bg-accent", width)} />
      ))}
    </div>
  );
}

export function Note(props: { tone?: "info" | "warning" | "danger"; children: ReactNode }) {
  const tone = props.tone ?? "info";
  return (
    <Alert className={`note ${tone}`} variant={tone === "danger" ? "destructive" : tone === "warning" ? "warning" : "default"}>
      {tone !== "info" && <Icon name="warning" />}
      <div className="min-w-0 flex-1">{props.children}</div>
    </Alert>
  );
}

export function Path({ path }: { path: string }) {
  return <span className="path" title={path}>{path.replace(/^\/(?:Users|home)\/[^/]+(?=\/|$)/, "~")}</span>;
}

export function CopyButton({ text }: { text: string }) {
  return (
    <Button small kind="quiet" onClick={async () => {
      await navigator.clipboard.writeText(text);
      say(t.common.copied);
    }}>{t.common.copy}</Button>
  );
}

const LEVELS = { danger: "destructive", warning: "warning", info: "secondary" } as const;

/** What the safety check found, with the worst first. It never says "safe". */
export function Findings({ findings }: { findings: Finding[] }) {
  const rank = { danger: 0, warning: 1, info: 2 };
  const sorted = [...findings].sort((a, b) => rank[a.level] - rank[b.level]);
  if (sorted.length === 0) return <p className="muted">{t.safety.none}</p>;
  return (
    <ul className="findings">
      {sorted.map((finding, index) => (
        <li key={index} className={finding.level}>
          <p>
            <Badge variant={LEVELS[finding.level]}>{t.safety.level[finding.level]}</Badge> <strong>{finding.title}</strong>
          </p>
          <p className="muted">
            <span className="path">{finding.file}{finding.line === null ? "" : `:${finding.line}`}</span>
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
    <span className="move">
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
