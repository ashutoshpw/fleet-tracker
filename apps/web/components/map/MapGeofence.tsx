// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useTranslation } from '@/lib/i18n/provider';
import { useGeofencesStore } from '@/store';
import { getMap } from './core/map';
import { findFonts, geofenceToFeature } from './core/map-util';
import { layerTitle, useMapLayer } from './core/useMapLayer';

/** Draws every geofence that is not hidden by its `hide` attribute. */
export function MapGeofence() {
  const t = useTranslation();
  const geofences = useGeofencesStore((state) => state.items);
  const metadata = layerTitle(t('sharedGeofences'));

  useMapLayer({
    layers: [
      {
        key: 'fill',
        type: 'fill',
        filter: ['==', '$type', 'Polygon'],
        metadata,
        paint: {
          'fill-color': ['get', 'color'],
          'fill-outline-color': ['get', 'color'],
          'fill-opacity': 0.1,
        },
      },
      {
        key: 'line',
        type: 'line',
        metadata,
        paint: {
          'line-color': ['get', 'color'],
          'line-width': ['get', 'width'],
          'line-opacity': ['get', 'opacity'],
        },
      },
      {
        key: 'title',
        type: 'symbol',
        metadata,
        layout: { 'text-field': '{name}', 'text-font': findFonts(getMap()), 'text-size': 12 },
        paint: { 'text-halo-color': 'white', 'text-halo-width': 1 },
      },
    ],
    layersDeps: [t],
    data: {
      type: 'FeatureCollection',
      features: Object.values(geofences)
        .filter((geofence) => !geofence.attributes.hide)
        .flatMap((geofence) => geofenceToFeature(geofence) ?? []),
    },
    dataDeps: [geofences],
  });

  return null;
}
