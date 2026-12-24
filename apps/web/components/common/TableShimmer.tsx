import type { Ref } from 'react';
import { Skeleton } from '@/components/ui/skeleton';
import { TableCell, TableRow } from '@/components/ui/table';

interface Props {
  columns: number;
  /** Leaves the first or last column empty, where the row buttons go. */
  startAction?: boolean;
  endAction?: boolean;
  /** Given to the first row, for `useScrollToLoad`. */
  ref?: Ref<HTMLTableRowElement>;
}

/** Three rows in place of data that is still loading. */
export function TableShimmer({ columns, startAction, endAction, ref }: Props) {
  return Array.from({ length: 3 }, (_, row) => (
    <TableRow key={row} ref={row === 0 ? ref : undefined} className="hover:bg-transparent">
      {Array.from({ length: columns }, (_, column) => {
        const action = (startAction && column === 0) || (endAction && column === columns - 1);
        return (
          <TableCell key={column}>
            {!action && <Skeleton className="h-4 w-full max-w-40" />}
          </TableCell>
        );
      })}
    </TableRow>
  ));
}
