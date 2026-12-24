// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { Feature } from 'geojson';
import { mapColors } from '@/lib/color';
import { useTranslation } from '@/lib/i18n/provider';
import { useAttributePreference } from '@/lib/preferences';
import type { Position } from '@/lib/types';
import { useDevicesStore, useSessionStore } from '@/store';
import { toMapCoordinates } from '../core/map-util';
import { layerTitle, useMapLayer } from '../core/useMapLayer';

/** The tail behind each device, or only behind the selected one, as `mapLiveRoutes` says. */
export function MapLiveRoutes({ positions }: { positions: readonly Position[] }) {
  const t = useTranslation();
  const type = useAttributePreference('mapLiveRoutes', 'none');
  const devices = useDevicesStore((state) => state.items);
  const selectedDeviceId = useDevicesStore((state) => state.selectedId);
  const history = useSessionStore((state) => state.history);
  const width = useAttributePreference('mapLineWidth', 2);
  const opacity = useAttributePreference('mapLineOpacity', 1);

  const features = positions.flatMap(({ deviceId }): Feature[] => {
    const device = devices[deviceId];
    const route = history[deviceId];
    const shown = type !== 'none' && (type !== 'selected' || deviceId === selectedDeviceId);
    // A line needs two places. The first report alone makes no route.
    if (!shown || !device || !route || route.length < 2) {
      return [];
    }
    return [
      {
        type: 'Feature',
        geometry: {
          type: 'LineString',
          coordinates: route.map(([longitude, latitude]) => toMapCoordinates(longitude, latitude)),
        },
        properties: {
          color: device.attributes['web.reportColor'] || mapColors.geometry,
          width,
          opacity,
        },
      },
    ];
  });

  useMapLayer({
    layers: [
      {
        type: 'line',
        metadata: layerTitle(t('mapLiveRoutes')),
        layout: { 'line-join': 'round', 'line-cap': 'round' },
        paint: {
          'line-color': ['get', 'color'],
          'line-width': ['get', 'width'],
          'line-opacity': ['get', 'opacity'],
        },
      },
    ],
    layersDeps: [t],
    data: { type: 'FeatureCollection', features },
    dataDeps: [type, devices, selectedDeviceId, history, positions, width, opacity],
  });

  return null;
}
