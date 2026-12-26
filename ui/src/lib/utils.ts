import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

/** Joins class names. Of two that disagree, the last one wins. */
export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

/**
 * Where dialogs, menus and lists are drawn. It lies inside the app, so that
 * they disappear with it when the program has stopped.
 */
export function layer(): HTMLElement | undefined {
  return document.getElementById("layer") ?? undefined;
}

/** Keys pressed in these belong to them, not to the page. */
export const OWN_KEYS = "input, textarea, select, [role=combobox], [role=dialog], [role=alertdialog], [role=menu], [role=listbox]";
