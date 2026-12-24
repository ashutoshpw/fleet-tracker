// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import circle from '@turf/circle';
import gcoord from 'gcoord';
import type { Feature, Geometry, Position as GeoPosition } from 'geojson';
import type { Map as MapLibreMap } from 'maplibre-gl';
import { parse, stringify, type GeoJSONGeometry } from 'wellknown';
import { mapColors } from '@/lib/color';
import type { Geofence } from '@/lib/types';
import type { Coordinate } from '@/store/session';
import { useMapStore } from './map';

const isShifted = () => useMapStore.getState().coordinateSystem === 'gcj02';

/** Converts a stored place to the grid of the current map style. */
export const toMapCoordinates = (longitude: number, latitude: number): Coordinate =>
  isShifted()
    ? gcoord.transform([longitude, latitude], gcoord.WGS84, gcoord.GCJ02)
    : [longitude, latitude];

/** Converts a place on the map to the one that is stored. */
export const fromMapCoordinates = (longitude: number, latitude: number): Coordinate =>
  isShifted()
    ? gcoord.transform([longitude, latitude], gcoord.GCJ02, gcoord.WGS84)
    : [longitude, latitude];

/** A coordinate, which may have a height as its third number. */
const isPair = (value: unknown[]): value is [number, number] =>
  typeof value[0] === 'number' && typeof value[1] === 'number';

const mapPairs = (value: unknown, change: (pair: [number, number]) => GeoPosition): unknown => {
  if (!Array.isArray(value)) {
    return value;
  }
  return isPair(value) ? change(value) : value.map((it) => mapPairs(it, change));
};

/** Applies a function to every coordinate pair of a geometry. */
const mapGeometry = <G extends Geometry>(
  geometry: G,
  change: (pair: [number, number]) => GeoPosition,
): G =>
  'coordinates' in geometry
    ? ({ ...geometry, coordinates: mapPairs(geometry.coordinates, change) } as G)
    : geometry;

/** Converts a geometry in WGS 84 to the grid of the current map style. */
export const toMapGeometry = <G extends Geometry>(geometry: G): G =>
  isShifted()
    ? mapGeometry(geometry, ([longitude, latitude]) => toMapCoordinates(longitude, latitude))
    : geometry;

/** Traccar stores areas with the latitude first, GeoJSON has the longitude first. */
export const reverseCoordinates = <G extends Geometry>(geometry: G): G =>
  mapGeometry(geometry, ([first, second]) => [second, first]);

const circlePattern = /CIRCLE\s*\(\s*(\S+)\s+([^\s,]+)\s*,\s*([^\s)]+)\s*\)/i;

/** Reads a stored area: WKT, or Traccar's own `CIRCLE (latitude longitude, radius)`. */
export const areaToGeometry = (area: string): Geometry | null => {
  const match = circlePattern.exec(area);
  if (match) {
    const [latitude, longitude, radius] = match.slice(1).map(Number) as [number, number, number];
    const center = toMapCoordinates(longitude, latitude);
    return circle(center, radius, { steps: 32, units: 'meters' }).geometry;
  }
  const geometry = parse(area) as Geometry | null;
  return geometry && toMapGeometry(reverseCoordinates(geometry));
};

/** The opposite of `areaToGeometry`, for a shape that was drawn on the map. */
export const geometryToArea = (geometry: Geometry): string => {
  const stored = mapGeometry(geometry, ([longitude, latitude]) =>
    fromMapCoordinates(longitude, latitude),
  );
  return stringify(reverseCoordinates(stored) as GeoJSONGeometry);
};

/** Returns null for an area that cannot be read, so that one bad geofence does not hide the rest. */
export const geofenceToFeature = (geofence: Geofence): Feature | null => {
  const geometry = areaToGeometry(geofence.area);
  return (
    geometry && {
      id: geofence.id,
      type: 'Feature',
      geometry,
      properties: {
        name: geofence.name,
        color: geofence.attributes.color || mapColors.geometry,
        width: geofence.attributes.mapLineWidth || 2,
        opacity: geofence.attributes.mapLineOpacity || 1,
      },
    }
  );
};

/** Fonts that the current style can load for labels. */
export const findFonts = (map: MapLibreMap): string[] => {
  const glyphs = map.getStyle()?.glyphs ?? '';
  if (typeof glyphs === 'string' && glyphs.startsWith('https://tiles.openfreemap.org')) {
    return ['Noto Sans Regular'];
  }
  if (typeof glyphs === 'string' && glyphs.startsWith('https://api.os.uk')) {
    return ['Source Sans Pro Regular'];
  }
  return ['Open Sans Regular', 'Arial Unicode MS Regular'];
};
