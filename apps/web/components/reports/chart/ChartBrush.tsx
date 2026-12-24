'use client';

import { useMemo, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { useTranslation } from '@/lib/i18n/provider';
import { linePath, paddedDomain, scaleLinear, type Range } from '@/lib/util/chart';
import { formatTime } from '@/lib/util/formatter';

interface Props {
  times: readonly number[];
  /** Drawn small in the background, to find the way. */
  values: readonly (number | null)[];
  /** All of the time. */
  domain: Range;
  /** The part of it that the chart shows. */
  shown: Range;
  onChange: (shown: Range) => void;
  /** Where the plot of the chart starts and how wide it is, in pixels. */
  left: number;
  width: number;
}

type Part = 'from' | 'to' | 'move';

const height = 40;
/** The shown part never gets narrower than this share of all. */
const smallest = 1 / 200;

const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(max, value));

/** Moves one end of the shown part or all of it by `delta`, and stops at the ends of the domain. */
export const changeShown = (
  part: Part,
  [from, to]: Range,
  delta: number,
  [min, max]: Range,
): Range => {
  const gap = (max - min) * smallest;
  switch (part) {
    case 'from':
      return [clamp(from + delta, min, to - gap), to];
    case 'to':
      return [from, clamp(to + delta, from + gap, max)];
    case 'move': {
      const moved = clamp(delta, min - from, max - to);
      return [from + moved, to + moved];
    }
  }
};

/** A small picture of all the time under a chart. Its handles choose the part that is shown. */
export function ChartBrush({ times, values, domain, shown, onChange, left, width }: Props) {
  const t = useTranslation();
  const [drag, setDrag] = useState<{ x: number; shown: Range } | null>(null);
  const x = scaleLinear(domain, [0, width]);

  const overview = useMemo(
    () =>
      linePath({
        times,
        values,
        shown: domain,
        x: scaleLinear(domain, [0, width]),
        y: scaleLinear(paddedDomain(values), [height - 4, 4]),
      }),
    [times, values, domain, width],
  );

  const dragging = (part: Part) => ({
    onPointerDown: (event: PointerEvent<HTMLDivElement>) => {
      event.currentTarget.setPointerCapture(event.pointerId);
      setDrag({ x: event.clientX, shown });
    },
    onPointerMove: (event: PointerEvent<HTMLDivElement>) => {
      if (drag) {
        const delta = ((event.clientX - drag.x) / width) * (domain[1] - domain[0]);
        onChange(changeShown(part, drag.shown, delta, domain));
      }
    },
    onPointerUp: () => setDrag(null),
    onPointerCancel: () => setDrag(null),
  });

  const onKeyDown = (part: Part) => (event: KeyboardEvent) => {
    const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1 };
    const step = steps[event.key];
    if (step) {
      event.preventDefault();
      onChange(changeShown(part, shown, (step * (domain[1] - domain[0])) / 50, domain));
    }
  };

  const start = x(shown[0]);
  const end = x(shown[1]);

  return (
    <div className="relative shrink-0 print:hidden" style={{ height, marginLeft: left, width }}>
      <svg width={width} height={height} className="block rounded-sm bg-muted" aria-hidden>
        <path d={overview} fill="none" strokeWidth={1} className="stroke-muted-foreground" />
        <rect width={Math.max(0, start)} height={height} className="fill-background/75" />
        <rect
          x={end}
          width={Math.max(0, width - end)}
          height={height}
          className="fill-background/75"
        />
      </svg>
      <div
        className="absolute inset-y-0 cursor-grab touch-none border-y border-primary/50 active:cursor-grabbing"
        style={{ left: start, width: Math.max(0, end - start) }}
        onDoubleClick={() => onChange(domain)}
        {...dragging('move')}
      />
      {(['from', 'to'] as const).map((part) => {
        const index = part === 'from' ? 0 : 1;
        return (
          // The line is thin, but the area that can be grabbed reaches out on the far side.
          <div
            key={part}
            role="slider"
            tabIndex={0}
            aria-label={t(part === 'from' ? 'reportFrom' : 'reportTo')}
            aria-valuemin={domain[0]}
            aria-valuemax={domain[1]}
            aria-valuenow={shown[index]}
            aria-valuetext={formatTime(shown[index], 'seconds')}
            className={`group absolute inset-y-0 flex w-8 cursor-ew-resize touch-none items-center outline-none ${
              part === 'from' ? 'justify-end' : 'justify-start'
            }`}
            style={{ left: part === 'from' ? start - 28 : end - 4 }}
            onKeyDown={onKeyDown(part)}
            {...dragging(part)}
          >
            <span className="h-6 w-2 rounded-sm bg-primary ring-ring/50 group-focus-visible:ring-[3px]" />
          </div>
        );
      })}
    </div>
  );
}
