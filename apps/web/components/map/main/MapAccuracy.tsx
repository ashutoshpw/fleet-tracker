// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useMemo } from 'react';
import circle from '@turf/circle';
import { mapColors } from '@/lib/color';
import { useTranslation } from '@/lib/i18n/provider';
import type { Position } from '@/lib/types';
import { toMapCoordinates } from '../core/map-util';
import { layerTitle, useMapLayer } from '../core/useMapLayer';

/** A circle around each position that says how precise it is. */
export function MapAccuracy({ positions }: { positions: readonly Position[] }) {
  const t = useTranslation();

  const features = useMemo(
    () =>
      positions
        .filter((position) => position.accuracy > 0)
        .map((position) =>
          circle(toMapCoordinates(position.longitude, position.latitude), position.accuracy, {
            units: 'meters',
          }),
        ),
    [positions],
  );

  useMapLayer({
    layers: [
      {
        type: 'fill',
        metadata: layerTitle(t('positionAccuracy')),
        paint: {
          'fill-color': mapColors.geometry,
          'fill-outline-color': mapColors.geometry,
          'fill-opacity': 0.25,
        },
      },
    ],
    layersDeps: [t],
    data: { type: 'FeatureCollection', features },
    dataDeps: [features],
  });

  return null;
}
