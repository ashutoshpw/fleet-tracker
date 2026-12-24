// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2022 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { isDouble } from '../json/attributes';
import { formatDouble, writeValue } from '../json/writer';
import { Position } from '../model/index';
import { dateTimeFormatter } from '../user-settings';

const COLUMNS = [
  'id', 'deviceId', 'protocol', 'serverTime', 'deviceTime', 'fixTime', 'valid', 'latitude', 'longitude', 'altitude',
  'speed', 'course', 'address', 'accuracy',
] as const;

const quote = (text: string) => (/[",\r\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text);

/** Text that a spreadsheet would run as a formula is left out. */
function formatText(text: string): string {
  const trimmed = text.trim();
  return /^[=+\-@]/.test(trimmed) ? '' : quote(trimmed);
}

function formatAttribute(position: Position, key: string): string {
  const value = position.attributes[key];
  if (value == null) return '';
  return typeof value === 'string' ? formatText(value) : quote(writeValue(value, isDouble(position.attributes, key)));
}

export function positionsCsv(positions: readonly Position[], timeZone: string): string {
  const formatDate = dateTimeFormatter(timeZone);
  const attributes = [...new Set(positions.flatMap((position) => Object.keys(position.attributes)))];
  const lines = positions.map((position) => [
    ...COLUMNS.map((column) => {
      const value = position[column];
      if (value === null) return '';
      if (value instanceof Date) return formatDate(value);
      if (typeof value === 'string') return formatText(value);
      return Position.fields[column].kind === 'double' ? formatDouble(value as number) : String(value);
    }),
    ...attributes.map((key) => formatAttribute(position, key)),
  ].join(','));
  return [[...COLUMNS, ...attributes.map(formatText)].join(','), ...lines].map((line) => `${line}\n`).join('');
}
