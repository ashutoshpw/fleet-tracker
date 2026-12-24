// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { AddressValue } from '@/components/common/values';
import { mapIconKey } from '@/components/map/core/map-images';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapMarkers } from '@/components/map/MapMarkers';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import { ReportFilter, type ExportFormat } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { MapToggle, ReportTable } from '@/components/reports/ReportTable';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { useReportExport } from '@/components/reports/useReportExport';
import { useReportSchedule } from '@/components/reports/useReportSchedule';
import { api } from '@/lib/api';
import { useCatch, useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useAttributeUnits, usePreference } from '@/lib/preferences';
import type { StopReportItem } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import {
  formatAddress,
  formatDistance,
  formatNumericHours,
  formatTime,
  formatVolume,
} from '@/lib/util/formatter';
import { toSheets } from '@/lib/util/report-sheets';
import { useDeviceNames, useDevicesStore } from '@/store';

type ColumnKey =
  'startTime' | 'startOdometer' | 'address' | 'endTime' | 'duration' | 'engineHours' | 'spentFuel';

const columnsArray: readonly Column<ColumnKey>[] = [
  ['startTime', 'reportStartTime'],
  ['startOdometer', 'positionOdometer'],
  ['address', 'positionAddress'],
  ['endTime', 'reportEndTime'],
  ['duration', 'reportDuration'],
  ['engineHours', 'reportEngineHours'],
  ['spentFuel', 'reportSpentFuel'],
];
const defaultColumns: ColumnKey[] = ['startTime', 'endTime', 'startOdometer', 'address'];

/** A stop as text, for the table and for exported files. */
const useStopFormatter = () => {
  const t = useTranslation();
  const { distanceUnit, volumeUnit } = useAttributeUnits();
  const coordinateFormat = usePreference('coordinateFormat');

  return (item: StopReportItem, key: ColumnKey): string => {
    switch (key) {
      case 'startTime':
      case 'endTime':
        return formatTime(item[key], 'minutes');
      case 'startOdometer':
        return formatDistance(item.startOdometer, distanceUnit, t);
      case 'duration':
        return formatNumericHours(item.duration, t);
      case 'engineHours':
        return item.engineHours > 0 ? formatNumericHours(item.engineHours, t) : '';
      case 'spentFuel':
        return item.spentFuel > 0 ? formatVolume(item.spentFuel, volumeUnit, t) : '';
      case 'address':
        return formatAddress(item, coordinateFormat);
    }
  };
};

function StopMap({ item }: { item: StopReportItem }) {
  const category = useDevicesStore((state) => state.items[item.deviceId]?.category);
  const { latitude, longitude } = item;
  return (
    <>
      <MapGeofence />
      <MapMarkers
        markers={[
          {
            latitude,
            longitude,
            image: `${mapIconKey(category)}-neutral`,
            title: formatTime(item.startTime, 'seconds'),
          },
        ]}
        showTitles
      />
      <MapCamera latitude={latitude} longitude={longitude} />
    </>
  );
}

export default function StopReportPage() {
  const t = useTranslation();
  const devices = useDeviceNames();
  const titleOf = useColumnTitles(columnsArray);
  const formatValue = useStopFormatter();
  const exportReport = useReportExport();
  const onSchedule = useReportSchedule('stops');

  const [columns, setColumns] = usePersistedState<ColumnKey[]>('stopColumns', defaultColumns);
  const [items, setItems] = useState<StopReportItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [selectedItem, setSelectedItem] = useState<StopReportItem | null>(null);

  const deviceName = (item: StopReportItem) => devices[item.deviceId]?.name ?? item.deviceName;

  const onShow = useCatchCallback(async ({ deviceIds, groupIds, from, to }) => {
    setLoading(true);
    setSelectedItem(null);
    try {
      const query = { from, to, deviceId: deviceIds, groupId: groupIds };
      setItems(await api.report<StopReportItem>('stops', query));
    } finally {
      setLoading(false);
    }
  }, []);

  const onExport = useCatch(async (options: { format: ExportFormat }) => {
    const sheets = toSheets({
      items,
      columns,
      titleOf,
      valueOf: formatValue,
      sheetOf: deviceName,
    });
    await exportReport(t('reportStops'), 'stops', sheets, options);
  });

  return (
    <ReportLayout
      title="reportStops"
      map={selectedItem && <StopMap item={selectedItem} />}
      filter={
        <ReportFilter
          deviceType="multiple"
          onShow={onShow}
          onExport={onExport}
          onSchedule={onSchedule}
          loading={loading}
          formats={['xlsx', 'pdf']}
        >
          <ColumnSelect columns={columns} setColumns={setColumns} columnsArray={columnsArray} />
        </ReportFilter>
      }
    >
      <ReportTable
        items={items}
        loading={loading}
        rowKey={(item) => item.positionId}
        renderDevice={deviceName}
        columns={columns}
        titleOf={titleOf}
        renderValue={(item, key) =>
          key === 'address' ? (
            <AddressValue
              latitude={item.latitude}
              longitude={item.longitude}
              originalAddress={item.address}
            />
          ) : (
            formatValue(item, key)
          )
        }
        selected={selectedItem}
        startAction={(item) => (
          <MapToggle
            selected={selectedItem === item}
            onChange={(selected) => setSelectedItem(selected ? item : null)}
          />
        )}
      />
    </ReportLayout>
  );
}
