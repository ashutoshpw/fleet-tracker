// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { MapPinIcon } from 'lucide-react';
import { NumberField } from '@/components/common/fields';
import { Button } from '@/components/ui/button';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { MapDefaults } from '@/lib/types';

type Values = Partial<Pick<MapDefaults, 'latitude' | 'longitude' | 'zoom'>>;

/** Where the map opens. */
export function LocationFields({
  item,
  onChange,
}: {
  item: Values;
  onChange: (changes: Values) => void;
}) {
  const t = useTranslation();

  const takeFromMap = useCatch(async () => {
    // Loaded on demand, because the settings do not need the map otherwise.
    const { getMap } = await import('@/components/map/core/map');
    const map = getMap();
    const { lng, lat } = map.getCenter();
    onChange({
      latitude: Number(lat.toFixed(6)),
      longitude: Number(lng.toFixed(6)),
      zoom: Number(map.getZoom().toFixed(1)),
    });
  });

  return (
    <>
      <NumberField
        label={t('positionLatitude')}
        value={item.latitude || 0}
        onChange={(latitude) => onChange({ latitude })}
      />
      <NumberField
        label={t('positionLongitude')}
        value={item.longitude || 0}
        onChange={(longitude) => onChange({ longitude })}
      />
      <NumberField
        label={t('serverZoom')}
        value={item.zoom || 0}
        onChange={(zoom) => onChange({ zoom })}
      />
      <Button variant="outline" onClick={takeFromMap}>
        <MapPinIcon />
        {t('mapCurrentLocation')}
      </Button>
    </>
  );
}
