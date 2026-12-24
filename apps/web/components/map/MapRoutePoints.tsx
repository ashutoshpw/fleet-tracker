// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useRef } from 'react';
import type { MapLayerMouseEvent } from 'maplibre-gl';
import type { Position } from '@/lib/types';
import { getSpeedColor } from '@/lib/util/colors';
import { MapSpeedLegend } from './control/MapSpeedLegend';
import { getMap } from './core/map';
import { findFonts, toMapCoordinates } from './core/map-util';
import { useMapLayer } from './core/useMapLayer';
import { hidePointer, showPointer } from './MapMarkers';

interface Props {
  positions: readonly Position[];
  onClick?: (positionId: number, index: number) => void;
  showSpeedControl?: boolean;
}

/** An arrow for each position of a route, in the colour of its speed. */
export function MapRoutePoints({ positions, onClick, showSpeedControl }: Props) {
  const onClickRef = useRef(onClick);
  useEffect(() => {
    onClickRef.current = onClick;
  });

  const onPointClick = (event: MapLayerMouseEvent) => {
    event.preventDefault();
    const properties = event.features?.[0]?.properties;
    if (properties) {
      onClickRef.current?.(Number(properties.id), Number(properties.index));
    }
  };

  const minSpeed = positions.reduce((min, it) => Math.min(min, it.speed), Infinity);
  const maxSpeed = positions.reduce((max, it) => Math.max(max, it.speed), -Infinity);

  useMapLayer({
    layers: [
      {
        type: 'symbol',
        paint: { 'text-color': ['get', 'color'] },
        layout: {
          'text-font': findFonts(getMap()),
          'text-size': 12,
          'text-field': '▲',
          'text-allow-overlap': true,
          'text-rotate': ['get', 'rotation'],
        },
        on: { mouseenter: showPointer, mouseleave: hidePointer, click: onPointClick },
      },
    ],
    layersDeps: [],
    data: {
      type: 'FeatureCollection',
      features: positions.map((position, index) => ({
        type: 'Feature',
        geometry: {
          type: 'Point',
          coordinates: toMapCoordinates(position.longitude, position.latitude),
        },
        properties: {
          index,
          id: position.id,
          rotation: position.course,
          color: getSpeedColor(position.speed, minSpeed, maxSpeed),
        },
      })),
    },
    dataDeps: [positions],
  });

  return showSpeedControl ? <MapSpeedLegend positions={positions} /> : null;
}
