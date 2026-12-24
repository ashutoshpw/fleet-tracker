// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useCallback, useMemo, useState } from 'react';
import { OptionField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { MapRoutePath } from '@/components/map/MapRoutePath';
import { MapRoutePoints } from '@/components/map/MapRoutePoints';
import { LineChart } from '@/components/reports/chart/LineChart';
import { ReportFilter, type ReportQuery } from '@/components/reports/ReportFilter';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { usePositionAttributes } from '@/lib/attributes/usePositionAttributes';
import { api } from '@/lib/api';
import { useCatchCallback } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';
import { useAttributeUnits } from '@/lib/preferences';
import type { Position } from '@/lib/types';
import { findChartTypes, toChartPanels } from '@/lib/util/chart-panels';

type TimeType = 'fixTime' | 'deviceTime' | 'serverTime';

function ChartMap({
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

export default function ChartReportPage() {
  const t = useTranslation();
  const [params] = useQueryParams();
  const definitions = usePositionAttributes(t);
  const units = useAttributeUnits();

  const [positions, setPositions] = useState<Position[]>([]);
  const [loading, setLoading] = useState(false);
  const [selectedItem, setSelectedItem] = useState<Position | null>(null);
  const [selectedTypes, setSelectedTypes] = useState(['speed']);
  const [timeType, setTimeType] = useState<TimeType>('fixTime');

  const types = useMemo(() => findChartTypes(positions, definitions), [positions, definitions]);
  const times = useMemo(
    () => positions.map((position) => Date.parse(position[timeType])),
    [positions, timeType],
  );
  const panels = useMemo(
    () => toChartPanels({ positions, types: selectedTypes, definitions, units, t }),
    [positions, selectedTypes, definitions, units, t],
  );

  const onShow = useCatchCallback(async ({ deviceIds, from, to }: ReportQuery) => {
    setLoading(true);
    try {
      // A chart shows one device, also when a link names several.
      const query = { from, to, deviceId: deviceIds.slice(0, 1) };
      setPositions(await api.report<Position>('route', query));
      setSelectedItem(null);
    } finally {
      setLoading(false);
    }
  }, []);

  const onMapSelect = useCallback(
    (positionId: number) => setSelectedItem(positions.find((it) => it.id === positionId) ?? null),
    [positions],
  );
  const onChartSelect = (index: number) => {
    const position = positions[index] ?? null;
    setSelectedItem((previous) => (previous === position ? null : position));
  };

  return (
    <ReportLayout
      title="reportChart"
      map={
        selectedItem && (
          <ChartMap positions={positions} selected={selectedItem} onSelect={onMapSelect} />
        )
      }
      filter={
        <ReportFilter
          deviceType="single"
          onShow={onShow}
          // There is nothing to export, but this offers to print the chart.
          onExport={() => undefined}
          loading={loading}
        >
          <SelectField<string, string>
            label={t('reportChartType')}
            data={types}
            keyGetter={(key) => key}
            titleGetter={(key) => definitions[key]?.name ?? key}
            value={selectedTypes}
            onChange={setSelectedTypes}
            multiple
            singleLine
            disabled={!positions.length}
          />
          <OptionField<TimeType>
            label={t('reportTimeType')}
            value={timeType}
            onChange={setTimeType}
            options={[
              { value: 'fixTime', label: t('positionFixTime') },
              { value: 'deviceTime', label: t('positionDeviceTime') },
              { value: 'serverTime', label: t('positionServerTime') },
            ]}
            disabled={!positions.length}
          />
        </ReportFilter>
      }
    >
      {positions.length > 0 ? (
        <LineChart
          // Starts without zoom for other positions or another time.
          key={`${positions[0]?.id}-${positions.at(-1)?.id}-${timeType}`}
          label={t('reportChart')}
          times={times}
          panels={panels}
          selected={selectedItem && positions.indexOf(selectedItem)}
          onSelect={onChartSelect}
        />
      ) : (
        <p className="p-8 text-center text-muted-foreground">
          {t(loading ? 'sharedLoading' : params.has('from') ? 'sharedNoData' : 'fleetReportHint')}
        </p>
      )}
    </ReportLayout>
  );
}
