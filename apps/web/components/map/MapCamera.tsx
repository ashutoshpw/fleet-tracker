// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect } from 'react';
import { LngLatBounds } from 'maplibre-gl';
import type { Coordinate } from '@/store/session';
import { getMap } from './core/map';
import { toMapCoordinates } from './core/map-util';

interface Place {
  latitude: number;
  longitude: number;
}

type Props =
  | ({ positions?: undefined; coordinates?: undefined } & Place)
  | { positions: readonly Place[]; coordinates?: undefined }
  | { coordinates: readonly Coordinate[]; positions?: undefined };

/** Moves the map to one place, or so that every given place is in view. */
export function MapCamera(props: Props) {
  const { positions, coordinates } = props;
  const latitude = 'latitude' in props ? props.latitude : undefined;
  const longitude = 'longitude' in props ? props.longitude : undefined;

  useEffect(() => {
    const map = getMap();
    const places =
      coordinates?.map(([lng, lat]) => toMapCoordinates(lng, lat)) ??
      positions?.map((item) => toMapCoordinates(item.longitude, item.latitude));
    if (places) {
      const [first] = places;
      if (first) {
        const bounds = places.reduce(
          (result, place) => result.extend(place),
          new LngLatBounds(first, first),
        );
        const { clientWidth, clientHeight } = map.getCanvas();
        map.fitBounds(bounds, { padding: Math.min(clientWidth, clientHeight) * 0.1, duration: 0 });
      }
    } else if (longitude !== undefined && latitude !== undefined) {
      map.jumpTo({
        center: toMapCoordinates(longitude, latitude),
        zoom: Math.max(map.getZoom(), 10),
      });
    }
  }, [latitude, longitude, positions, coordinates]);

  return null;
}
