// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import { ReportFilter, type ReportQuery } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { ReportTable } from '@/components/reports/ReportTable';
import { StatisticsTypeSelect } from '@/components/reports/StatisticsTypeSelect';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { api } from '@/lib/api';
import { useCatchCallback } from '@/lib/hooks';
import type { Statistics } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import { formatTime } from '@/lib/util/formatter';

type ColumnKey = Exclude<keyof Statistics, 'id' | 'attributes' | 'protocols'>;

const columnsArray: readonly Column<ColumnKey>[] = [
  ['captureTime', 'statisticsCaptureTime'],
  ['activeUsers', 'statisticsActiveUsers'],
  ['activeDevices', 'statisticsActiveDevices'],
  ['requests', 'statisticsRequests'],
  ['messagesReceived', 'statisticsMessagesReceived'],
  ['messagesStored', 'statisticsMessagesStored'],
  ['mailSent', 'notificatorMail'],
  ['smsSent', 'notificatorSms'],
  ['geocoderRequests', 'statisticsGeocoder'],
  ['geolocationRequests', 'statisticsGeolocation'],
];
const defaultColumns: ColumnKey[] = [
  'captureTime',
  'activeUsers',
  'activeDevices',
  'messagesStored',
];

export default function StatisticsPage() {
  const titleOf = useColumnTitles(columnsArray);
  const [columns, setColumns] = usePersistedState<ColumnKey[]>('statisticsColumns', defaultColumns);
  const [items, setItems] = useState<Statistics[]>([]);
  const [loading, setLoading] = useState(false);

  const onShow = useCatchCallback(async ({ from, to }: ReportQuery) => {
    setLoading(true);
    try {
      setItems(await api.json<Statistics[]>('statistics', { query: { from, to } }));
    } finally {
      setLoading(false);
    }
  }, []);

  return (
    <ReportLayout
      title="statisticsTitle"
      filter={
        <ReportFilter deviceType="none" onShow={onShow} loading={loading}>
          <StatisticsTypeSelect />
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
        renderValue={(item, key) =>
          key === 'captureTime' ? formatTime(item.captureTime, 'date') : item[key]
        }
      />
    </ReportLayout>
  );
}
