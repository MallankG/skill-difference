// The icons of the page, by what they mean here. Drawn by Lucide.

import {
  ArchiveRestore, ArrowUp, ChartColumn, Check, ChevronDown, ChevronLeft, ChevronRight, ChevronUp, CirclePower, Compass, CloudUpload, Download,
  Ellipsis, FileText, Folder, FolderGit2, Bot, Layers, Library, Menu, Plug, Plus, RefreshCw, Search, Settings, Sparkles, Star, Tag, Trash2,
  TriangleAlert, X, type LucideIcon,
} from "lucide-react";
import { cn } from "../lib/utils.ts";

const ICONS = {
  skills: Library,
  broom: Sparkles,
  discover: Compass,
  install: Download,
  agents: Bot,
  presets: Layers,
  projects: FolderGit2,
  mcp: Plug,
  usage: ChartColumn,
  trash: Trash2,
  backup: CloudUpload,
  settings: Settings,
  search: Search,
  close: X,
  menu: Menu,
  back: ChevronLeft,
  next: ChevronRight,
  up: ChevronUp,
  down: ChevronDown,
  check: Check,
  warning: TriangleAlert,
  star: Star,
  update: ArrowUp,
  off: CirclePower,
  tag: Tag,
  folder: Folder,
  more: Ellipsis,
  plus: Plus,
  file: FileText,
  refresh: RefreshCw,
  restore: ArchiveRestore,
} satisfies Record<string, LucideIcon>;

export type IconName = keyof typeof ICONS;

export function Icon({ name, filled, className }: { name: IconName; filled?: boolean; className?: string }) {
  const Drawing = ICONS[name];
  return <Drawing className={cn("icon size-4 shrink-0", filled && "fill-current", className)} aria-hidden="true" />;
}

/** Two overlapping sheets: the same thing, twice, not quite equal. */
export function Logo() {
  return (
    <span className="flex size-8 shrink-0 items-center justify-center rounded-lg bg-primary text-primary-foreground" aria-hidden="true">
      <svg viewBox="0 0 18 18" className="size-[1.125rem]">
        <path fill="currentColor" d="M3 2h7a1 1 0 0 1 1 1v2H7a2 2 0 0 0-2 2v4H3a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1z" />
        <rect x="7" y="7" width="9" height="9" rx="1.2" fill="none" stroke="currentColor" strokeWidth="1.6" />
      </svg>
    </span>
  );
}
