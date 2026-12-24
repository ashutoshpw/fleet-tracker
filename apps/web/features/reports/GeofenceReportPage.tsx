// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useMemo, useState } from 'react';
import { SelectField } from '@/components/common/SelectField';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import { ReportFilter, type ExportFormat } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { ReportTable } from '@/components/reports/ReportTable';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { useReportExport } from '@/components/reports/useReportExport';
import { api } from '@/lib/api';
import { useCatch, useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';
import type { GeofenceReportItem } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import { formatNumericHours, formatTime } from '@/lib/util/formatter';
import { replaceParam } from '@/lib/util/report-params';
import { toSheets } from '@/lib/util/report-sheets';
import { useDeviceNames, useGeofencesStore } from '@/store';

type ColumnKey = 'geofenceId' | 'startTime' | 'endTime' | 'duration';

const columnsArray: readonly Column<ColumnKey>[] = [
  ['geofenceId', 'sharedGeofence'],
  ['startTime', 'reportStartTime'],
  ['endTime', 'reportEndTime'],
  ['duration', 'reportDuration'],
];
const defaultColumns: ColumnKey[] = ['geofenceId', 'startTime', 'endTime'];

export default function GeofenceReportPage() {
  const t = useTranslation();
  const devices = useDeviceNames();
  const geofences = useGeofencesStore((state) => state.items);
  const [params, setParams] = useQueryParams();
  const geofenceIds = useMemo(() => params.getAll('geofenceId').map(Number), [params]);
  const titleOf = useColumnTitles(columnsArray);
  const exportReport = useReportExport();

  const [columns, setColumns] = usePersistedState<ColumnKey[]>('geofenceColumns', defaultColumns);
  const [items, setItems] = useState<GeofenceReportItem[]>([]);
  const [loading, setLoading] = useState(false);

  const deviceName = (item: GeofenceReportItem) =>
    devices[item.deviceId]?.name ?? item.deviceName ?? String(item.deviceId);

  const formatValue = (item: GeofenceReportItem, key: ColumnKey): string => {
    switch (key) {
      case 'geofenceId':
        return geofences[item.geofenceId]?.name || String(item.geofenceId);
      case 'startTime':
      case 'endTime':
        return formatTime(item[key], 'minutes');
      case 'duration':
        return formatNumericHours(Date.parse(item.endTime) - Date.parse(item.startTime), t);
    }
  };

  const onShow = useCatchCallback(
    async ({ deviceIds, groupIds, from, to }) => {
      setLoading(true);
      try {
        const query = {
          from,
          to,
          deviceId: deviceIds,
          groupId: groupIds,
          geofenceId: geofenceIds,
        };
        setItems(await api.report<GeofenceReportItem>('geofences', query));
      } finally {
        setLoading(false);
      }
    },
    [geofenceIds],
  );

  const onExport = useCatch(async (options: { format: ExportFormat }) => {
    const sheets = toSheets({
      items,
      columns,
      titleOf,
      valueOf: formatValue,
      sheetOf: deviceName,
    });
    await exportReport(t('sharedGeofences'), 'geofences', sheets, options);
  });

  return (
    <ReportLayout
      title="sharedGeofences"
      filter={
        <ReportFilter
          deviceType="multiple"
          onShow={onShow}
          onExport={onExport}
          loading={loading}
          formats={['xlsx', 'pdf']}
        >
          <SelectField
            label={t('sharedGeofences')}
            endpoint="geofences"
            value={geofenceIds}
            onChange={(ids) => setParams(replaceParam(params, 'geofenceId', ids))}
            multiple
            singleLine
          />
          <ColumnSelect columns={columns} setColumns={setColumns} columnsArray={columnsArray} />
        </ReportFilter>
      }
    >
      <ReportTable
        items={items}
        loading={loading}
        rowKey={(item) => `${item.deviceId}_${item.geofenceId}_${item.startTime}_${item.endTime}`}
        renderDevice={deviceName}
        columns={columns}
        titleOf={titleOf}
        renderValue={formatValue}
      />
    </ReportLayout>
  );
}
