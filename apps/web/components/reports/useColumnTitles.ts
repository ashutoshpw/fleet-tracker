// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useCallback } from 'react';
import { useTranslation } from '@/lib/i18n/provider';
import type { Column } from './ColumnSelect';

/** Returns a function that gives the title of a column. */
export const useColumnTitles = <K extends string>(columnsArray: readonly Column<K>[]) => {
  const t = useTranslation();
  return useCallback(
    (key: K): string => t(columnsArray.find(([column]) => column === key)?.[1] ?? key),
    [t, columnsArray],
  );
};
