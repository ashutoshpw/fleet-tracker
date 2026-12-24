// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useRef, useState, type Key, type ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { LocateFixedIcon, LocateIcon } from 'lucide-react';
import { IconButton } from '@/components/common/IconButton';
import { TableShimmer } from '@/components/common/TableShimmer';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { useScrollToLoad } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';

const rowsPerStep = 200;

/** The first rows, and more of them as the user scrolls down. Everything when it is printed. */
const useGrowingRows = <T,>(items: readonly T[], selected: T | null | undefined) => {
  const [grown, setGrown] = useState({ items, count: rowsPerStep });
  const selectedIndex = selected ? items.indexOf(selected) : -1;
  // A new report starts from the top again, and a row that was picked on the map has to be there.
  const count = Math.max(
    grown.items === items ? grown.count : rowsPerStep,
    selectedIndex < 0 ? 0 : selectedIndex + 1,
  );
  const hasMore = count < items.length;
  const sentinelRef = useScrollToLoad(async () => setGrown({ items, count: count + rowsPerStep }));

  useEffect(() => {
    if (!hasMore) {
      return undefined;
    }
    // The browser takes its picture of the page right after this event.
    const showAll = () => flushSync(() => setGrown({ items, count: items.length }));
    window.addEventListener('beforeprint', showAll);
    return () => window.removeEventListener('beforeprint', showAll);
  }, [items, hasMore]);

  return { rows: items.slice(0, count), hasMore, sentinelRef };
};

interface Props<T, K extends string> {
  items: readonly T[];
  loading: boolean;
  rowKey: (item: T) => Key;
  /** Goes before the other columns. Leave it out when the report is not about devices. */
  renderDevice?: (item: T) => ReactNode;
  columns: readonly K[];
  titleOf: (key: K) => string;
  renderValue: (item: T, key: K) => ReactNode;
  /** The row that is shown on the map. It is scrolled into view. */
  selected?: T | null;
  /** Buttons in front of a row, such as `MapToggle`. */
  startAction?: (item: T) => ReactNode;
  /** Buttons at the end of a row. */
  endAction?: (item: T) => ReactNode;
}

/** The rows of a report, with a column for each key that the user has chosen. */
export function ReportTable<T, K extends string>({
  items,
  loading,
  rowKey,
  renderDevice,
  columns,
  titleOf,
  renderValue,
  selected,
  startAction,
  endAction,
}: Props<T, K>) {
  const t = useTranslation();
  const [params] = useQueryParams();
  const { rows, hasMore, sentinelRef } = useGrowingRows(items, selected);
  const selectedRef = useRef<HTMLTableRowElement>(null);

  useEffect(() => {
    if (selected) {
      selectedRef.current?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    }
  }, [selected]);

  const columnCount =
    columns.length + Number(!!startAction) + Number(!!renderDevice) + Number(!!endAction);

  return (
    <Table>
      <TableHeader>
        <TableRow>
          {startAction && <TableHead className="w-px print:hidden" />}
          {renderDevice && <TableHead>{t('sharedDevice')}</TableHead>}
          {columns.map((key) => (
            <TableHead key={key}>{titleOf(key)}</TableHead>
          ))}
          {endAction && <TableHead className="w-px print:hidden" />}
        </TableRow>
      </TableHeader>
      <TableBody>
        {!loading &&
          rows.map((item) => (
            <TableRow
              key={rowKey(item)}
              ref={selected === item ? selectedRef : undefined}
              data-state={selected === item ? 'selected' : undefined}
              // Leaves a few rows of context around a row that is scrolled to.
              className="scroll-my-24"
            >
              {startAction && (
                <TableCell className="print:hidden">
                  <div className="flex">{startAction(item)}</div>
                </TableCell>
              )}
              {renderDevice && <TableCell>{renderDevice(item)}</TableCell>}
              {columns.map((key) => (
                <TableCell key={key} className="tabular-nums">
                  {renderValue(item, key)}
                </TableCell>
              ))}
              {endAction && <TableCell className="print:hidden">{endAction(item)}</TableCell>}
            </TableRow>
          ))}
        {(loading || hasMore) && (
          <TableShimmer
            ref={loading ? undefined : sentinelRef}
            columns={columnCount}
            startAction={!!startAction}
            endAction={!!endAction}
          />
        )}
        {!loading && !items.length && (
          <TableRow className="hover:bg-transparent">
            <TableCell
              colSpan={Math.max(columnCount, 1)}
              className="h-24 text-center text-muted-foreground"
            >
              {t(params.has('from') ? 'sharedNoData' : 'fleetReportHint')}
            </TableCell>
          </TableRow>
        )}
      </TableBody>
    </Table>
  );
}

/** The button of a row that shows it on the map, or takes it off again. */
export function MapToggle({
  selected,
  onChange,
}: {
  selected: boolean;
  onChange: (selected: boolean) => void;
}) {
  const t = useTranslation();
  return (
    <IconButton
      label={t(selected ? 'fleetHideMap' : 'fleetShowOnMap')}
      className={selected ? 'text-primary' : 'text-muted-foreground'}
      onClick={() => onChange(!selected)}
    >
      {selected ? <LocateFixedIcon /> : <LocateIcon />}
    </IconButton>
  );
}
