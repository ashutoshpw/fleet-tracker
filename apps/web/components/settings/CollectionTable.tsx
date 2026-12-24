'use client';

import type { ReactNode, Ref } from 'react';
import { TableShimmer } from '@/components/common/TableShimmer';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { useTranslation } from '@/lib/i18n/provider';
import { cn } from '@/lib/utils';

export interface Column<T> {
  title: string;
  cell: (item: T) => ReactNode;
  /** Text is cut off at a fixed width unless this says otherwise. */
  className?: string;
}

interface Props<T> {
  items: readonly T[];
  columns: readonly Column<T>[];
  /** Usually `CollectionActions`. The column is left out without it. */
  actions?: (item: T) => ReactNode;
  /** Shows placeholder rows at the end, while there is more to load. */
  hasMore: boolean;
  /** From `useCollection`. Loads the next page when it comes into view. */
  sentinelRef?: Ref<HTMLTableRowElement>;
}

/** The table of a list page. It scrolls sideways when it is too wide. */
export function CollectionTable<T extends { id: number }>({
  items,
  columns,
  actions,
  hasMore,
  sentinelRef,
}: Props<T>) {
  const t = useTranslation();
  const width = columns.length + (actions ? 1 : 0);

  return (
    <Table>
      <TableHeader>
        <TableRow>
          {columns.map(({ title }, index) => (
            <TableHead key={index}>{title}</TableHead>
          ))}
          {actions && <TableHead className="w-px" />}
        </TableRow>
      </TableHeader>
      <TableBody>
        {items.map((item) => (
          <TableRow key={item.id}>
            {columns.map(({ cell, className }, index) => {
              const content = cell(item);
              return (
                <TableCell
                  key={index}
                  title={typeof content === 'string' ? content : undefined}
                  className={cn('max-w-72 truncate', className)}
                >
                  {content}
                </TableCell>
              );
            })}
            {actions && (
              // Stays in view on phones, where the other columns scroll underneath.
              <TableCell className="max-sm:sticky max-sm:end-0 max-sm:bg-background">
                {actions(item)}
              </TableCell>
            )}
          </TableRow>
        ))}
        {hasMore && <TableShimmer ref={sentinelRef} columns={width} endAction={Boolean(actions)} />}
        {!hasMore && !items.length && (
          <TableRow className="hover:bg-transparent">
            <TableCell colSpan={width} className="h-24 text-center text-muted-foreground">
              {t('sharedNoData')}
            </TableCell>
          </TableRow>
        )}
      </TableBody>
    </Table>
  );
}
