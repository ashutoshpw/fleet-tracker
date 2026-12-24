'use client';

import { useEffect, useRef, useState, type ReactNode } from 'react';
import { cn } from '@/lib/utils';

/** Rows above and below the visible ones, so that fast scrolling shows no gaps. */
const overscan = 6;
/** Used until the list has been measured. */
const defaultHeight = 600;

interface Props<T> {
  items: readonly T[];
  /** Pixels. Every row has the same height. */
  rowHeight: number;
  keyOf: (item: T) => string | number;
  renderRow: (item: T) => ReactNode;
  label: string;
  className?: string;
}

/** A list that only draws the rows in view, for thousands of items. */
export function VirtualList<T>({ items, rowHeight, keyOf, renderRow, label, className }: Props<T>) {
  const ref = useRef<HTMLDivElement>(null);
  const [height, setHeight] = useState(defaultHeight);
  const [topRow, setTopRow] = useState(0);

  useEffect(() => {
    const element = ref.current;
    if (!element) {
      return undefined;
    }
    const observer = new ResizeObserver(() => {
      // A hidden list has no height. It keeps its rows, so that it is there at once when shown.
      if (element.clientHeight) {
        setHeight(element.clientHeight);
      }
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, []);

  const visible = Math.ceil(height / rowHeight) + 1;
  // A shorter list may end above the row that was on top.
  const top = Math.min(topRow, Math.max(0, items.length - visible));
  const start = Math.max(0, top - overscan);
  const rows = items.slice(start, top + visible + overscan);

  return (
    <div
      ref={ref}
      className={cn('overflow-x-hidden overflow-y-auto overscroll-contain', className)}
      onScroll={(event) => setTopRow(Math.floor(event.currentTarget.scrollTop / rowHeight))}
    >
      <ul aria-label={label} className="relative" style={{ height: items.length * rowHeight }}>
        {rows.map((item, index) => (
          <li
            key={keyOf(item)}
            aria-setsize={items.length}
            aria-posinset={start + index + 1}
            className="absolute inset-x-0"
            style={{ height: rowHeight, top: (start + index) * rowHeight }}
          >
            {renderRow(item)}
          </li>
        ))}
      </ul>
    </div>
  );
}
