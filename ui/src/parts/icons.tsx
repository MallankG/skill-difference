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

/** One S, cut in half. The halves no longer line up. The same drawing is in `docs/logo.svg` and `index.html`. */
export function Logo() {
  return (
    <svg viewBox="0 0 64 64" className="size-8 shrink-0" aria-hidden="true">
      <rect x="0.5" y="0.5" width="63" height="63" rx="15" fill="var(--logo)" stroke="var(--border)" />
      <path fill="var(--logo-top)" d="M36.5 29.5 17.5 33.1Q15 31.7 13.7 29.8Q12.2 27.4 12.2 23.8Q12.2 20.1 14.1 17.3Q16 14.5 19.6 12.9Q23.2 11.3 28.2 11.3Q33.5 11.3 37.1 13.1Q40.7 14.9 42.7 18.1Q44.7 21.2 45 25.3L34.2 25.8Q34.1 23.9 33.3 22.7Q32.6 21.4 31.2 20.7Q29.9 20 28.1 20Q25.7 20 24.4 20.9Q23.2 21.9 23.2 23.4Q23.2 24.7 23.8 25.5Q24.4 26.4 25.9 26.9Q27.4 27.5 30 27.9Q33.7 28.6 36.5 29.5Z" />
      <path fill="var(--logo-bottom)" d="M36.2 52.9Q30.7 52.9 26.8 51.2Q23 49.4 20.9 46.2Q18.7 43 18.4 38.7L29.4 38.2Q29.6 40.1 30.5 41.5Q31.3 42.9 32.8 43.6Q34.2 44.3 36.3 44.3Q38 44.3 39.2 43.9Q40.3 43.5 41 42.8Q41.6 42 41.6 40.8Q41.6 39.7 41 38.9Q40.5 38.1 39 37.5Q37.4 36.8 34.4 36.2Q31.9 35.7 29.8 35.1L48 31.7Q50.1 33.1 51.1 34.8Q52.6 37.2 52.6 40.4Q52.6 44.2 50.6 47Q48.7 49.9 45 51.4Q41.4 52.9 36.2 52.9Z" />
    </svg>
  );
}
