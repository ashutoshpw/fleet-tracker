// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { mapColors } from '@/lib/color';
import type { Coordinate } from '@/store/session';
import { getMap } from './core/map';
import { findFonts, toMapCoordinates } from './core/map-util';
import { useMapLayer } from './core/useMapLayer';
import { useRouteStyle } from './useRouteStyle';

interface Props {
  name: string;
  coordinates: readonly Coordinate[];
  deviceId: number;
}

/** A line in one colour with a name on it, for reports of several devices. */
export function MapRouteCoordinates({ name, coordinates, deviceId }: Props) {
  const { color, width, opacity } = useRouteStyle(deviceId);

  useMapLayer({
    layers: [
      {
        key: 'line',
        type: 'line',
        layout: { 'line-join': 'round', 'line-cap': 'round' },
        paint: {
          'line-color': ['get', 'color'],
          'line-width': ['get', 'width'],
          'line-opacity': ['get', 'opacity'],
        },
      },
      {
        key: 'title',
        type: 'symbol',
        layout: { 'text-field': '{name}', 'text-font': findFonts(getMap()), 'text-size': 12 },
        paint: { 'text-halo-color': 'white', 'text-halo-width': 1 },
      },
    ],
    layersDeps: [],
    data: {
      type: 'Feature',
      geometry: {
        type: 'LineString',
        coordinates: coordinates.map(([longitude, latitude]) =>
          toMapCoordinates(longitude, latitude),
        ),
      },
      properties: { name, color: color ?? mapColors.geometry, width, opacity },
    },
    dataDeps: [coordinates, color, width, opacity, name],
  });

  return null;
}
