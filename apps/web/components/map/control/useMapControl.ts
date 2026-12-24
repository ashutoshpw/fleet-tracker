// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useEffect, useState } from 'react';
import type { ControlPosition } from 'maplibre-gl';
import { getMap } from '../core/map';

/**
 * Adds an empty control to the map and returns its element. Render into it with `createPortal`.
 */
export const useMapControl = (
  position: ControlPosition,
  className = 'maplibregl-ctrl maplibregl-ctrl-group',
): HTMLElement => {
  const [container] = useState(() => {
    const element = document.createElement('div');
    element.className = className;
    return element;
  });

  useEffect(() => {
    const control = { onAdd: () => container, onRemove: () => container.remove() };
    const map = getMap();
    map.addControl(control, position);
    return () => {
      map.removeControl(control);
    };
  }, [container, position]);

  return container;
};
