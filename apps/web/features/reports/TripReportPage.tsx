// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState, type ReactNode } from 'react';
import { HistoryIcon, LocateFixedIcon, LocateIcon } from 'lucide-react';
import { CheckboxField } from '@/components/common/fields';
import { IconButton } from '@/components/common/IconButton';
import { SelectField } from '@/components/common/SelectField';
import { TableShimmer } from '@/components/common/TableShimmer';
import { AddressValue } from '@/components/common/values';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapMarkers } from '@/components/map/MapMarkers';
import { MapRoutePath } from '@/components/map/MapRoutePath';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import {
  ReportFilter,
  type ExportFormat,
  type ReportSchedule,
} from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { useReportExport } from '@/components/reports/useReportExport';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { api, buildQuery } from '@/lib/api';
import { useAsyncTask, useCatch, useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { TranslationKey } from '@/lib/i18n/types';
import { useNavigate } from '@/lib/navigation';
import { useRestriction } from '@/lib/permissions';
import { useAttributeUnits, usePreference } from '@/lib/preferences';
import type { Position, TripReportItem } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import type { Sheets } from '@/lib/util/export-excel';
import {
  formatAddress,
  formatDistance,
  formatNumericHours,
  formatSpeed,
  formatTime,
  formatVolume,
} from '@/lib/util/formatter';
import { scheduleReport } from '@/lib/util/schedule-report';
import { useDeviceNames } from '@/store';

type ColumnKey = Exclude<
  keyof TripReportItem,
  | 'deviceId'
  | 'deviceName'
  | 'driverUniqueId'
  | 'startPositionId'
  | 'endPositionId'
  | 'startLat'
  | 'startLon'
  | 'endLat'
  | 'endLon'
>;

const columnsArray = [
  ['startTime', 'reportStartTime'],
  ['startOdometer', 'reportStartOdometer'],
  ['startAddress', 'reportStartAddress'],
  ['endTime', 'reportEndTime'],
  ['endOdometer', 'reportEndOdometer'],
  ['endAddress', 'reportEndAddress'],
  ['distance', 'sharedDistance'],
  ['averageSpeed', 'reportAverageSpeed'],
  ['maxSpeed', 'reportMaximumSpeed'],
  ['duration', 'reportDuration'],
  ['spentFuel', 'reportSpentFuel'],
  ['driverName', 'sharedDriver'],
  ['business', 'sharedType'],
] as const satisfies readonly Column<ColumnKey>[];

const columnTitles = new Map<ColumnKey, TranslationKey>(columnsArray);
const defaultColumns: ColumnKey[] = ['startTime', 'endTime', 'distance', 'averageSpeed'];

const startPlace = (item: TripReportItem) => ({
  address: item.startAddress,
  latitude: item.startLat,
  longitude: item.startLon,
});
const endPlace = (item: TripReportItem) => ({
  address: item.endAddress,
  latitude: item.endLat,
  longitude: item.endLon,
});

/** A trip as text, for the table and for exported files. */
const useTripFormatter = () => {
  const t = useTranslation();
  const { distanceUnit, speedUnit, volumeUnit } = useAttributeUnits();
  const coordinateFormat = usePreference('coordinateFormat');

  return (item: TripReportItem, key: ColumnKey): string => {
    switch (key) {
      case 'business':
        return t(item.business ? 'positionBusiness' : 'reportPrivate');
      case 'startTime':
      case 'endTime':
        return formatTime(item[key], 'minutes');
      case 'startOdometer':
      case 'endOdometer':
      case 'distance':
        return formatDistance(item[key], distanceUnit, t);
      case 'averageSpeed':
      case 'maxSpeed':
        return item[key] > 0 ? formatSpeed(item[key], speedUnit, t) : '';
      case 'duration':
        return formatNumericHours(item.duration, t);
      case 'spentFuel':
        return item.spentFuel > 0 ? formatVolume(item.spentFuel, volumeUnit, t) : '';
      case 'startAddress':
        return formatAddress(startPlace(item), coordinateFormat);
      case 'endAddress':
        return formatAddress(endPlace(item), coordinateFormat);
      case 'driverName':
        return item.driverName ?? '';
    }
  };
};

/** The route of one trip on the map. */
function TripMap({ item }: { item: TripReportItem }) {
  const [route, setRoute] = useState<Position[] | null>(null);

  useAsyncTask(
    async ({ signal }) => {
      const { deviceId, startTime: from, endTime: to } = item;
      setRoute(await api.report<Position>('route', { deviceId, from, to }, signal));
    },
    [item],
  );

  return (
    <>
      <MapGeofence />
      {route && (
        <>
          <MapRoutePath positions={route} />
          <MapMarkers
            markers={[
              { ...startPlace(item), image: 'start-success' },
              { ...endPlace(item), image: 'finish-error' },
            ]}
          />
          <MapCamera positions={route} />
        </>
      )}
    </>
  );
}

export default function TripReportPage() {
  const t = useTranslation();
  const navigate = useNavigate();
  const readonly = useRestriction('readonly');
  const devices = useDeviceNames();
  const formatValue = useTripFormatter();
  const exportReport = useReportExport();

  const [columns, setColumns] = usePersistedState<ColumnKey[]>('tripColumns', defaultColumns);
  const [tripType, setTripType] = useState<'business' | 'private' | null>(null);
  const [items, setItems] = useState<TripReportItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [selectedItem, setSelectedItem] = useState<TripReportItem | null>(null);

  const filteredItems = items.filter(
    (item) => !tripType || item.business === (tripType === 'business'),
  );
  const deviceName = (item: TripReportItem) => devices[item.deviceId]?.name ?? item.deviceName;

  const onShow = useCatchCallback(async ({ deviceIds, groupIds, from, to }) => {
    setLoading(true);
    setSelectedItem(null);
    try {
      const query = { from, to, deviceId: deviceIds, groupId: groupIds };
      setItems(await api.report<TripReportItem>('trips', query));
    } finally {
      setLoading(false);
    }
  }, []);

  const onExport = useCatch(async (options: { format: ExportFormat }) => {
    const sheets: Sheets = new Map();
    filteredItems.forEach((item) => {
      const row = Object.fromEntries(
        columns.map((key) => [t(columnTitles.get(key) ?? key), formatValue(item, key)]),
      );
      sheets.set(deviceName(item), [...(sheets.get(deviceName(item)) ?? []), row]);
    });
    await exportReport(t('reportTrips'), 'trips', sheets, options);
  });

  const onSchedule = useCatch(
    async (deviceIds: number[], groupIds: number[], report: ReportSchedule) => {
      await scheduleReport(deviceIds, groupIds, { ...report, type: 'trips' });
      navigate('/reports/scheduled');
    },
  );

  const onBusinessChange = useCatch(async (item: TripReportItem, business: boolean) => {
    await api.send(`positions/${item.startPositionId}/business`, {
      method: 'PUT',
      query: { business },
    });
    setItems((previous) => previous.map((it) => (it === item ? { ...it, business } : it)));
    setSelectedItem(null);
  });

  const openReplay = ({ startTime: from, endTime: to, deviceId }: TripReportItem) =>
    navigate(`/replay?${buildQuery({ from, to, deviceId })}`);

  const renderValue = (item: TripReportItem, key: ColumnKey): ReactNode => {
    switch (key) {
      case 'startAddress':
      case 'endAddress': {
        const { address, ...place } = key === 'startAddress' ? startPlace(item) : endPlace(item);
        return <AddressValue {...place} originalAddress={address} />;
      }
      case 'business':
        return readonly ? (
          formatValue(item, key)
        ) : (
          <CheckboxField
            label={t('positionBusiness')}
            checked={item.business}
            onChange={(business) => onBusinessChange(item, business)}
          />
        );
      default:
        return formatValue(item, key);
    }
  };

  return (
    <ReportLayout
      title="reportTrips"
      map={selectedItem && <TripMap key={selectedItem.startPositionId} item={selectedItem} />}
      filter={
        <ReportFilter
          deviceType="multiple"
          onShow={onShow}
          onExport={onExport}
          onSchedule={onSchedule}
          loading={loading}
          formats={['xlsx', 'pdf']}
        >
          <SelectField<{ id: 'business' | 'private'; name: string }, 'business' | 'private'>
            label={t('sharedType')}
            data={[
              { id: 'business', name: t('positionBusiness') },
              { id: 'private', name: t('reportPrivate') },
            ]}
            value={tripType}
            onChange={(type) => {
              setTripType(type);
              setSelectedItem(null);
            }}
          />
          <ColumnSelect columns={columns} setColumns={setColumns} columnsArray={columnsArray} />
        </ReportFilter>
      }
    >
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead className="w-px print:hidden" />
            <TableHead>{t('sharedDevice')}</TableHead>
            {columns.map((key) => (
              <TableHead key={key}>{t(columnTitles.get(key) ?? key)}</TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          {loading && <TableShimmer columns={columns.length + 2} startAction />}
          {!loading &&
            filteredItems.map((item) => {
              const selected = selectedItem === item;
              return (
                <TableRow key={item.startPositionId} data-state={selected ? 'selected' : undefined}>
                  <TableCell className="print:hidden">
                    <div className="flex">
                      <IconButton
                        label={t(selected ? 'fleetHideMap' : 'fleetShowOnMap')}
                        className={selected ? 'text-primary' : 'text-muted-foreground'}
                        onClick={() => setSelectedItem(selected ? null : item)}
                      >
                        {selected ? <LocateFixedIcon /> : <LocateIcon />}
                      </IconButton>
                      <IconButton
                        label={t('reportReplay')}
                        className="text-muted-foreground"
                        onClick={() => openReplay(item)}
                      >
                        <HistoryIcon />
                      </IconButton>
                    </div>
                  </TableCell>
                  <TableCell>{deviceName(item)}</TableCell>
                  {columns.map((key) => (
                    <TableCell key={key} className="tabular-nums">
                      {renderValue(item, key)}
                    </TableCell>
                  ))}
                </TableRow>
              );
            })}
          {!loading && !filteredItems.length && (
            <TableRow className="hover:bg-transparent">
              <TableCell
                colSpan={columns.length + 2}
                className="h-24 text-center text-muted-foreground"
              >
                {t('sharedNoData')}
              </TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
    </ReportLayout>
  );
}
