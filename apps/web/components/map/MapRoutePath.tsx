// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { Feature } from 'geojson';
import type { Position } from '@/lib/types';
import { getSpeedColor } from '@/lib/util/colors';
import { toMapCoordinates } from './core/map-util';
import { useMapLayer } from './core/useMapLayer';
import { useRouteStyle } from './useRouteStyle';

/** A line through the positions of one device. Its colour shows the speed. */
export function MapRoutePath({ positions }: { positions: readonly Position[] }) {
  const { color, width, opacity } = useRouteStyle(positions[0]?.deviceId);

  const minSpeed = positions.reduce((min, it) => Math.min(min, it.speed), Infinity);
  const maxSpeed = positions.reduce((max, it) => Math.max(max, it.speed), -Infinity);

  const features = positions.slice(1).flatMap((end, index): Feature[] => {
    const start = positions[index];
    return start
      ? [
          {
            type: 'Feature',
            geometry: {
              type: 'LineString',
              coordinates: [
                toMapCoordinates(start.longitude, start.latitude),
                toMapCoordinates(end.longitude, end.latitude),
              ],
            },
            properties: {
              color: color ?? getSpeedColor(end.speed, minSpeed, maxSpeed),
              width,
              opacity,
            },
          },
        ]
      : [];
  });

  useMapLayer({
    layers: [
      {
        type: 'line',
        layout: { 'line-join': 'round', 'line-cap': 'round' },
        paint: {
          'line-color': ['get', 'color'],
          'line-width': ['get', 'width'],
          'line-opacity': ['get', 'opacity'],
        },
      },
    ],
    layersDeps: [],
    data: { type: 'FeatureCollection', features },
    dataDeps: [positions, color, width, opacity],
  });

  return null;
}
