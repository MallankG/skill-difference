// A button that opens a short list of actions, and one that opens a panel.

import { useRef, useState, type ReactNode } from "react";
import { Button } from "../ui/button.tsx";
import {
  DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger, Popover as PopoverRoot, PopoverContent, PopoverTrigger,
} from "../ui/menu.tsx";
import { Icon, type IconName } from "./icons.tsx";

export type MenuItem = { label: string; icon?: IconName; danger?: boolean; disabled?: boolean; run: () => unknown };

export function Menu(props: { label: string; small?: boolean; items: MenuItem[] }) {
  const press = useRef<HTMLButtonElement>(null);
  const chosen = useRef<MenuItem | null>(null);
  return (
    // Not modal: the page behind can still be scrolled and clicked.
    <DropdownMenu modal={false}>
      <DropdownMenuTrigger asChild>
        <Button ref={press} type="button" variant="ghost" size={props.small ? "icon-sm" : "icon"} aria-label={props.label} title={props.label}>
          <Icon name="more" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent
        align="end"
        aria-label={props.label}
        onCloseAutoFocus={(event) => {
          // The action comes last. A dialog it opens then gives the focus
          // back to this button.
          const item = chosen.current;
          chosen.current = null;
          if (!item) return;
          event.preventDefault();
          press.current?.focus();
          void item.run();
        }}
      >
        {props.items.map((item) => (
          <DropdownMenuItem key={item.label} variant={item.danger ? "destructive" : "default"} disabled={item.disabled} onSelect={() => void (chosen.current = item)}>
            {item.icon && <Icon name={item.icon} />}
            {item.label}
          </DropdownMenuItem>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** A button that shows a small panel with text or controls. */
export function Popover(props: { label: string; text: ReactNode; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <PopoverRoot open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button type="button" variant="ghost" size="sm" className="text-muted-foreground">{props.text}</Button>
      </PopoverTrigger>
      <PopoverContent aria-label={props.label}>{props.children}</PopoverContent>
    </PopoverRoot>
  );
}
