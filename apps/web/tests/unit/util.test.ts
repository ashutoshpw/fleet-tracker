import { describe, expect, test } from 'bun:test';
import dayjs from 'dayjs';
import { summarizeMessage } from '@/components/app/MessageHandler';
import { mergeNotificationTokens } from '@/components/app/NativeController';
import { toggleValue } from '@/components/common/SelectField';
import { buildReportLink } from '@/components/reports/ReportsMenu';
import { buildQuery } from '@/lib/api';
import { readableTextColor } from '@/lib/color';
import { takePostLogin } from '@/lib/post-login';
import * as units from '@/lib/util/attribute-units';
import { getSpeedColor } from '@/lib/util/colors';
import { deviceEquality } from '@/lib/util/device-equality';
import { createExcel, sheetName } from '@/lib/util/export-excel';
import { mediaUrl } from '@/lib/util/media-url';
import { getPeriodRange, isValidRange, shiftRange } from '@/lib/util/report-period';
import { prefixString, unprefixString } from '@/lib/util/string-utils';
import { device } from '../support/fixtures';

describe('attribute units', () => {
  const user = { speedUnit: 'kmh', distanceUnit: 'km' };

  test('convert to the unit of the user and back', () => {
    expect(units.attributeFromRaw(50, 'speed', user)).toBe(92.6);
    expect(units.attributeToRaw(92.6, 'speed', user)).toBeCloseTo(50);
    expect(units.attributeFromRaw(7200000, 'hours', user)).toBe(2);
    expect(units.attributeFromRaw(12, 'voltage', user)).toBe(12);
    expect(units.attributeFromRaw(null, 'speed', user)).toBeNull();
    expect(units.attributeFromRaw('x', undefined, user)).toBe('x');
  });

  test('have a name', () => {
    expect(units.attributeUnitString('speed', user, (key) => key)).toBe('sharedKmh');
    expect(units.attributeUnitString('percentage', user, (key) => key)).toBe('%');
    expect(units.attributeUnitString(undefined, user, (key) => key)).toBeUndefined();
  });

  test('are rounded for reading', () => {
    expect(units.formatAttributeNumber(1234, 'distance', user)).toBe('1.23');
    expect(units.formatAttributeNumber(5, undefined, user)).toBe(5);
  });
});

describe('report periods', () => {
  test('cover the current day', () => {
    const [from, to] = getPeriodRange('day', dayjs('2026-05-06T12:00:00'));
    expect(dayjs(from).format('YYYY-MM-DDTHH:mm')).toBe('2026-05-06T00:00');
    expect(dayjs(to).format('YYYY-MM-DDTHH:mm')).toBe('2026-05-06T23:59');
  });

  test('move by whole months', () => {
    const january = getPeriodRange('month', dayjs('2026-01-31T12:00:00'));
    const [from, to] = shiftRange('month', january, 1);
    expect(dayjs(from).format('YYYY-MM-DD')).toBe('2026-02-01');
    expect(dayjs(to).format('YYYY-MM-DD')).toBe('2026-02-28');
  });

  test('move a custom range by its length', () => {
    expect(shiftRange('custom', ['2026-01-01T00:00:00Z', '2026-01-01T02:00:00Z'], -1)).toEqual([
      '2025-12-31T22:00:00.000Z',
      '2026-01-01T00:00:00.000Z',
    ]);
  });

  test('know an impossible range', () => {
    expect(isValidRange(['2026-01-02', '2026-01-01'])).toBe(false);
    expect(isValidRange(['', '2026-01-01'])).toBe(false);
  });
});

describe('small helpers', () => {
  test('strings', () => {
    expect(prefixString('event', 'deviceOnline')).toBe('eventDeviceOnline');
    expect(unprefixString('event', 'eventDeviceOnline')).toBe('deviceOnline');
  });

  test('query strings repeat lists and leave out empty values', () => {
    expect(buildQuery({ deviceId: [1, 2], keyword: undefined, all: true })).toBe(
      'deviceId=1&deviceId=2&all=true',
    );
  });

  test('media addresses are escaped', () => {
    expect(mediaUrl('a/b', 'c d.jpg')).toBe('/api/media/a%2Fb/c%20d.jpg');
    expect(mediaUrl('a', null)).toBeUndefined();
  });

  test('"all" cannot be combined with single devices', () => {
    expect(toggleValue<number | string>([1, 2], 'all', 'all')).toEqual(['all']);
    expect(toggleValue<number | string>(['all'], 3, 'all')).toEqual([3]);
    expect(toggleValue([1, 2], 1)).toEqual([2]);
  });

  test('device names are compared without the other fields', () => {
    const same = deviceEquality(['id', 'name']);
    const before = { 1: device(1) };
    expect(same(before, { 1: device(1, { status: 'offline' }) })).toBe(true);
    expect(same(before, { 1: device(1, { name: 'New' }) })).toBe(false);
    expect(same(before, { 1: device(1), 2: device(2) })).toBe(false);
  });

  test('speed colours stay valid for one constant speed', () => {
    expect(getSpeedColor(5, 5, 5)).toMatch(/^rgb\(\d+, \d+, \d+\)$/);
    expect(getSpeedColor(0, 0, 10)).not.toBe(getSpeedColor(10, 0, 10));
  });

  test('text on a custom colour is readable', () => {
    expect(readableTextColor('#ffeb3b')).toBe('#000000');
    expect(readableTextColor('#1a237e')).toBe('#ffffff');
  });

  test('error messages lose their Java class names', () => {
    const trace =
      'java.lang.SecurityException: Manager access required\n\tat org.example.A.b(A.java:1)';
    expect(summarizeMessage(trace)).toBe('Manager access required');
    expect(summarizeMessage('Plain')).toBe('Plain');
  });

  test('only the last three push tokens are kept', () => {
    expect(mergeNotificationTokens('a,b,c', 'd')).toBe('b,c,d');
    expect(mergeNotificationTokens('a,b', 'a')).toBe('a,b');
    expect(mergeNotificationTokens(undefined, 'a')).toBe('a');
  });

  test('report links keep the chosen devices', () => {
    const current = new URLSearchParams('deviceId=all&deviceId=4&groupId=2&from=x');
    expect(buildReportLink('/reports/trips', current)).toBe(
      '/reports/trips?deviceId=all&deviceId=4&groupId=2',
    );
    expect(buildReportLink('/replay', current)).toBe('/replay?deviceId=4');
  });

  test('a page to return to after signing in must be on this site', () => {
    window.sessionStorage.setItem('postLogin', '//evil.example');
    expect(takePostLogin()).toBe('/');
    window.sessionStorage.setItem('postLogin', '/reports/trips?deviceId=1');
    expect(takePostLogin()).toBe('/reports/trips?deviceId=1');
    expect(takePostLogin()).toBe('/');
  });
});

describe('Excel export', () => {
  test('sheet names are valid and unique', () => {
    expect(sheetName('a/b:c', new Set())).toBe('abc');
    expect(sheetName('x'.repeat(40), new Set())).toHaveLength(31);
    expect(sheetName('Van', new Set(['van']))).toBe('Van (2)');
  });

  test('writes a title, column names and rows', async () => {
    const sheets = new Map([['Van 1', [{ Start: '08:00', Distance: '3 km' }]]]);
    const blob = await createExcel('Trips', sheets, '#1f5fa8');
    const { default: ExcelJS } = await import('exceljs');
    const workbook = new ExcelJS.Workbook();
    await workbook.xlsx.load(await blob!.arrayBuffer());
    const sheet = workbook.getWorksheet('Van 1');
    expect(sheet?.getCell('A1').value).toBe('Trips');
    expect(sheet?.getCell('B2').value).toBe('Distance');
    expect(sheet?.getCell('A3').value).toBe('08:00');
    expect(await createExcel('Trips', new Map(), '#1f5fa8')).toBeNull();
  });
});
