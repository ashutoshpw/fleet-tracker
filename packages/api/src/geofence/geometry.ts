// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Copyright 2016 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { ApiException, IllegalArgumentException } from '../errors';
import { getNumber } from '../json/attributes';
import type { Geofence } from '../model/index';
import { distance, distanceToLine, latitudeDelta, longitudeDelta, segmentsIntersect } from './distance';

type Point = readonly [latitude: number, longitude: number];

export interface Geometry {
  containsPoint(latitude: number, longitude: number): boolean;
  intersectsSegment(latitude1: number, longitude1: number, latitude2: number, longitude2: number): boolean;
}

function parseError(message: string): ApiException {
  return new ApiException('java.lang.RuntimeException', `java.text.ParseException: ${message}`);
}

function toNumber(text: string): number {
  const value = Number(text);
  if (text.trim() === '' || Number.isNaN(value)) {
    throw parseError(`${text} is not a double`);
  }
  return value;
}

function parsePoints(content: string, minimum: number): Point[] {
  if (content === '') throw parseError('No content');
  const parts = content.split(',');
  if (parts.length < minimum) throw parseError('Not valid content');
  return parts.map((part) => {
    const tokens = part.trim().split(/\s/);
    if (tokens.length !== 2) throw parseError(`Here must be two coordinates: ${part}`);
    return [toNumber(tokens[0]!), toNumber(tokens[1]!)];
  });
}

interface Bounds {
  min: Point;
  max: Point;
}

function boundsOf(points: readonly Point[], padding: number): Bounds {
  const latitudes = points.map(([latitude]) => latitude);
  const longitudes = points.map(([, longitude]) => longitude);
  const min: Point = [Math.min(...latitudes), Math.min(...longitudes)];
  const max: Point = [Math.max(...latitudes), Math.max(...longitudes)];
  if (padding <= 0) return { min, max };
  const latitude = latitudeDelta(padding);
  const longitude = Math.max(longitudeDelta(padding, min[0]), longitudeDelta(padding, max[0]));
  return { min: [min[0] - latitude, min[1] - longitude], max: [max[0] + latitude, max[1] + longitude] };
}

/** Quick test against the bounding box. It is skipped for shapes that cross longitude zero, as in Traccar. */
function touchesBounds({ min, max }: Bounds, a: Point, b: Point): boolean {
  if (min[1] >= 0 || max[1] < 0) {
    if (Math.max(a[0], b[0]) < min[0] || Math.min(a[0], b[0]) > max[0]) return false;
    if (Math.max(a[1], b[1]) < min[1] || Math.min(a[1], b[1]) > max[1]) return false;
  }
  return true;
}

function bounded(
  bounds: Bounds, containsPoint: (point: Point) => boolean, intersectsSegment: (a: Point, b: Point) => boolean,
): Geometry {
  return {
    containsPoint: (latitude, longitude) => {
      const point: Point = [latitude, longitude];
      return touchesBounds(bounds, point, point) && containsPoint(point);
    },
    intersectsSegment: (latitude1, longitude1, latitude2, longitude2) => {
      const a: Point = [latitude1, longitude1];
      const b: Point = [latitude2, longitude2];
      return touchesBounds(bounds, a, b) && intersectsSegment(a, b);
    },
  };
}

function crossesEdges(points: readonly Point[], closed: boolean, a: Point, b: Point): boolean {
  return points.some((point, index) => {
    const previous = index > 0 ? points[index - 1] : closed ? points[points.length - 1] : undefined;
    return previous !== undefined && segmentsIntersect(a, b, previous, point);
  });
}

function circle(area: string): Geometry {
  const content = area.slice(area.indexOf('(') + 1, area.indexOf(')'));
  if (content === '') throw parseError('No content');
  const parts = content.split(',');
  if (parts.length !== 2) throw parseError('Not valid content');
  const center = parts[0]!.split(/\s/);
  if (center.length !== 2) throw parseError('Too much or less coordinates');
  const latitude = toNumber(center[0]!);
  const longitude = toNumber(center[1]!);
  const radius = toNumber(parts[1]!);
  return bounded(
    { min: [latitude - radius, longitude - radius], max: [latitude + radius, longitude + radius] },
    (point) => distance(latitude, longitude, point[0], point[1]) <= radius,
    (a, b) => distanceToLine(latitude, longitude, a[0], a[1], b[0], b[1]) <= radius,
  );
}

function polygon(area: string): Geometry {
  const points = parsePoints(area.slice(area.indexOf('((') + 2, area.indexOf('))')), 3);
  const crossesDateLine = points.some(([, longitude]) => longitude > 90)
    && points.some(([, longitude]) => longitude < -90);
  const normalize = (longitude: number) => (crossesDateLine && longitude < -90 ? longitude + 360 : longitude);

  // Each edge as latitude = longitude * slope + offset.
  const edges = points.map((point, index) => {
    const previous = points[(index + points.length - 1) % points.length]!;
    const x = normalize(point[1]);
    const previousX = normalize(previous[1]);
    if (previousX === x) return { x, previousX, offset: point[1], slope: 0 };
    return {
      x,
      previousX,
      offset: point[0] - (x * previous[0]) / (previousX - x) + (x * point[0]) / (previousX - x),
      slope: (previous[0] - point[0]) / (previousX - x),
    };
  });

  const contains = (point: Point) => {
    const longitude = normalize(point[1]);
    let inside = false;
    for (const { x, previousX, offset, slope } of edges) {
      if (((x < longitude && previousX >= longitude) || (previousX < longitude && x >= longitude))
          && longitude * slope + offset < point[0]) {
        inside = !inside;
      }
    }
    return inside;
  };
  return bounded(boundsOf(points, 0), contains, (a, b) => crossesEdges(points, true, a, b) || contains(a));
}

function polyline(area: string, width: number): Geometry {
  const points = parsePoints(area.slice(area.indexOf('(') + 1, area.indexOf(')')), 2);
  return bounded(
    boundsOf(points, width),
    (point) => points.slice(1).some((end, index) => {
      const start = points[index]!;
      return distanceToLine(point[0], point[1], start[0], start[1], end[0], end[1]) <= width;
    }),
    (a, b) => crossesEdges(points, false, a, b),
  );
}

export function geofenceGeometry(geofence: Geofence): Geometry {
  const area = geofence.area ?? '';
  if (area.startsWith('CIRCLE')) return circle(area);
  if (area.startsWith('POLYGON')) return polygon(area);
  if (area.startsWith('LINESTRING')) return polyline(area, getNumber(geofence.attributes, 'polylineDistance', 25));
  throw new IllegalArgumentException('Unknown geometry type');
}

interface Location {
  latitude: number;
  longitude: number;
  altitude: number;
}

/** A test for positions inside a geofence, with its floor and ceiling in metres. */
export function positionFilter(geofence: Geofence): (position: Location) => boolean {
  const floor = getNumber(geofence.attributes, 'floor');
  const ceiling = getNumber(geofence.attributes, 'ceiling');
  let geometry: Geometry | undefined;
  return ({ latitude, longitude, altitude }) => {
    if (floor !== 0 && altitude < floor) return false;
    if (ceiling !== 0 && altitude > ceiling) return false;
    geometry ??= geofenceGeometry(geofence);
    return geometry.containsPoint(latitude, longitude);
  };
}
