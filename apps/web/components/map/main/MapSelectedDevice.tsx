// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, type RefObject } from 'react';
import { useAttributePreference } from '@/lib/preferences';
import { useFeatures } from '@/lib/permissions';
import type { Position } from '@/lib/types';
import { useDevicesStore, useSessionStore } from '@/store';
import { getMap } from '../core/map';
import { toMapCoordinates } from '../core/map-util';

/** Room for the status card, which covers the lower part of the map. */
const cardOffset = 150;

/** What the map was last moved to. */
export interface ShownDevice {
  selectTime: number | null;
  position: Position | undefined;
}

interface Props {
  /** Owned by the page, so that another base map does not move the view. */
  shownRef: RefObject<ShownDevice | null>;
}

/** Moves the map to a device when it is selected, and keeps up with it when `mapFollow` is on. */
export function MapSelectedDevice({ shownRef }: Props) {
  const { disableStatusCard } = useFeatures();
  const selectTime = useDevicesStore((state) => state.selectTime);
  const selectedId = useDevicesStore((state) => state.selectedId);
  const position = useSessionStore((state) =>
    selectedId === null ? undefined : state.positions[selectedId],
  );
  const selectZoom = useAttributePreference('web.selectZoom', 10);
  const follow = useAttributePreference('mapFollow', false);

  useEffect(() => {
    if (!position) {
      return;
    }
    const shown = shownRef.current;
    const selected = shown?.selectTime !== selectTime;
    const moved =
      position.latitude !== shown?.position?.latitude ||
      position.longitude !== shown?.position?.longitude;
    if (selected || (follow && moved)) {
      const map = getMap();
      map.easeTo({
        center: toMapCoordinates(position.longitude, position.latitude),
        zoom: Math.max(map.getZoom(), selectZoom),
        offset: [0, disableStatusCard ? 0 : -cardOffset],
      });
    }
    shownRef.current = { selectTime, position };
  }, [shownRef, selectTime, position, follow, selectZoom, disableStatusCard]);

  return null;
}
