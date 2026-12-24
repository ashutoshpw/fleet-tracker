// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import { ReportFilter, type ReportQuery } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { ReportTable } from '@/components/reports/ReportTable';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { api } from '@/lib/api';
import { useAsyncTask, useCatchCallback } from '@/lib/hooks';
import type { AuditAction } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import { formatTime } from '@/lib/util/formatter';

type ColumnKey = 'actionTime' | 'address' | 'userId' | 'actionType' | 'objectType' | 'objectId';

const columnsArray: readonly Column<ColumnKey>[] = [
  ['actionTime', 'positionServerTime'],
  ['address', 'positionAddress'],
  ['userId', 'settingsUser'],
  ['actionType', 'sharedActionType'],
  // The key is misspelt in Traccar's language files.
  ['objectType', 'sharedQbjectType'],
  ['objectId', 'deviceIdentifier'],
];
const defaultColumns: ColumnKey[] = ['actionTime', 'userId', 'actionType', 'objectType'];

export default function AuditPage() {
  const titleOf = useColumnTitles(columnsArray);
  const [columns, setColumns] = usePersistedState<ColumnKey[]>('auditColumns', defaultColumns);
  const [items, setItems] = useState<AuditAction[]>([]);
  const [users, setUsers] = useState<ReadonlyMap<number, string>>(new Map());
  const [loading, setLoading] = useState(false);

  useAsyncTask(async ({ signal }) => {
    const list = await api.list('users', undefined, signal);
    setUsers(new Map(list.map((user) => [user.id, user.name])));
  }, []);

  const onShow = useCatchCallback(async ({ from, to }: ReportQuery) => {
    setLoading(true);
    try {
      setItems(await api.json<AuditAction[]>('audit', { query: { from, to } }));
    } finally {
      setLoading(false);
    }
  }, []);

  const formatValue = (item: AuditAction, key: ColumnKey) => {
    switch (key) {
      case 'actionTime':
        return formatTime(item.actionTime, 'minutes');
      case 'userId':
        // A user who has been removed is still known by the address in the record.
        return users.get(item.userId) || item.userEmail || item.userId;
      default:
        return item[key];
    }
  };

  return (
    <ReportLayout
      title="reportAudit"
      filter={
        <ReportFilter deviceType="none" onShow={onShow} loading={loading}>
          <ColumnSelect columns={columns} setColumns={setColumns} columnsArray={columnsArray} />
        </ReportFilter>
      }
    >
      <ReportTable
        items={items}
        loading={loading}
        rowKey={(item) => item.id}
        columns={columns}
        titleOf={titleOf}
        renderValue={formatValue}
      />
    </ReportLayout>
  );
}
