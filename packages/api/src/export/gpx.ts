// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { formatDouble } from '../json/writer';
import type { Position } from '../model/index';
import { element, escapeXml, XML_HEADER } from './xml';

/** Java's ISO_OFFSET_DATE_TIME in UTC: seconds always, milliseconds only when there are any. */
const isoTime = (date: Date) => date.toISOString().replace('.000Z', 'Z').replace(/(\.\d*[1-9])0+Z$/, '$1Z');

export function positionsGpx(name: string, positions: readonly Position[]): string {
  const track = positions.map((position) =>
    `<trkpt lat="${formatDouble(position.latitude)}" lon="${formatDouble(position.longitude)}">`
    + `<ele>${formatDouble(position.altitude)}</ele><time>${isoTime(position.fixTime!)}</time></trkpt>`);
  return `${XML_HEADER}<gpx version="1.0"><trk><name>${escapeXml(name)}</name>`
    + `${element('trkseg', track.join(''))}</trk></gpx>`;
}
