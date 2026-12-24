// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2014 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.

const EQUATORIAL_EARTH_RADIUS = 6378137;
const DEG_TO_RAD = Math.PI / 180;

/** Metres between two points. */
export function distance(lat1: number, lon1: number, lat2: number, lon2: number): number {
  const sinLat = Math.sin(((lat2 - lat1) * DEG_TO_RAD) / 2);
  const sinLon = Math.sin(((lon2 - lon1) * DEG_TO_RAD) / 2);
  const a = sinLat * sinLat + Math.cos(lat1 * DEG_TO_RAD) * Math.cos(lat2 * DEG_TO_RAD) * sinLon * sinLon;
  return EQUATORIAL_EARTH_RADIUS * 2 * Math.atan2(Math.sqrt(a), Math.sqrt(1 - a));
}

/** Metres between a point and a line segment. */
export function distanceToLine(
  pointLat: number, pointLon: number, lat1: number, lon1: number, lat2: number, lon2: number,
): number {
  const d0 = distance(pointLat, pointLon, lat1, lon1);
  const d1 = distance(lat1, lon1, lat2, lon2);
  const d2 = distance(lat2, lon2, pointLat, pointLon);
  if (d0 * d0 > d1 * d1 + d2 * d2) return d2;
  if (d2 * d2 > d1 * d1 + d0 * d0) return d0;
  const half = (d0 + d1 + d2) * 0.5;
  return (2 * Math.sqrt(half * (half - d0) * (half - d1) * (half - d2))) / d1;
}

const METRES_PER_DEGREE = 111_320;

/** Degrees of latitude for a length in metres. */
export const latitudeDelta = (metres: number): number => metres / METRES_PER_DEGREE;

/** Degrees of longitude for a length in metres at a latitude. */
export const longitudeDelta = (metres: number, latitude: number): number =>
  metres / (METRES_PER_DEGREE * Math.cos(latitude * DEG_TO_RAD));

type Point = readonly [number, number];

const direction = (a: Point, b: Point, c: Point) => (c[0] - a[0]) * (b[1] - a[1]) - (c[1] - a[1]) * (b[0] - a[0]);

const onSegment = (a: Point, b: Point, p: Point) =>
  Math.min(a[0], b[0]) <= p[0] && p[0] <= Math.max(a[0], b[0])
  && Math.min(a[1], b[1]) <= p[1] && p[1] <= Math.max(a[1], b[1]);

/** Whether two segments share a point, on a flat map. */
export function segmentsIntersect(a1: Point, a2: Point, b1: Point, b2: Point): boolean {
  const d1 = direction(b1, b2, a1);
  const d2 = direction(b1, b2, a2);
  const d3 = direction(a1, a2, b1);
  const d4 = direction(a1, a2, b2);
  if (((d1 > 0 && d2 < 0) || (d1 < 0 && d2 > 0)) && ((d3 > 0 && d4 < 0) || (d3 < 0 && d4 > 0))) {
    return true;
  }
  return (d1 === 0 && onSegment(b1, b2, a1)) || (d2 === 0 && onSegment(b1, b2, a2))
    || (d3 === 0 && onSegment(a1, a2, b1)) || (d4 === 0 && onSegment(a1, a2, b2));
}
