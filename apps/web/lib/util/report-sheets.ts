// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import type { SheetRow, Sheets, SheetValue } from './export-excel';

interface Options<T, K extends string> {
  items: readonly T[];
  columns: readonly K[];
  titleOf: (key: K) => string;
  valueOf: (item: T, key: K) => SheetValue;
  /** The sheet an item belongs to, usually the name of its device. */
  sheetOf: (item: T) => string;
}

/** Turns the rows of a report into sheets for `useReportExport`. */
export const toSheets = <T, K extends string>({
  items,
  columns,
  titleOf,
  valueOf,
  sheetOf,
}: Options<T, K>): Sheets => {
  const sheets = new Map<string, SheetRow[]>();
  items.forEach((item) => {
    const rows = sheets.get(sheetOf(item)) ?? [];
    rows.push(Object.fromEntries(columns.map((key) => [titleOf(key), valueOf(item, key)])));
    sheets.set(sheetOf(item), rows);
  });
  return sheets;
};
