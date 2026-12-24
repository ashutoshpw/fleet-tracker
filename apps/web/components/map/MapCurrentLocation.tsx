// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect } from 'react';
import { GeolocateControl } from 'maplibre-gl';
import { useLocalization } from '@/lib/i18n/provider';
import { controlPosition, getMap } from './core/map';

/** The map button that shows and follows where the user is. */
export function MapCurrentLocation() {
  const { direction } = useLocalization();

  useEffect(() => {
    const map = getMap();
    const control = new GeolocateControl({
      positionOptions: { enableHighAccuracy: true, timeout: 5000 },
      trackUserLocation: true,
    });
    map.addControl(control, controlPosition('top', 'end', direction));
    return () => {
      map.removeControl(control);
    };
  }, [direction]);

  return null;
}
