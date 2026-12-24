// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { ReactNode } from 'react';
import { MapGeocoder } from '@/components/map/control/MapGeocoder';
import { MapView } from '@/components/map/core/MapView';
import { MapCurrentLocation } from '@/components/map/MapCurrentLocation';
import { MapScale } from '@/components/map/MapScale';
import { BackHeader } from './BackHeader';

interface Props {
  title: string;
  /** Buttons at the end of the title bar. */
  actions?: ReactNode;
  /** The panel next to the map. On phones it is below the map. */
  list: ReactNode;
  /** Map layers and controls. */
  children: ReactNode;
}

/** A map with a panel for a list or a form. */
export function MapListLayout({ title, actions, list, children }: Props) {
  return (
    <div className="flex h-full flex-col-reverse overflow-hidden sm:flex-row">
      <div className="flex h-65 shrink-0 flex-col border-t bg-card sm:h-auto sm:w-80 sm:border-e sm:border-t-0 lg:w-90">
        <BackHeader title={title}>{actions}</BackHeader>
        <div className="min-h-0 flex-1 overflow-y-auto">{list}</div>
      </div>
      <div className="isolate min-h-0 min-w-0 flex-1">
        <MapView>
          {children}
          <MapScale />
          <MapCurrentLocation />
          <MapGeocoder />
        </MapView>
      </div>
    </div>
  );
}
