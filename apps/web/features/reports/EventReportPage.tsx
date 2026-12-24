// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useMemo, useState, type ReactNode } from 'react';
import { SelectField } from '@/components/common/SelectField';
import { AddressValue } from '@/components/common/values';
import { eventIconKey } from '@/components/map/core/map-images';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapMarkers } from '@/components/map/MapMarkers';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import { EventData } from '@/components/reports/EventData';
import { ReportFilter, type ExportFormat } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { MapToggle, ReportTable } from '@/components/reports/ReportTable';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { useReportExport } from '@/components/reports/useReportExport';
import { useReportSchedule } from '@/components/reports/useReportSchedule';
import { api } from '@/lib/api';
import { useAsyncTask, useCatch, useCatchCallback } from '@/lib/hooks';
import { useTranslation, useTranslationKeys } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';
import { useAttributePreference, usePreference } from '@/lib/preferences';
import type { FleetEvent, Position } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import { formatEventData } from '@/lib/util/format-event-data';
import { formatAddress, formatTime } from '@/lib/util/formatter';
import { replaceParam } from '@/lib/util/report-params';
import { toSheets } from '@/lib/util/report-sheets';
import { prefixString, unprefixString } from '@/lib/util/string-utils';
import { useDeviceNames, useGeofencesStore, useMaintenancesStore } from '@/store';

type ColumnKey = 'eventTime' | 'type' | 'geofenceId' | 'maintenanceId' | 'address' | 'attributes';
type Positions = ReadonlyMap<number, Position>;

const columnsArray: readonly Column<ColumnKey>[] = [
  ['eventTime', 'positionFixTime'],
  ['type', 'sharedType'],
  ['geofenceId', 'sharedGeofence'],
  ['maintenanceId', 'sharedMaintenance'],
  ['address', 'positionAddress'],
  ['attributes', 'commandData'],
];
const defaultColumns: ColumnKey[] = ['eventTime', 'type', 'address', 'attributes'];

const allEvents = 'allEvents';
const noPositions: Positions = new Map();

/** How many positions are asked for at once. The IDs are in the address, which cannot be long. */
const positionsPerRequest = 128;
const parallelRequests = 4;

/** The positions of the events, by ID. */
const loadPositions = async (events: readonly FleetEvent[]): Promise<Positions> => {
  const ids = [...new Set(events.map((event) => event.positionId).filter(Boolean))];
  const requests = Array.from({ length: Math.ceil(ids.length / positionsPerRequest) }, (_, index) =>
    ids.slice(index * positionsPerRequest, (index + 1) * positionsPerRequest),
  );
  const result = new Map<number, Position>();
  for (let index = 0; index < requests.length; index += parallelRequests) {
    const batch = requests.slice(index, index + parallelRequests);
    const answers = await Promise.all(batch.map((id) => api.positions({ id })));
    answers.flat().forEach((position) => result.set(position.id, position));
  }
  return result;
};

function EventMap({ event, position }: { event: FleetEvent; position: Position | undefined }) {
  return (
    <>
      <MapGeofence />
      {position && (
        <>
          <MapMarkers
            markers={[
              {
                latitude: position.latitude,
                longitude: position.longitude,
                image: eventIconKey(event.type),
                title: formatTime(position.fixTime, 'seconds'),
              },
            ]}
            showTitles
          />
          <MapCamera latitude={position.latitude} longitude={position.longitude} />
        </>
      )}
    </>
  );
}

export default function EventReportPage() {
  const t = useTranslation();
  const [params, setParams] = useQueryParams();
  const eventTypes = useMemo(() => {
    const types = params.getAll('eventType');
    return types.length ? types : [allEvents];
  }, [params]);
  const alarmTypes = useMemo(() => params.getAll('alarmType'), [params]);
  const everyType = eventTypes.includes(allEvents);
  const alarmsShown = !everyType && eventTypes.includes('alarm');

  const devices = useDeviceNames();
  const geofences = useGeofencesStore((state) => state.items);
  const maintenances = useMaintenancesStore((state) => state.items);
  const speedUnit = useAttributePreference('speedUnit');
  const coordinateFormat = usePreference('coordinateFormat');
  const titleOf = useColumnTitles(columnsArray);
  const exportReport = useReportExport();
  const onSchedule = useReportSchedule('events', everyType ? {} : { types: eventTypes.join(',') });

  const [columns, setColumns] = usePersistedState<ColumnKey[]>('eventColumns', defaultColumns);
  const [knownTypes, setKnownTypes] = useState<string[]>([]);
  const [items, setItems] = useState<FleetEvent[]>([]);
  const [positions, setPositions] = useState<Positions>(noPositions);
  const [loading, setLoading] = useState(false);
  const [selectedItem, setSelectedItem] = useState<FleetEvent | null>(null);

  const typeOptions = [
    { id: allEvents, name: t('eventAll') },
    ...knownTypes.map((type) => ({ id: type, name: t(prefixString('event', type)) })),
  ];
  const alarmOptions = useTranslationKeys((key) => key.startsWith('alarm')).map((key) => ({
    id: unprefixString('alarm', key),
    name: t(key),
  }));

  useAsyncTask(async ({ signal }) => {
    const types = await api.json<{ type: string }[]>('notifications/types', { signal });
    setKnownTypes(types.map(({ type }) => type));
  }, []);

  const deviceName = (item: FleetEvent) => devices[item.deviceId]?.name ?? String(item.deviceId);

  const onShow = useCatchCallback(
    async ({ deviceIds, groupIds, from, to }) => {
      setSelectedItem(null);
      setLoading(true);
      try {
        const events = await api.report<FleetEvent>('events', {
          from,
          to,
          deviceId: deviceIds,
          groupId: groupIds,
          type: eventTypes,
          alarm: alarmsShown ? alarmTypes : [],
        });
        setItems(events);
        setPositions(noPositions);
        setPositions(await loadPositions(events));
      } finally {
        setLoading(false);
      }
    },
    [eventTypes, alarmTypes, alarmsShown],
  );

  const formatValue = (item: FleetEvent, key: ColumnKey): string => {
    switch (key) {
      case 'eventTime':
        return formatTime(item.eventTime, 'seconds');
      case 'type':
        return t(prefixString('event', item.type));
      case 'geofenceId':
        return geofences[item.geofenceId]?.name ?? '';
      case 'maintenanceId':
        return maintenances[item.maintenanceId]?.name ?? '';
      case 'address': {
        const position = positions.get(item.positionId);
        return position ? formatAddress(position, coordinateFormat) : '';
      }
      case 'attributes':
        return formatEventData(item, { speedUnit, t });
    }
  };

  const renderValue = (item: FleetEvent, key: ColumnKey): ReactNode => {
    const position = positions.get(item.positionId);
    if (key === 'address' && position) {
      return (
        <AddressValue
          latitude={position.latitude}
          longitude={position.longitude}
          originalAddress={position.address}
        />
      );
    }
    return key === 'attributes' ? <EventData event={item} /> : formatValue(item, key);
  };

  const onExport = useCatch(async (options: { format: ExportFormat }) => {
    const sheets = toSheets({
      items,
      columns,
      titleOf,
      valueOf: formatValue,
      sheetOf: deviceName,
    });
    await exportReport(t('reportEvents'), 'events', sheets, options);
  });

  return (
    <ReportLayout
      title="reportEvents"
      map={
        selectedItem && (
          <EventMap event={selectedItem} position={positions.get(selectedItem.positionId)} />
        )
      }
      filter={
        <ReportFilter
          deviceType="multiple"
          onShow={onShow}
          onExport={onExport}
          onSchedule={onSchedule}
          loading={loading}
          formats={['xlsx', 'pdf']}
        >
          <SelectField<(typeof typeOptions)[number], string>
            label={t('reportEventTypes')}
            data={typeOptions}
            value={eventTypes}
            allValue={allEvents}
            onChange={(types) => setParams(replaceParam(params, 'eventType', types))}
            multiple
            singleLine
          />
          {alarmsShown && (
            <SelectField<(typeof alarmOptions)[number], string>
              label={t('sharedAlarms')}
              data={alarmOptions}
              value={alarmTypes}
              onChange={(types) => setParams(replaceParam(params, 'alarmType', types))}
              multiple
              singleLine
            />
          )}
          <ColumnSelect columns={columns} setColumns={setColumns} columnsArray={columnsArray} />
        </ReportFilter>
      }
    >
      <ReportTable
        items={items}
        loading={loading}
        rowKey={(item) => item.id}
        renderDevice={deviceName}
        columns={columns}
        titleOf={titleOf}
        renderValue={renderValue}
        selected={selectedItem}
        startAction={(item) =>
          item.positionId > 0 && (
            <MapToggle
              selected={selectedItem === item}
              onChange={(selected) => setSelectedItem(selected ? item : null)}
            />
          )
        }
      />
    </ReportLayout>
  );
}
