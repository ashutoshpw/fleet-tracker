// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useReducer, useState } from 'react';
import { MapListLayout } from '@/components/common/MapListLayout';
import { MapPointCreate } from '@/components/map/draw/MapPointCreate';
import { PoiMap } from '@/components/map/main/PoiMap';
import { MapCamera } from '@/components/map/MapCamera';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useRestriction } from '@/lib/permissions';
import type { Point } from '@/lib/types';
import { ItemList } from './ItemList';

export default function PointsPage() {
  const t = useTranslation();
  const readonly = useRestriction('readonly');
  const [reloadKey, reload] = useReducer((key: number) => key + 1, 0);
  const [items, setItems] = useState<Point[]>([]);
  // The number makes the map move again when the same point is chosen twice.
  const [target, setTarget] = useState<{ id: number; count: number }>();
  const selected = items.find((item) => item.id === target?.id);

  useAsyncTask(
    async ({ signal }) => {
      void reloadKey;
      setItems(await api.list('points', undefined, signal));
    },
    [reloadKey],
  );

  return (
    <MapListLayout
      title={t('sharedPoints')}
      list={
        <ItemList
          items={items}
          selectedId={selected?.id}
          onSelect={(id) => setTarget((previous) => ({ id, count: (previous?.count ?? 0) + 1 }))}
          editPath="/settings/point"
          endpoint="points"
          onReload={reload}
          readonly={readonly}
        />
      }
    >
      <PoiMap key={`points-${reloadKey}`} />
      {!readonly && <MapPointCreate />}
      {selected && (
        <MapCamera
          key={`camera-${target?.count}`}
          latitude={selected.latitude}
          longitude={selected.longitude}
        />
      )}
    </MapListLayout>
  );
}
