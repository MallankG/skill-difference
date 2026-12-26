// Icons drawn for this page: 16 × 16, one line weight.

const SHAPES = {
  skills: "M2.5 3.5h11M2.5 8h11M2.5 12.5h7",
  broom: "M13.5 2.5 8.6 7.4M6.8 6.2l3 3-3.6 4.3-4-.2-.2-3.5z",
  install: "M8 2v8M4.8 7 8 10.2 11.2 7M2.5 13.5h11",
  agents: "M2.5 2.5h4.6v4.6H2.5zM8.9 8.9h4.6v4.6H8.9zM8.9 2.5h4.6v4.6H8.9zM2.5 8.9h4.6v4.6H2.5z",
  presets: "M2.5 5 8 2l5.5 3L8 8zM2.5 8.2 8 11.2l5.5-3M2.5 11.2 8 14.2l5.5-3",
  projects: "M1.8 4.2v8.6h12.4V5.6H8L6.4 3.4H1.8z",
  mcp: "M5.5 1.8v3.4M10.5 1.8v3.4M3.5 5.2h9v2.6a4.5 4.5 0 0 1-9 0zM8 12.3v2",
  usage: "M2.5 13.5h11M4 11V8M8 11V3M12 11V6",
  trash: "M2.5 4.2h11M6 4V2.4h4V4M4 4.2l.6 9.4h6.8l.6-9.4",
  backup: "M13.3 6.6A5.5 5.5 0 0 0 3.2 5.2M2.7 9.4a5.5 5.5 0 0 0 10.1 1.4M3 2.4v3h3M13 13.6v-3h-3",
  settings: "M2 4.5h7M12 4.5h2M2 11.5h2M7 11.5h7M10.5 2.9v3.2M5.5 9.9v3.2",
  search: "M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9zM10.4 10.4l3.4 3.4",
  close: "M3.5 3.5l9 9M12.5 3.5l-9 9",
  menu: "M2 4h12M2 8h12M2 12h12",
  back: "M9.8 3 4.8 8l5 5",
  next: "M6.2 3l5 5-5 5",
  up: "M3.5 9.8 8 5.2l4.5 4.6",
  down: "M3.5 6.2 8 10.8l4.5-4.6",
  check: "M3 8.4l3.4 3.4L13 4.8",
  warning: "M8 2.2 14.4 13.4H1.6zM8 6.4v3.4M8 11.6v.1",
  star: "M8 1.9l1.8 3.9 4.2.5-3.1 2.9.8 4.2L8 11.3l-3.7 2.1.8-4.2L2 6.3l4.2-.5z",
  update: "M8 13.5v-11M4 6.3 8 2.4l4 3.9",
  off: "M8 1.9v5.6M4.7 3.9a5.3 5.3 0 1 0 6.6 0",
  tag: "M2.3 2.3h5.4l6 6-5.4 5.4-6-6zM5.2 5.1v.1",
  folder: "M1.8 4.2v8.6h12.4V5.6H8L6.4 3.4H1.8z",
  more: "M3 8v.1M8 8v.1M13 8v.1",
  plus: "M8 2.8v10.4M2.8 8h10.4",
  file: "M3.5 1.8h6l3 3v9.4h-9zM9.3 2v3h3",
  refresh: "M13.2 8A5.2 5.2 0 1 1 11.5 4.1M11.8 1.6v2.8H9",
} as const;

export type IconName = keyof typeof SHAPES;

export function Icon({ name, filled }: { name: IconName; filled?: boolean }) {
  return (
    <svg class={`icon${filled ? " filled" : ""}`} viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      <path d={SHAPES[name]} />
    </svg>
  );
}

/** Two overlapping sheets: the same thing, twice, not quite equal. */
export function Logo() {
  return (
    <svg class="logo" viewBox="0 0 22 18" width="22" height="18" aria-hidden="true">
      <path class="logo-a" d="M1 1h13v10H1z" />
      <path class="logo-b" d="M8 6.5h13v10H8z" />
    </svg>
  );
}
