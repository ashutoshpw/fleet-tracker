// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { createPortal } from 'react-dom';
import { useLocalization } from '@/lib/i18n/provider';
import { useAttributePreference } from '@/lib/preferences';
import type { Position } from '@/lib/types';
import { interpolateTurbo } from '@/lib/util/colors';
import { speedFromKnots, speedUnitString } from '@/lib/util/converter';
import { controlPosition } from '../core/map';
import { useMapControl } from './useMapControl';

const gradientStops = Array.from(
  { length: 10 },
  (_, index) => `rgb(${interpolateTurbo(index / 9).join(', ')})`,
).join(', ');

/** Explains the colours of a route: from its lowest to its highest speed. */
export function MapSpeedLegend({ positions }: { positions: readonly Position[] }) {
  const { t, direction } = useLocalization();
  const speedUnit = useAttributePreference('speedUnit');
  const container = useMapControl(
    controlPosition('bottom', 'start', direction),
    'maplibregl-ctrl maplibregl-ctrl-scale',
  );

  const speeds = positions.map((position) => position.speed);
  const min = speeds.reduce((a, b) => Math.min(a, b), Infinity);
  const max = speeds.reduce((a, b) => Math.max(a, b), 0);
  if (!max) {
    return null;
  }
  const show = (speed: number) => Math.round(speedFromKnots(speed, speedUnit));

  return createPortal(
    <>
      <div
        className="h-2.5"
        style={{ background: `linear-gradient(to right, ${gradientStops})` }}
      />
      <span>
        {show(min)} - {show(max)} {speedUnitString(speedUnit, t)}
      </span>
    </>,
    container,
  );
}
