// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, type RefObject } from 'react';
import { LngLatBounds } from 'maplibre-gl';
import { usePreference } from '@/lib/preferences';
import type { Position } from '@/lib/types';
import { useDevicesStore, useSessionStore } from '@/store';
import { getMap } from '../core/map';
import { toMapCoordinates } from '../core/map-util';

/** Close enough to see where a single device is. */
const singleDeviceZoom = 10;

interface Props {
  positions: readonly Position[];
  /**
   * Whether the view has been set. The page owns it, because another base map makes this component
   * start again, and that must not move the map.
   */
  initializedRef: RefObject<boolean>;
}

/** Sets the first view: the selected device, the place in the settings, or every device. */
export function MapDefaultCamera({ positions, initializedRef }: Props) {
  const selectedId = useDevicesStore((state) => state.selectedId);
  const selectedPosition = useSessionStore((state) =>
    selectedId === null ? undefined : state.positions[selectedId],
  );
  const latitude = usePreference('latitude');
  const longitude = usePreference('longitude');
  const zoom = usePreference('zoom', 0);

  useEffect(() => {
    if (initializedRef.current) {
      return;
    }
    const map = getMap();
    const showPlace = (place: Pick<Position, 'latitude' | 'longitude'>) => {
      map.jumpTo({
        center: toMapCoordinates(place.longitude, place.latitude),
        zoom: Math.max(zoom > 0 ? zoom : map.getZoom(), singleDeviceZoom),
      });
      initializedRef.current = true;
    };

    if (selectedId !== null) {
      if (selectedPosition) {
        showPlace(selectedPosition);
      }
    } else if (latitude && longitude) {
      map.jumpTo({ center: toMapCoordinates(longitude, latitude), zoom });
      initializedRef.current = true;
    } else if (positions.length > 1) {
      const bounds = new LngLatBounds();
      positions.forEach((item) => bounds.extend(toMapCoordinates(item.longitude, item.latitude)));
      const { clientWidth, clientHeight } = map.getCanvas();
      map.fitBounds(bounds, { duration: 0, padding: Math.min(clientWidth, clientHeight) * 0.1 });
      initializedRef.current = true;
    } else if (positions[0]) {
      showPlace(positions[0]);
    }
  }, [initializedRef, selectedId, selectedPosition, latitude, longitude, zoom, positions]);

  return null;
}
