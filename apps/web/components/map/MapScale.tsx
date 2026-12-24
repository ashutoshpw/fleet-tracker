// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useState } from 'react';
import { ScaleControl } from 'maplibre-gl';
import { useLocalization } from '@/lib/i18n/provider';
import { useAttributePreference } from '@/lib/preferences';
import { controlPosition, getMap } from './core/map';

const units = { km: 'metric', mi: 'imperial', nmi: 'nautical' } as const;

export function MapScale() {
  const { direction } = useLocalization();
  const distanceUnit = useAttributePreference('distanceUnit', 'km');
  const [control] = useState(() => new ScaleControl());

  useEffect(() => {
    const map = getMap();
    map.addControl(control, controlPosition('bottom', 'start', direction));
    return () => {
      map.removeControl(control);
    };
  }, [control, direction]);

  // After the control was added, because it draws itself on the map as soon as the unit is set.
  useEffect(() => {
    control.setUnit(units[distanceUnit as keyof typeof units] ?? 'metric');
  }, [control, distanceUnit]);

  return null;
}
