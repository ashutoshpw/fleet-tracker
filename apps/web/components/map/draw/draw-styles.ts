// Ported from Mapbox GL Draw (https://github.com/mapbox/mapbox-gl-draw), Copyright (c) Mapbox, ISC License. Modified: Fleet's colours, and rewritten in TypeScript.
import type { DrawOptions } from '@mapbox/mapbox-gl-draw';
import { mapColors } from '@/lib/color';

const inactiveColor = mapColors.geometry;
/** The shape that is being changed. */
const activeColor = '#e07a00';

type DrawStyles = NonNullable<DrawOptions['styles']>;

const round = { 'line-cap': 'round', 'line-join': 'round' } as const;

/** How shapes look while they are edited. The library fills in `active`, `meta` and `mode`. */
export const createDrawStyles = (fonts: string[]): DrawStyles => [
  {
    id: 'gl-draw-polygon-fill-inactive',
    type: 'fill',
    filter: ['all', ['==', 'active', 'false'], ['==', '$type', 'Polygon']],
    paint: {
      'fill-color': inactiveColor,
      'fill-outline-color': inactiveColor,
      'fill-opacity': 0.1,
    },
  },
  {
    id: 'gl-draw-polygon-fill-active',
    type: 'fill',
    filter: ['all', ['==', 'active', 'true'], ['==', '$type', 'Polygon']],
    paint: { 'fill-color': activeColor, 'fill-outline-color': activeColor, 'fill-opacity': 0.1 },
  },
  {
    id: 'gl-draw-midpoint',
    type: 'circle',
    filter: ['all', ['==', '$type', 'Point'], ['==', 'meta', 'midpoint']],
    paint: { 'circle-radius': 3, 'circle-color': activeColor },
  },
  {
    id: 'gl-draw-line-inactive',
    type: 'line',
    filter: ['all', ['==', 'active', 'false'], ['!=', '$type', 'Point']],
    layout: round,
    paint: { 'line-color': inactiveColor, 'line-width': 2 },
  },
  {
    id: 'gl-draw-line-active',
    type: 'line',
    filter: ['all', ['==', 'active', 'true'], ['!=', '$type', 'Point']],
    layout: round,
    paint: { 'line-color': activeColor, 'line-dasharray': [0.2, 2], 'line-width': 2 },
  },
  {
    id: 'gl-draw-vertex-stroke',
    type: 'circle',
    filter: ['all', ['==', '$type', 'Point'], ['==', 'meta', 'vertex']],
    paint: {
      'circle-radius': ['case', ['==', ['get', 'active'], 'true'], 7, 5],
      'circle-color': '#fff',
    },
  },
  {
    id: 'gl-draw-vertex',
    type: 'circle',
    filter: ['all', ['==', '$type', 'Point'], ['==', 'meta', 'vertex']],
    paint: {
      'circle-radius': ['case', ['==', ['get', 'active'], 'true'], 5, 3],
      'circle-color': activeColor,
    },
  },
  {
    id: 'gl-draw-title',
    type: 'symbol',
    filter: ['has', 'user_name'],
    layout: { 'text-field': '{user_name}', 'text-font': fonts, 'text-size': 12 },
    paint: { 'text-halo-color': 'white', 'text-halo-width': 1 },
  },
];
