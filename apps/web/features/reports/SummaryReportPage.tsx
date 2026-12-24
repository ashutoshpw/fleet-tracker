// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { OptionField } from '@/components/common/fields';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import { ReportFilter, type ExportFormat } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { ReportTable } from '@/components/reports/ReportTable';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { useReportExport } from '@/components/reports/useReportExport';
import { useReportSchedule } from '@/components/reports/useReportSchedule';
import { api } from '@/lib/api';
import { useCatch, useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';
import { useAttributeUnits } from '@/lib/preferences';
import type { SummaryReportItem } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import {
  formatDistance,
  formatNumericHours,
  formatSpeed,
  formatTime,
  formatVolume,
} from '@/lib/util/formatter';
import { replaceParam } from '@/lib/util/report-params';
import { useDeviceNames } from '@/store';

type ColumnKey = Exclude<keyof SummaryReportItem, 'deviceId' | 'deviceName' | 'endTime'>;

const columnsArray: readonly Column<ColumnKey>[] = [
  ['startTime', 'reportStartDate'],
  ['distance', 'sharedDistance'],
  ['startOdometer', 'reportStartOdometer'],
  ['endOdometer', 'reportEndOdometer'],
  ['averageSpeed', 'reportAverageSpeed'],
  ['maxSpeed', 'reportMaximumSpeed'],
  ['engineHours', 'reportEngineHours'],
  ['startHours', 'reportStartEngineHours'],
  ['endHours', 'reportEndEngineHours'],
  ['spentFuel', 'reportSpentFuel'],
];
const defaultColumns: ColumnKey[] = ['startTime', 'distance', 'averageSpeed'];

const useSummaryFormatter = () => {
  const t = useTranslation();
  const { distanceUnit, speedUnit, volumeUnit } = useAttributeUnits();

  return (item: SummaryReportItem, key: ColumnKey): string => {
    switch (key) {
      case 'startTime':
        return formatTime(item.startTime, 'date');
      case 'startOdometer':
      case 'endOdometer':
      case 'distance':
        return formatDistance(item[key], distanceUnit, t);
      case 'averageSpeed':
      case 'maxSpeed':
        return item[key] > 0 ? formatSpeed(item[key], speedUnit, t) : '';
      case 'engineHours':
      case 'startHours':
      case 'endHours':
        return item[key] > 0 ? formatNumericHours(item[key], t) : '';
      case 'spentFuel':
        return item.spentFuel > 0 ? formatVolume(item.spentFuel, volumeUnit, t) : '';
    }
  };
};

export default function SummaryReportPage() {
  const t = useTranslation();
  const devices = useDeviceNames();
  const [params, setParams] = useQueryParams();
  const daily = params.get('daily') === 'true';
  const titleOf = useColumnTitles(columnsArray);
  const formatValue = useSummaryFormatter();
  const exportReport = useReportExport();
  const onSchedule = useReportSchedule('summary', { daily });

  const [columns, setColumns] = usePersistedState<ColumnKey[]>('summaryColumns', defaultColumns);
  const [items, setItems] = useState<SummaryReportItem[]>([]);
  const [loading, setLoading] = useState(false);

  const deviceName = (item: SummaryReportItem) => devices[item.deviceId]?.name ?? item.deviceName;

  const onShow = useCatchCallback(
    async ({ deviceIds, groupIds, from, to }) => {
      setLoading(true);
      try {
        const query = { from, to, daily, deviceId: deviceIds, groupId: groupIds };
        setItems(await api.report<SummaryReportItem>('summary', query));
      } finally {
        setLoading(false);
      }
    },
    [daily],
  );

  const onExport = useCatch(async (options: { format: ExportFormat }) => {
    // One table for all devices, because a device often has a single row.
    const rows = items.map((item) => ({
      [t('sharedDevice')]: deviceName(item),
      ...Object.fromEntries(columns.map((key) => [titleOf(key), formatValue(item, key)])),
    }));
    const title = t(daily ? 'reportDaily' : 'reportSummary');
    await exportReport(title, 'summary', new Map([[title, rows]]), {
      ...options,
      showDeviceHeader: false,
    });
  });

  return (
    <ReportLayout
      title="reportSummary"
      filter={
        <ReportFilter
          deviceType="multiple"
          onShow={onShow}
          onExport={onExport}
          onSchedule={onSchedule}
          loading={loading}
          formats={['xlsx', 'pdf']}
        >
          <OptionField
            label={t('sharedType')}
            value={daily ? 'true' : 'false'}
            onChange={(value) => setParams(replaceParam(params, 'daily', [value]))}
            options={[
              { value: 'false', label: t('reportSummary') },
              { value: 'true', label: t('reportDaily') },
            ]}
          />
          <ColumnSelect columns={columns} setColumns={setColumns} columnsArray={columnsArray} />
        </ReportFilter>
      }
    >
      <ReportTable
        items={items}
        loading={loading}
        rowKey={(item) => `${item.deviceId}_${item.startTime}`}
        renderDevice={deviceName}
        columns={columns}
        titleOf={titleOf}
        renderValue={formatValue}
      />
    </ReportLayout>
  );
}
