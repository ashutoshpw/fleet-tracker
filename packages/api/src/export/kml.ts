// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { formatDouble } from '../json/writer';
import type { Point, Position } from '../model/index';
import { element, escapeXml, XML_HEADER } from './xml';

const kml = (content: string) =>
  `${XML_HEADER}<kml xmlns="http://www.opengis.net/kml/2.2">${element('Document', content)}</kml>`;

const minute = (date: Date) => date.toISOString().slice(0, 16).replace('T', ' ');

/** A device's track as one line. */
export function positionsKml(name: string, positions: readonly Position[], from: Date, to: Date): string {
  const coordinates = positions
    .map(({ longitude, latitude, altitude }) => [longitude, latitude, altitude].map((n) => n.toFixed(6)).join(','))
    .join(' ');
  return kml(`<name>${escapeXml(name)}</name>`
    + `<Placemark><name>${minute(from)} - ${minute(to)}</name>`
    + '<LineString><extrude>1</extrude><tessellate>1</tessellate><altitudeMode>absolute</altitudeMode>'
    + `${element('coordinates', coordinates)}</LineString></Placemark>`);
}

/** Points of interest as placemarks. */
export function pointsKml(points: readonly Point[]): string {
  return kml(points.map((point) => `<Placemark id="point-${point.id}"><name>${escapeXml(point.name ?? '')}</name>`
    + (point.description !== null ? `<description>${escapeXml(point.description)}</description>` : '')
    + `<Point><coordinates>${formatDouble(point.longitude)},${formatDouble(point.latitude)}</coordinates></Point>`
    + '</Placemark>').join(''));
}
