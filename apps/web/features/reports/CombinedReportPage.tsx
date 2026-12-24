// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useMemo, useState, type ReactNode } from 'react';
import { AddressValue } from '@/components/common/values';
import { eventIconKey } from '@/components/map/core/map-images';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapMarkers } from '@/components/map/MapMarkers';
import { MapRouteCoordinates } from '@/components/map/MapRouteCoordinates';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import { EventData } from '@/components/reports/EventData';
import { ReportFilter } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { MapToggle, ReportTable } from '@/components/reports/ReportTable';
import { useColumnTitles } from '@/components/reports/useColumnTitles';
import { api } from '@/lib/api';
import { useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { CombinedReportItem, FleetEvent, Position } from '@/lib/types';
import { usePersistedState } from '@/lib/use-persisted-state';
import { formatTime } from '@/lib/util/formatter';
import { prefixString } from '@/lib/util/string-utils';
import { useDeviceNames } from '@/store';

type ColumnKey = 'eventTime' | 'type' | 'address' | 'attributes';

const columnsArray: readonly Column<ColumnKey>[] = [
  ['eventTime', 'positionFixTime'],
  ['type', 'sharedType'],
  ['address', 'positionAddress'],
  ['attributes', 'commandData'],
];
const defaultColumns: ColumnKey[] = ['eventTime', 'type', 'attributes'];

interface Row {
  deviceId: number;
  event: FleetEvent;
  position: Position | undefined;
  /** The device is only named on its first row. */
  first: boolean;
}

const toRows = (items: readonly CombinedReportItem[]): Row[] =>
  items.flatMap(({ deviceId, events, positions }) => {
    const byId = new Map(positions.map((position) => [position.id, position]));
    return events.map((event, index) => ({
      deviceId,
      event,
      position: byId.get(event.positionId),
      first: index === 0,
    }));
  });

/** The routes of all devices, with a marker at each event. */
function CombinedMap({
  items,
  rows,
  selected,
}: {
  items: readonly CombinedReportItem[];
  rows: readonly Row[];
  selected: Position | undefined;
}) {
  const devices = useDeviceNames();
  const coordinates = useMemo(() => items.flatMap((item) => item.route), [items]);
  const markers = useMemo(
    () =>
      rows.flatMap(({ event, position }) =>
        position
          ? {
              latitude: position.latitude,
              longitude: position.longitude,
              image: eventIconKey(event.type),
            }
          : [],
      ),
    [rows],
  );
  return (
    <>
      <MapGeofence />
      {items.map(({ deviceId, route }) => (
        <MapRouteCoordinates
          key={deviceId}
          name={devices[deviceId]?.name ?? ''}
          coordinates={route}
          deviceId={deviceId}
        />
      ))}
      <MapMarkers markers={markers} />
      {selected ? (
        <MapCamera latitude={selected.latitude} longitude={selected.longitude} />
      ) : (
        <MapCamera coordinates={coordinates} />
      )}
    </>
  );
}

export default function CombinedReportPage() {
  const t = useTranslation();
  const devices = useDeviceNames();
  const titleOf = useColumnTitles(columnsArray);

  const [columns, setColumns] = usePersistedState<ColumnKey[]>('combinedColumns', defaultColumns);
  const [items, setItems] = useState<CombinedReportItem[]>([]);
  const [loading, setLoading] = useState(false);
  const [selectedRow, setSelectedRow] = useState<Row | null>(null);
  const rows = useMemo(() => toRows(items), [items]);

  const onShow = useCatchCallback(async ({ deviceIds, groupIds, from, to }) => {
    setSelectedRow(null);
    setLoading(true);
    try {
      const query = { from, to, deviceId: deviceIds, groupId: groupIds };
      setItems(await api.report<CombinedReportItem>('combined', query));
    } finally {
      setLoading(false);
    }
  }, []);

  const renderValue = ({ event, position }: Row, key: ColumnKey): ReactNode => {
    switch (key) {
      case 'eventTime':
        return formatTime(event.eventTime, 'seconds');
      case 'type':
        return t(prefixString('event', event.type));
      case 'address':
        return (
          position && (
            <AddressValue
              latitude={position.latitude}
              longitude={position.longitude}
              originalAddress={position.address}
            />
          )
        );
      case 'attributes':
        return <EventData event={event} />;
    }
  };

  return (
    <ReportLayout
      title="reportCombined"
      map={
        items.length > 0 && (
          <CombinedMap items={items} rows={rows} selected={selectedRow?.position} />
        )
      }
      filter={
        <ReportFilter deviceType="multiple" onShow={onShow} loading={loading}>
          <ColumnSelect columns={columns} setColumns={setColumns} columnsArray={columnsArray} />
        </ReportFilter>
      }
    >
      <ReportTable
        items={rows}
        loading={loading}
        rowKey={({ event }) => event.id}
        renderDevice={({ deviceId, first }) =>
          first && (devices[deviceId]?.name ?? String(deviceId))
        }
        columns={columns}
        titleOf={titleOf}
        renderValue={renderValue}
        selected={selectedRow}
        startAction={(row) =>
          row.event.positionId > 0 && (
            <MapToggle
              selected={selectedRow === row}
              onChange={(selected) => setSelectedRow(selected ? row : null)}
            />
          )
        }
      />
    </ReportLayout>
  );
}
