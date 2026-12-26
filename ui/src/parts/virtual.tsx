// Draws only the rows that can be seen, so 2,000 skills stay fast.

import type { ComponentChildren } from "preact";
import { useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";

const EXTRA = 8;

export function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState(0);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    setWidth(element.clientWidth);
    const watcher = new ResizeObserver(() => setWidth(element.clientWidth));
    watcher.observe(element);
    return () => watcher.disconnect();
  }, []);
  return [ref, width] as const;
}

/** Row heights are in rem, so they follow the text size. */
export function VirtualList<T>(props: {
  items: T[];
  height: (item: T) => number;
  keep?: number;
  /** Scrolls this row into view when it changes. */
  reveal?: { index: number; turn: number } | null;
  render: (item: T, index: number, top: number, height: number) => ComponentChildren;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ from: 0, to: 900, rem: 16 });
  const { tops, total } = useMemo(() => {
    const tops = new Float64Array(props.items.length + 1);
    props.items.forEach((item, index) => (tops[index + 1] = tops[index]! + props.height(item) * view.rem));
    return { tops, total: tops[props.items.length]! };
  }, [props.items, props.height, view.rem]);

  useLayoutEffect(() => {
    const element = box.current!;
    const scroller = element.closest<HTMLElement>("[data-scroll]")!;
    let frame = 0;
    const measure = () => {
      frame = 0;
      const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || 16;
      const from = scroller.getBoundingClientRect().top - element.getBoundingClientRect().top;
      const to = from + scroller.clientHeight;
      // Small moves stay inside the extra rows, so nothing has to be drawn.
      setView((old) =>
        Math.abs(old.from - from) < rem * 6 && Math.abs(old.to - to) < rem * 6 && old.rem === rem ? old : { from, to, rem });
    };
    const later = () => {
      if (!frame) frame = requestAnimationFrame(measure);
    };
    measure();
    scroller.addEventListener("scroll", later, { passive: true });
    const watcher = new ResizeObserver(later);
    watcher.observe(scroller);
    watcher.observe(element);
    return () => {
      if (frame) cancelAnimationFrame(frame);
      scroller.removeEventListener("scroll", later);
      watcher.disconnect();
    };
  }, []);

  useLayoutEffect(() => {
    if (!props.reveal || props.reveal.index < 0) return;
    const { index } = props.reveal;
    const element = box.current!;
    const scroller = element.closest<HTMLElement>("[data-scroll]")!;
    const sticky = scroller.querySelector<HTMLElement>("[data-sticky]")?.offsetHeight ?? 0;
    const offset = element.getBoundingClientRect().top - scroller.getBoundingClientRect().top + scroller.scrollTop;
    const top = offset + (tops[index] ?? 0);
    const bottom = offset + (tops[index + 1] ?? 0);
    if (top < scroller.scrollTop + sticky) scroller.scrollTop = top - sticky;
    else if (bottom > scroller.scrollTop + scroller.clientHeight - 8) scroller.scrollTop = bottom - scroller.clientHeight + 8;
  }, [props.reveal]);

  let first = search(tops, view.from) - EXTRA;
  let last = search(tops, view.to) + EXTRA;
  first = Math.max(0, first);
  last = Math.min(props.items.length - 1, last);
  const indexes: number[] = [];
  for (let index = first; index <= last; index += 1) indexes.push(index);
  const keep = props.keep ?? -1;
  if (keep >= 0 && keep < props.items.length && (keep < first || keep > last)) indexes.push(keep);

  return (
    <div class="virtual" role="presentation" ref={box} style={{ height: `${total}px` }}>
      {indexes.map((index) =>
        props.render(props.items[index]!, index, tops[index]!, tops[index + 1]! - tops[index]!))}
    </div>
  );
}

/** The last row that starts at or before `offset`. */
function search(tops: Float64Array, offset: number): number {
  let low = 0;
  let high = tops.length - 1;
  while (low < high) {
    const middle = (low + high + 1) >> 1;
    if (tops[middle]! <= offset) low = middle;
    else high = middle - 1;
  }
  return low;
}
