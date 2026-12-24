// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useMemo, useState } from 'react';
import { BackHeader } from '@/components/common/BackHeader';
import { StatusCard } from '@/components/common/StatusCard';
import { MapView } from '@/components/map/core/MapView';
import { MapCamera } from '@/components/map/MapCamera';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { MapScale } from '@/components/map/MapScale';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { useItemId } from '@/lib/navigation';
import type { FleetEvent } from '@/lib/types';
import { formatEventTitle } from '@/lib/util/formatter';
import { usePosition } from './usePosition';

/** Where an event happened. */
export default function EventPage() {
  const t = useTranslation();
  const id = useItemId();
  const [event, setEvent] = useState<FleetEvent>();
  const [showCard, setShowCard] = useState(false);
  const position = usePosition(event?.positionId);
  const positions = useMemo(() => (position ? [position] : []), [position]);

  useAsyncTask(
    async ({ signal }) => {
      if (id) {
        setEvent(await api.event(id, signal));
      }
    },
    [id],
  );

  return (
    <div className="flex h-full flex-col">
      <BackHeader title={event && formatEventTitle(t, event)} backTo="/" />
      <div className="relative isolate min-h-0 flex-1 overflow-hidden">
        <MapView>
          <MapGeofence />
          <MapPositionMarkers
            positions={positions}
            onMarkerClick={() => setShowCard(true)}
            titleField="fixTime"
          />
          <MapScale />
          {position && <MapCamera latitude={position.latitude} longitude={position.longitude} />}
        </MapView>
        {position && showCard && (
          <StatusCard
            deviceId={position.deviceId}
            position={position}
            onClose={() => setShowCard(false)}
            disableActions
          />
        )}
      </div>
    </div>
  );
}
