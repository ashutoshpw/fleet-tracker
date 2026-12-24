// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect } from 'react';
import { useLocalization } from '@/lib/i18n/provider';
import { getMap } from './core/map';

/** Keeps the map's centre and controls clear of a panel that covers its start side. */
export function MapPadding({ start }: { start: number }) {
  const { direction } = useLocalization();

  useEffect(() => {
    const map = getMap();
    const side = direction === 'rtl' ? 'right' : 'left';
    const corners = map
      .getContainer()
      .querySelectorAll<HTMLElement>(
        `.maplibregl-ctrl-top-${side}, .maplibregl-ctrl-bottom-${side}`,
      );
    corners.forEach((corner) => corner.style.setProperty('inset-inline-start', `${start}px`));
    map.setPadding({ top: 0, right: 0, bottom: 0, left: 0, [side]: start });
    return () => {
      corners.forEach((corner) => corner.style.removeProperty('inset-inline-start'));
      map.setPadding({ top: 0, right: 0, bottom: 0, left: 0 });
    };
  }, [start, direction]);

  return null;
}
