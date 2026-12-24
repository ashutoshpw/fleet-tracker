// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useCallback, useRef, useState } from 'react';
import { MapGeocoder } from '@/components/map/control/MapGeocoder';
import { MapNotification } from '@/components/map/control/MapNotification';
import { MapRuler } from '@/components/map/control/MapRuler';
import { MapView } from '@/components/map/core/MapView';
import { MapAccuracy } from '@/components/map/main/MapAccuracy';
import { MapDefaultCamera } from '@/components/map/main/MapDefaultCamera';
import { MapLiveRoutes } from '@/components/map/main/MapLiveRoutes';
import { MapSelectedDevice, type ShownDevice } from '@/components/map/main/MapSelectedDevice';
import { PoiMap } from '@/components/map/main/PoiMap';
import { MapCurrentLocation } from '@/components/map/MapCurrentLocation';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapPadding } from '@/components/map/MapPadding';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { MapScale } from '@/components/map/MapScale';
import { MapOverlay } from '@/components/map/overlay/MapOverlay';
import { useFeatures } from '@/lib/permissions';
import type { Position } from '@/lib/types';
import { devicesActions, useEventsStore } from '@/store';

interface Props {
  positions: readonly Position[];
  selectedPosition: Position | undefined;
  onEventsClick: () => void;
  /** Pixels at the start side that the device list covers. */
  startOffset: number;
}

/** The live map with everything on it. */
export function MainMap({ positions, selectedPosition, onEventsClick, startOffset }: Props) {
  const { disableEvents } = useFeatures();
  const eventsAvailable = useEventsStore((state) => state.items.length > 0);
  const [rulerActive, setRulerActive] = useState(false);
  const cameraInitializedRef = useRef(false);
  const shownDeviceRef = useRef<ShownDevice>(null);

  const onMarkerClick = useCallback(
    (_: number, deviceId: number) => devicesActions.selectId(deviceId),
    [],
  );

  return (
    <MapView>
      {/* Before the cameras, which take the padding into account. */}
      <MapPadding start={startOffset} />
      <MapOverlay />
      <MapGeofence />
      <MapAccuracy positions={positions} />
      <MapLiveRoutes positions={positions} />
      <PoiMap />
      <MapPositionMarkers
        positions={positions}
        onMarkerClick={onMarkerClick}
        selectedPosition={selectedPosition}
        showStatus
        disabled={rulerActive}
      />
      <MapDefaultCamera positions={positions} initializedRef={cameraInitializedRef} />
      <MapSelectedDevice shownRef={shownDeviceRef} />
      <MapScale />
      <MapCurrentLocation />
      <MapGeocoder />
      <MapRuler positions={positions} active={rulerActive} onActiveChange={setRulerActive} />
      {!disableEvents && <MapNotification active={eventsAvailable} onClick={onEventsClick} />}
    </MapView>
  );
}
