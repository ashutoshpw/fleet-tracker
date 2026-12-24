// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useId, useMemo } from 'react';
import { useAttributePreference } from '@/lib/preferences';
import { getMap } from '../core/map';
import { layerTitle } from '../core/useMapLayer';
import { useMapOverlays, type MapOverlayDefinition } from './useMapOverlays';

function OverlayLayer({ overlay }: { overlay: MapOverlayDefinition }) {
  const id = useId();

  useEffect(() => {
    const map = getMap();
    map.addSource(id, overlay.source);
    map.addLayer({ id, type: 'raster', source: id, metadata: layerTitle(overlay.title) });
    return () => {
      // A change of the map style has removed them already.
      if (map.getLayer(id)) {
        map.removeLayer(id);
      }
      if (map.getSource(id)) {
        map.removeSource(id);
      }
    };
  }, [id, overlay]);

  return null;
}

/** The overlays that the user has chosen, such as traffic or weather. Put it before other layers. */
export function MapOverlay() {
  const overlays = useMapOverlays();
  const selected = useAttributePreference('selectedMapOverlay');

  const active = useMemo(() => {
    const ids = selected?.split(',') ?? [];
    return overlays.filter((overlay) => overlay.available && ids.includes(overlay.id));
  }, [overlays, selected]);

  return active.map((overlay) => <OverlayLayer key={overlay.id} overlay={overlay} />);
}
