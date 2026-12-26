// A button that opens a short list of actions.

import { useEffect, useRef, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { Icon, type IconName } from "./icons.tsx";

export type MenuItem = { label: string; icon?: IconName; danger?: boolean; disabled?: boolean; run: () => unknown };

export function Menu(props: { label: string; icon?: IconName; text?: string; small?: boolean; items: MenuItem[] }) {
  const { open, setOpen, box } = usePopup();
  const press = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    if (open) box.current?.querySelector<HTMLElement>("[role=menuitem]:not(:disabled)")?.focus();
  }, [open]);
  const onKeyDown = (event: KeyboardEvent) => {
    const items = [...box.current!.querySelectorAll<HTMLElement>("[role=menuitem]:not(:disabled)")];
    const index = items.indexOf(document.activeElement as HTMLElement);
    const steps: Record<string, number> = {
      ArrowDown: (index + 1) % items.length,
      ArrowUp: (index - 1 + items.length) % items.length,
      Home: 0,
      End: items.length - 1,
    };
    const next = steps[event.key];
    if (open && next !== undefined) {
      event.preventDefault();
      items[next]?.focus();
    } else if (open && event.key === "Tab") {
      setOpen(false);
    } else if (!open && event.key === "ArrowDown") {
      event.preventDefault();
      setOpen(true);
    }
  };
  return (
    <span class="menu" ref={box} onKeyDown={onKeyDown}>
      <button
        ref={press}
        type="button"
        class={`button quiet${props.small ? " small" : ""}${props.text ? "" : " only-icon"}`}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-label={props.text ? undefined : props.label}
        title={props.label}
        onClick={() => setOpen(!open)}
      >
        {props.text && <span>{props.text}</span>}
        <Icon name={props.icon ?? "more"} />
      </button>
      {open && (
        <div class="popup menu-items" role="menu" aria-label={props.label}>
          {props.items.map((item) => (
            <button
              key={item.label}
              type="button"
              role="menuitem"
              tabIndex={-1}
              class={item.danger ? "danger" : ""}
              disabled={item.disabled}
              onClick={() => {
                press.current?.focus();
                setOpen(false);
                void item.run();
              }}
            >
              {item.icon && <Icon name={item.icon} />}
              {item.label}
            </button>
          ))}
        </div>
      )}
    </span>
  );
}

/** A button that shows a small panel with text or controls. */
export function Popover(props: { label: string; text?: ComponentChildren; icon?: IconName; class?: string; children: ComponentChildren }) {
  const { open, setOpen, box } = usePopup();
  return (
    <span class={`menu ${props.class ?? ""}`} ref={box}>
      <button
        type="button"
        class={`button quiet small${props.text ? "" : " only-icon"}`}
        aria-expanded={open}
        aria-label={props.text ? undefined : props.label}
        title={props.label}
        onClick={() => setOpen(!open)}
      >
        {props.icon && <Icon name={props.icon} />}
        {props.text && <span>{props.text}</span>}
      </button>
      {open && <div class="popup panel" role="group" aria-label={props.label}>{props.children}</div>}
    </span>
  );
}

function usePopup() {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    const outside = (event: Event) => {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.stopPropagation();
      event.preventDefault();
      setOpen(false);
      box.current?.querySelector("button")?.focus();
    };
    addEventListener("pointerdown", outside, true);
    addEventListener("keydown", escape, true);
    return () => {
      removeEventListener("pointerdown", outside, true);
      removeEventListener("keydown", escape, true);
    };
  }, [open]);
  return { open, setOpen, box };
}
