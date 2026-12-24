// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { SelectField } from '@/components/common/SelectField';
import { useTranslation } from '@/lib/i18n/provider';

/** The key of a column and its title. */
export type Column<K extends string = string> = readonly [key: K, title: string];

interface Props<K extends string> {
  columns: readonly K[];
  setColumns: (columns: K[]) => void;
  columnsArray: readonly Column<K>[];
  /** Set when the titles are texts and not translation keys. */
  rawValues?: boolean;
  disabled?: boolean;
}

export function ColumnSelect<K extends string>({
  columns,
  setColumns,
  columnsArray,
  rawValues,
  disabled,
}: Props<K>) {
  const t = useTranslation();
  return (
    <SelectField<Column<K>, K>
      label={t('sharedColumns')}
      data={columnsArray}
      keyGetter={([key]) => key}
      titleGetter={([, title]) => (rawValues ? title : t(title))}
      value={columns}
      onChange={setColumns}
      multiple
      singleLine
      disabled={disabled}
    />
  );
}
