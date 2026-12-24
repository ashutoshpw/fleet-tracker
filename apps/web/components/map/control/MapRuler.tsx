// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useEffectEvent, useState } from 'react';
import { createPortal } from 'react-dom';
import type { Feature } from 'geojson';
import { LngLat, type MapMouseEvent } from 'maplibre-gl';
import { RulerIcon } from 'lucide-react';
import { mapColors } from '@/lib/color';
import { useLocalization } from '@/lib/i18n/provider';
import { useAttributePreference } from '@/lib/preferences';
import type { Position } from '@/lib/types';
import { formatDistance } from '@/lib/util/formatter';
import type { Coordinate } from '@/store/session';
import { controlPosition, getMap } from '../core/map';
import { findFonts, toMapCoordinates } from '../core/map-util';
import { useMapLayer } from '../core/useMapLayer';
import { useMapControl } from './useMapControl';

/** Pixels within which a click counts as a click on a device. */
const snapDistance = 15;
const noPoints: Coordinate[] = [];

/** The length of a line in metres. */
export const measure = (points: readonly Coordinate[]): number =>
  points.slice(1).reduce((total, point, index) => {
    const previous = points[index] ?? point;
    return total + new LngLat(...previous).distanceTo(new LngLat(...point));
  }, 0);

interface Props {
  positions: readonly Position[];
  active: boolean;
  onActiveChange: (active: boolean) => void;
}

/** Measures a line that the user clicks on the map. */
export function MapRuler({ positions, active, onActiveChange }: Props) {
  const { t, direction } = useLocalization();
  const distanceUnit = useAttributePreference('distanceUnit');
  const container = useMapControl(controlPosition('top', 'end', direction));
  const [points, setPoints] = useState(noPoints);

  const addPoint = useEffectEvent((event: MapMouseEvent) => {
    const map = getMap();
    const near = positions
      .map((position) => toMapCoordinates(position.longitude, position.latitude))
      .find((place) => map.project(place).dist(event.point) < snapDistance);
    setPoints((previous) => [...previous, near ?? [event.lngLat.lng, event.lngLat.lat]]);
  });

  useEffect(() => {
    if (!active) {
      return undefined;
    }
    const map = getMap();
    const listener = (event: MapMouseEvent) => addPoint(event);
    map.on('click', listener);
    return () => {
      map.off('click', listener);
    };
  }, [active]);

  const label = points.length > 1 ? formatDistance(measure(points), distanceUnit, t) : undefined;
  const features: Feature[] = points.map((coordinates, index) => ({
    type: 'Feature',
    geometry: { type: 'Point', coordinates },
    properties: index === points.length - 1 && label ? { label } : {},
  }));
  if (points.length > 1) {
    features.push({
      type: 'Feature',
      geometry: { type: 'LineString', coordinates: points },
      properties: {},
    });
  }

  useMapLayer({
    layers: [
      {
        key: 'line',
        type: 'line',
        filter: ['==', '$type', 'LineString'],
        paint: { 'line-color': mapColors.geometry, 'line-width': 2 },
      },
      {
        key: 'point',
        type: 'circle',
        filter: ['==', '$type', 'Point'],
        paint: { 'circle-radius': 4, 'circle-color': mapColors.geometry },
      },
      {
        key: 'label',
        type: 'symbol',
        filter: ['has', 'label'],
        layout: {
          'text-field': ['get', 'label'],
          'text-font': findFonts(getMap()),
          'text-size': 12,
          'text-allow-overlap': true,
          'text-anchor': 'bottom',
          'text-offset': [0, -0.8],
        },
        paint: { 'text-halo-color': 'white', 'text-halo-width': 1 },
      },
    ],
    layersDeps: [],
    data: { type: 'FeatureCollection', features },
    dataDeps: [points, label],
  });

  return createPortal(
    <button
      type="button"
      aria-label={t('sharedDistance')}
      aria-pressed={active}
      title={t('sharedDistance')}
      className="fleet-map-button"
      onClick={() => {
        setPoints(noPoints);
        onActiveChange(!active);
      }}
    >
      <RulerIcon className="size-4.5" />
    </button>,
    container,
  );
}
