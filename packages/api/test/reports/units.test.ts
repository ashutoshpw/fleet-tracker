import { describe, expect, test } from 'bun:test';
import { setDouble } from '../../src/json/attributes';
import { formatDay, formatFixed, formatTime, javaText } from '../../src/reports/excel/format';
import { wantsExcel } from '../../src/reports/index';
import { dailyPeriods } from '../../src/reports/queries';
import { TimeZone } from '../../src/reports/time-zone';
import vectors from './java-format.json';

describe('time zones', () => {
  const days = (zone: string, from: string, to: string) =>
    [...dailyPeriods(new TimeZone(zone), new Date(from), new Date(to))].map(([, end]) => end.toISOString().slice(0, 16));

  test('days are 23 or 25 hours long when the clock changes', () => {
    expect(days('America/New_York', '2026-03-07T12:00:00Z', '2026-03-10T00:00:00Z'))
      .toEqual(['2026-03-08T05:00', '2026-03-09T04:00', '2026-03-10T00:00']);
    expect(days('Europe/London', '2025-10-25T12:00:00Z', '2025-10-27T12:00:00Z'))
      .toEqual(['2025-10-25T23:00', '2025-10-27T00:00', '2025-10-27T12:00']);
  });

  test('a midnight that is skipped moves forward', () => {
    // Clocks in Beirut go from 00:00 to 01:00 on this day.
    const zone = new TimeZone('Asia/Beirut');
    expect(new Date(zone.startOfDay(Date.parse('2026-03-29T09:00:00Z'))).toISOString()).toBe('2026-03-28T22:00:00.000Z');
  });

  test('a period within one day is not split, nor one that ends before it starts', () => {
    expect(days('UTC', '2026-01-01T01:00:00Z', '2026-01-01T02:00:00Z')).toEqual(['2026-01-01T02:00']);
    expect(days('UTC', '2026-01-02T01:00:00Z', '2026-01-01T02:00:00Z')).toEqual(['2026-01-01T02:00']);
  });
});

describe('texts in workbooks', () => {
  test('numbers are rounded like Java does it', () => {
    for (const [value, one, six] of vectors as [number, string, string][]) {
      expect([value, formatFixed(value, 1), formatFixed(value, 6)]).toEqual([value, one, six]);
    }
    expect(vectors.length).toBeGreaterThan(500);
  });

  test('dates have the year of their week, as in the templates of Traccar', () => {
    const utc = new TimeZone('UTC');
    expect(formatDay(new Date('2025-12-27T23:59:59Z'), utc)).toBe('2025-12-27');
    expect(formatTime(new Date('2025-12-28T00:00:00Z'), utc)).toBe('2026-12-28 00:00:00');
    expect(formatTime(new Date('2026-01-01T20:04:05Z'), new TimeZone('Asia/Kolkata'))).toBe('2026-01-02 01:34:05');
    expect(formatTime(null, utc)).toBeNull();
  });

  test('attributes read like a Java map', () => {
    const attributes: Record<string, unknown> = { alarm: 'sos', list: [1, true], inner: { a: null }, big: 12_000_000 };
    setDouble(attributes, 'speed', 5);
    expect(javaText(attributes)).toBe('{alarm=sos, list=[1, true], inner={a=null}, big=12000000, speed=5.0}');
  });
});

test('the Accept header chooses between JSON and Excel', () => {
  const excel = 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet';
  for (const accept of [null, '*/*', 'application/json, */*', `application/json, ${excel}`, `${excel};q=0.5, application/json`]) {
    expect([accept, wantsExcel(accept)]).toEqual([accept, false]);
  }
  for (const accept of [excel, `${excel}, application/json`, `application/json;q=0.5, ${excel}`, `${excel}, */*`]) {
    expect([accept, wantsExcel(accept)]).toEqual([accept, true]);
  }
});
