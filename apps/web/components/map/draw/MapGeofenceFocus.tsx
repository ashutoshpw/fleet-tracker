'use client';

import { useEffect } from 'react';
import type { Geometry, Position } from 'geojson';
import { LngLatBounds } from 'maplibre-gl';
import type { Geofence } from '@/lib/types';
import type { Coordinate } from '@/store/session';
import { getMap } from '../core/map';
import { areaToGeometry } from '../core/map-util';

const placesOf = (geometry: Geometry): Position[] => {
  if (geometry.type === 'GeometryCollection') {
    return geometry.geometries.flatMap(placesOf);
  }
  // Rings and lines nest one or two levels deep, depending on the type.
  const numbers = geometry.coordinates.flat(3) as number[];
  return numbers.flatMap((_, index) =>
    index % 2 ? [] : [[numbers[index] ?? 0, numbers[index + 1] ?? 0]],
  );
};

/** Moves the map to a geofence, each time that `target` is a new object. */
export function MapGeofenceFocus({ target }: { target: { geofence: Geofence } }) {
  useEffect(() => {
    const geometry = areaToGeometry(target.geofence.area);
    if (!geometry) {
      return;
    }
    const bounds = new LngLatBounds();
    placesOf(geometry).forEach((place) => bounds.extend(place as Coordinate));
    const map = getMap();
    const { clientWidth, clientHeight } = map.getCanvas();
    map.fitBounds(bounds, { padding: Math.min(clientWidth, clientHeight) * 0.1 });
  }, [target]);

  return null;
}
