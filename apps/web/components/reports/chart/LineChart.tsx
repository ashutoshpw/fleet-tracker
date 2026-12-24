'use client';

import { useMemo, useState, type KeyboardEvent, type MouseEvent } from 'react';
import { useTranslation } from '@/lib/i18n/provider';
import {
  linePath,
  nearestIndex,
  paddedDomain,
  scaleLinear,
  timeTicks,
  valueTicks,
  type Range,
} from '@/lib/util/chart';
import type { ChartPanel, ChartSeries } from '@/lib/util/chart-panels';
import { formatTime } from '@/lib/util/formatter';
import { ChartBrush } from './ChartBrush';
import { useElementSize } from './useElementSize';

const margin = { left: 56, right: 24, top: 8, bottom: 24 };
const headerHeight = 28;
const brushHeight = 40;
/** The least height of a panel with its header. More panels than fit make the page scroll. */
const minPanelHeight = 180;

const colors = [1, 2, 3, 4, 5].map((number) => `var(--chart-${number})`);
/** How the lines of a panel look. Past the fifth, the colours come again with dashes. */
const lineStyle = (index: number) => ({
  stroke: colors[index % colors.length],
  strokeDasharray: index < colors.length ? undefined : '6 4',
});

const formatValue = (value: number, unit: string): string =>
  `${Number(value.toFixed(2))}${unit && (unit === '%' ? unit : ` ${unit}`)}`;

function LineKey({ index }: { index: number }) {
  return (
    <svg width={14} height={8} className="shrink-0" aria-hidden>
      <line x1={0} x2={14} y1={4} y2={4} strokeWidth={2} {...lineStyle(index)} />
    </svg>
  );
}

function PanelHeader({ panel: { series, unit } }: { panel: ChartPanel }) {
  return (
    <div
      className="flex items-center gap-4 overflow-hidden px-4 text-xs font-medium whitespace-nowrap"
      style={{ height: headerHeight }}
    >
      {series.map(({ key, name }, index) => (
        <span key={key} className="flex min-w-0 items-center gap-1.5">
          {series.length > 1 && <LineKey index={index} />}
          <span className="truncate" dir="auto">
            {name}
          </span>
        </span>
      ))}
      {unit && <span className="shrink-0 font-normal text-muted-foreground">{unit}</span>}
    </div>
  );
}

interface PlotProps {
  times: readonly number[];
  series: readonly ChartSeries[];
  shown: Range;
  width: number;
  height: number;
  hovered: number | null;
  selected: number | null;
}

/** The lines of one panel with their axes. */
function Plot({ times, series, shown, width, height, hovered, selected }: PlotProps) {
  const right = width - margin.right;
  const bottom = height - margin.bottom;
  const [shownFrom, shownTo] = shown;

  // Moving the pointer draws the panel again and again, but it leaves the lines alone.
  const { x, y, paths, rows, columns } = useMemo(() => {
    const time: Range = [shownFrom, shownTo];
    const domain = paddedDomain(series.flatMap(({ values }) => values));
    const scaleX = scaleLinear(time, [margin.left, right]);
    const scaleY = scaleLinear(domain, [bottom, margin.top]);
    return {
      x: scaleX,
      y: scaleY,
      rows: valueTicks(domain, Math.max(2, Math.floor((bottom - margin.top) / 24))),
      columns: timeTicks(time, Math.max(2, Math.floor((right - margin.left) / 110))),
      paths: series.map(({ values }) =>
        linePath({ times, values, shown: time, x: scaleX, y: scaleY }),
      ),
    };
  }, [times, series, shownFrom, shownTo, right, bottom]);

  // Over more than a day, midnight is marked with the date.
  const longRange = shownTo - shownFrom > 24 * 3600 * 1000;
  const isMidnight = (time: number) => new Date(time).setHours(0, 0, 0, 0) === time;

  const marker = (index: number | null, className: string) => {
    const time = index === null ? undefined : times[index];
    if (index === null || time === undefined || time < shownFrom || time > shownTo) {
      return null;
    }
    return (
      <>
        <line
          x1={x(time)}
          x2={x(time)}
          y1={margin.top}
          y2={bottom}
          className={`stroke-foreground ${className}`}
        />
        {series.map(({ key, values }, line) => {
          const value = values[index];
          return value === null || value === undefined ? null : (
            <circle
              key={key}
              cx={x(time)}
              cy={y(value)}
              r={4}
              strokeWidth={2}
              className="stroke-background"
              fill={lineStyle(line).stroke}
            />
          );
        })}
      </>
    );
  };

  return (
    <svg width={width} height={height} className="block" aria-hidden>
      {rows.map((value) => (
        <g key={value}>
          <line x1={margin.left} x2={right} y1={y(value)} y2={y(value)} className="stroke-border" />
          <text
            x={margin.left - 8}
            y={y(value)}
            dy="0.32em"
            textAnchor="end"
            className="fill-muted-foreground text-[11px] tabular-nums"
          >
            {value}
          </text>
        </g>
      ))}
      <line x1={margin.left} x2={right} y1={bottom} y2={bottom} className="stroke-input" />
      {columns.map((time) => (
        <text
          key={time}
          x={x(time)}
          y={bottom + 16}
          textAnchor="middle"
          className="fill-muted-foreground text-[11px] tabular-nums"
        >
          {formatTime(time, longRange && isMidnight(time) ? 'date' : 'time')}
        </text>
      ))}
      {/* A nested svg cuts off what is outside of it. */}
      <svg x={margin.left} width={Math.max(0, right - margin.left)} height={height}>
        <g transform={`translate(${-margin.left} 0)`} fill="none" strokeLinejoin="round">
          {paths.map((path, index) => (
            <path key={series[index]?.key} d={path} strokeWidth={2} {...lineStyle(index)} />
          ))}
        </g>
      </svg>
      {marker(selected, '[stroke-dasharray:3_3]')}
      {marker(hovered, 'opacity-50')}
    </svg>
  );
}

function ChartTooltip({
  panels,
  index,
  time,
  left,
  width,
}: {
  panels: readonly ChartPanel[];
  index: number;
  time: number;
  left: number;
  width: number;
}) {
  const flipped = left > width / 2;
  return (
    <div
      className="pointer-events-none absolute z-10 max-w-64 rounded-md border bg-popover px-3 py-2 text-xs text-popover-foreground shadow-md"
      style={{
        top: headerHeight + margin.top,
        ...(flipped ? { right: width - left + 12 } : { left: left + 12 }),
      }}
    >
      <div className="mb-1 text-muted-foreground">{formatTime(time, 'seconds')}</div>
      {panels.flatMap(({ unit, series }) =>
        series.map(({ key, name, values }, line) => {
          const value = values[index];
          return (
            <div key={key} className="flex items-center gap-2">
              {series.length > 1 && <LineKey index={line} />}
              <span className="font-medium tabular-nums">
                {value === null || value === undefined ? '–' : formatValue(value, unit)}
              </span>
              <span className="min-w-0 truncate text-muted-foreground" dir="auto">
                {name}
              </span>
            </div>
          );
        }),
      )}
    </div>
  );
}

interface Props {
  label: string;
  /** Milliseconds, one for each value of a series. */
  times: readonly number[];
  panels: readonly ChartPanel[];
  /** The index of the value that is marked. */
  selected: number | null;
  onSelect: (index: number) => void;
}

/**
 * Lines over time, with a panel for each unit. The panels share the time, the pointer and the
 * brush at the bottom that zooms in. A click, or Enter, selects the closest time.
 */
export function LineChart({ label, times, panels, selected, onSelect }: Props) {
  const t = useTranslation();
  const [containerRef, size] = useElementSize();
  const [hovered, setHovered] = useState<number | null>(null);
  const [zoomed, setZoomed] = useState<Range | null>(null);

  const domain = useMemo((): Range => {
    const from = times.reduce((min, time) => Math.min(min, time), Infinity);
    const to = times.reduce((max, time) => Math.max(max, time), -Infinity);
    return to > from ? [from, to] : [from - 30_000, from + 30_000];
  }, [times]);
  const shown = zoomed ?? domain;

  const width = Math.max(size?.width || 640, margin.left + margin.right + 40);
  const available = (size?.height || 400) - brushHeight - 16;
  const panelHeight = Math.max(minPanelHeight, Math.floor(available / Math.max(1, panels.length)));
  const right = width - margin.right;

  const indexAt = (event: MouseEvent<HTMLElement>): number => {
    const { left } = event.currentTarget.getBoundingClientRect();
    const time = scaleLinear([margin.left, right], shown)(event.clientX - left);
    return nearestIndex(times, Math.max(shown[0], Math.min(shown[1], time)));
  };

  const current = hovered ?? selected;
  const onKeyDown = (event: KeyboardEvent) => {
    const last = times.length - 1;
    const targets: Record<string, number> = {
      ArrowLeft: Math.max(0, (current ?? 1) - 1),
      ArrowRight: Math.min(last, (current ?? -1) + 1),
      Home: 0,
      End: last,
    };
    const target = targets[event.key];
    if (target !== undefined) {
      event.preventDefault();
      setHovered(target);
    } else if (event.key === 'Enter' && current !== null) {
      event.preventDefault();
      onSelect(current);
    }
  };

  const hoveredTime = hovered === null ? undefined : times[hovered];
  const describe = (index: number) =>
    [
      formatTime(times[index], 'seconds'),
      ...panels.flatMap(({ unit, series }) =>
        series.map(({ name, values }) => {
          const value = values[index];
          return `${name} ${value === null || value === undefined ? '–' : formatValue(value, unit)}`;
        }),
      ),
    ].join(', ');

  return (
    // Time runs from left to right in every language.
    <div ref={containerRef} dir="ltr" className="min-h-64 w-full flex-1 py-2">
      <div
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={times.length - 1}
        aria-valuenow={current ?? 0}
        aria-valuetext={current === null ? t('sharedNoData') : describe(current)}
        className="relative touch-pan-y outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:ring-inset"
        onPointerMove={(event) => setHovered(indexAt(event))}
        onPointerLeave={() => setHovered(null)}
        onBlur={() => setHovered(null)}
        onClick={(event) => onSelect(indexAt(event))}
        onKeyDown={onKeyDown}
      >
        {panels.map((panel) => (
          <section key={panel.key}>
            <PanelHeader panel={panel} />
            <Plot
              times={times}
              series={panel.series}
              shown={shown}
              width={width}
              height={panelHeight - headerHeight}
              hovered={hovered}
              selected={selected}
            />
          </section>
        ))}
        {hovered !== null && hoveredTime !== undefined && (
          <ChartTooltip
            panels={panels}
            index={hovered}
            time={hoveredTime}
            left={scaleLinear(shown, [margin.left, right])(hoveredTime)}
            width={width}
          />
        )}
      </div>
      <ChartBrush
        times={times}
        values={panels[0]?.series[0]?.values ?? []}
        domain={domain}
        shown={shown}
        onChange={setZoomed}
        left={margin.left}
        width={right - margin.left}
      />
    </div>
  );
}
