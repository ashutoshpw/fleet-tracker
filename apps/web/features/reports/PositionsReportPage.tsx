// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useCallback, useMemo, useState } from 'react';
import { PositionValue } from '@/components/common/PositionValue';
import { SelectField } from '@/components/common/SelectField';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { MapRoutePath } from '@/components/map/MapRoutePath';
import { MapRoutePoints } from '@/components/map/MapRoutePoints';
import { ColumnSelect, type Column } from '@/components/reports/ColumnSelect';
import {
  ReportFilter,
  type ExportFormat,
  type ReportQuery,
} from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { MapToggle, ReportTable } from '@/components/reports/ReportTable';
import { useReportSchedule } from '@/components/reports/useReportSchedule';
import { CollectionActions } from '@/components/settings/CollectionActions';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import type { AttributeDefinitions } from '@/lib/attributes/types';
import { api, apiUrl } from '@/lib/api';
import { useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';
import { useRestriction } from '@/lib/permissions';
import type { Position } from '@/lib/types';
import { replaceParam } from '@/lib/util/report-params';

/** The table never has more rows than this. The map and exported files have every position. */
const maxRows = 4000;

const hiddenKeys = new Set(['id', 'deviceId', 'outdated', 'network', 'attributes']);

/** Everything that at least one position has: the known values first, in their usual order. */
const findColumns = (
  positions: readonly Position[],
  definitions: AttributeDefinitions,
): Column[] => {
  const keys = new Set<string>();
  positions.forEach((position) => {
    Object.keys(position).forEach((key) => keys.add(key));
    Object.keys(position.attributes).forEach((key) => keys.add(key));
  });
  const known = Object.keys(definitions).filter((key) => keys.has(key));
  return [...new Set([...known, ...keys])]
    .filter((key) => !hiddenKeys.has(key))
    .map((key) => [key, definitions[key]?.name ?? key]);
};

function PositionsMap({
  positions,
  selected,
  onSelect,
}: {
  positions: readonly Position[];
  selected: Position;
  onSelect: (positionId: number) => void;
}) {
  const marker = useMemo(() => [selected], [selected]);
  return (
    <>
      <MapGeofence />
      <MapRoutePath positions={positions} />
      <MapRoutePoints positions={positions} onClick={onSelect} />
      <MapPositionMarkers positions={marker} titleField="fixTime" />
      <MapCamera positions={positions} />
    </>
  );
}

export default function PositionsReportPage() {
  const t = useTranslation();
  const readonly = useRestriction('readonly');
  const definitions = usePositionAttributes(t);
  const [params, setParams] = useQueryParams();
  const geofenceId = Number(params.get('geofenceId')) || null;
  const onSchedule = useReportSchedule('route');

  const [columns, setColumns] = useState(['fixTime', 'latitude', 'longitude', 'speed', 'address']);
  const [items, setItems] = useState<Position[]>([]);
  const [loading, setLoading] = useState(false);
  const [selectedItem, setSelectedItem] = useState<Position | null>(null);

  const available = useMemo(() => findColumns(items, definitions), [items, definitions]);
  const rows = useMemo(() => items.slice(0, maxRows), [items]);

  const onShow = useCatchCallback(
    async ({ deviceIds, from, to }: ReportQuery) => {
      setLoading(true);
      setSelectedItem(null);
      try {
        setItems(await api.positions({ from, to, geofenceId, deviceId: deviceIds }));
      } finally {
        setLoading(false);
      }
    },
    [geofenceId],
  );

  const onExport = ({ deviceIds, from, to, format }: ReportQuery & { format: ExportFormat }) =>
    window.location.assign(
      apiUrl(`positions/${format}`, { from, to, geofenceId, deviceId: deviceIds }),
    );

  const onMapSelect = useCallback(
    (positionId: number) => setSelectedItem(items.find((it) => it.id === positionId) ?? null),
    [items],
  );

  const onRemoved = (item: Position) => {
    setItems((previous) => previous.filter((it) => it !== item));
    setSelectedItem((previous) => (previous === item ? null : previous));
  };

  return (
    <ReportLayout
      title="reportPositions"
      map={
        selectedItem && (
          <PositionsMap positions={items} selected={selectedItem} onSelect={onMapSelect} />
        )
      }
      filter={
        <ReportFilter
          deviceType="single"
          onShow={onShow}
          onExport={onExport}
          onSchedule={onSchedule}
          loading={loading}
          formats={['csv', 'gpx', 'kml', 'kmz']}
        >
          <SelectField
            label={t('sharedGeofence')}
            endpoint="geofences"
            value={geofenceId}
            onChange={(id) => setParams(replaceParam(params, 'geofenceId', id ? [id] : []))}
          />
          <ColumnSelect
            columns={columns}
            setColumns={setColumns}
            columnsArray={available}
            rawValues
            disabled={!items.length}
          />
        </ReportFilter>
      }
    >
      <ReportTable
        items={rows}
        loading={loading}
        rowKey={(item) => item.id}
        columns={columns}
        titleOf={(key) => definitions[key]?.name ?? key}
        renderValue={(item, key) =>
          Object.hasOwn(item, key) ? (
            <PositionValue position={item} property={key} />
          ) : (
            <PositionValue position={item} attribute={key} />
          )
        }
        selected={selectedItem}
        startAction={(item) => (
          <MapToggle
            selected={selectedItem === item}
            onChange={(selected) => setSelectedItem(selected ? item : null)}
          />
        )}
        endAction={
          readonly
            ? undefined
            : (item) => (
                <CollectionActions
                  itemId={item.id}
                  endpoint="positions"
                  onReload={() => onRemoved(item)}
                />
              )
        }
      />
    </ReportLayout>
  );
}
