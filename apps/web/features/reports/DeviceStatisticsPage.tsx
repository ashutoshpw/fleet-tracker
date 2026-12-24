// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { SelectField } from '@/components/common/SelectField';
import type { Column } from '@/components/reports/ColumnSelect';
import { ReportFilter, type ReportQuery } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { ReportTable } from '@/components/reports/ReportTable';
import { StatisticsTypeSelect } from '@/components/reports/StatisticsTypeSelect';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { api } from '@/lib/api';
import { useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { DeviceStatistics } from '@/lib/types';
import { useUser } from '@/store';

type ColumnKey = 'deviceName' | 'messagesStored';

const columnsArray: readonly Column<ColumnKey>[] = [
  ['deviceName', 'sharedDevice'],
  ['messagesStored', 'statisticsMessagesStored'],
];
const columns: ColumnKey[] = ['deviceName', 'messagesStored'];

/** How much each device of one user has sent. The server allows 24 hours at most. */
export default function DeviceStatisticsPage() {
  const t = useTranslation();
  const titleOf = useColumnTitles(columnsArray);
  const { id: currentUserId } = useUser();
  const [userId, setUserId] = useState(currentUserId);
  const [items, setItems] = useState<DeviceStatistics[]>([]);
  const [loading, setLoading] = useState(false);

  const onShow = useCatchCallback(
    async ({ from, to }: ReportQuery) => {
      setLoading(true);
      setItems([]);
      try {
        const query = { from, to, userId };
        setItems(await api.json<DeviceStatistics[]>('statistics/devices', { query }));
      } finally {
        setLoading(false);
      }
    },
    [userId],
  );

  return (
    <ReportLayout
      title="statisticsTitle"
      filter={
        <ReportFilter deviceType="none" onShow={onShow} loading={loading}>
          <StatisticsTypeSelect />
          <SelectField
            label={t('settingsUsers')}
            endpoint="users"
            value={userId}
            onChange={(id) => setUserId(id || currentUserId)}
          />
        </ReportFilter>
      }
    >
      <ReportTable
        items={items}
        loading={loading}
        rowKey={(item) => item.deviceId}
        columns={columns}
        titleOf={titleOf}
        renderValue={(item, key) => item[key]}
      />
    </ReportLayout>
  );
}
