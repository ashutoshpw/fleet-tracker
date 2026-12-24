'use client';

import { useMemo } from 'react';
import { BottomMenu } from '@/components/common/BottomMenu';
import { MapView } from '@/components/map/core/MapView';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { MapScale } from '@/components/map/MapScale';
import { useDesktop } from '@/lib/hooks';
import { useFeatures } from '@/lib/permissions';
import { devicesActions, useSessionStore } from '@/store';

/** The live map. The device list, status card, filters and events are still to be built. */
export default function MainPage() {
  const desktop = useDesktop();
  const { disableTabs } = useFeatures();
  const positions = useSessionStore((state) => state.positions);
  const list = useMemo(() => Object.values(positions), [positions]);

  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1">
        <MapView>
          <MapGeofence />
          <MapPositionMarkers
            positions={list}
            showStatus
            onMarkerClick={(_, deviceId) => devicesActions.selectId(deviceId)}
          />
          <MapScale />
        </MapView>
      </div>
      {desktop && !disableTabs && <BottomMenu />}
    </div>
  );
}
