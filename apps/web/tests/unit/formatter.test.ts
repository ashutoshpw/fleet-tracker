import { describe, expect, test } from 'bun:test';
import en from '@/lib/i18n/l10n/en.json';
import * as format from '@/lib/util/formatter';

const t = (key: string) => (en as Record<string, string>)[key] ?? key;

describe('formatter', () => {
  test('values with units', () => {
    expect(format.formatSpeed(10, 'kmh', t)).toBe('18.52 km/h');
    expect(format.formatDistance(1500, 'km', t)).toBe('1.50 km');
    expect(format.formatAltitude(100, 'ft', t)).toBe('328.08 ft');
    expect(format.formatVolume(10, 'usGal', t)).toBe('2.64 gal');
    expect(format.formatVoltage(12.345, t)).toBe('12.35 V');
    expect(format.formatTemperature(20)).toBe('20.0°C');
    expect(format.formatNumericHours(3 * 3600000 + 5 * 60000 + 59000, t)).toBe('3 h 5 m');
    expect(format.formatNumber(1.26)).toBe(1.3);
  });

  test('coordinates', () => {
    expect(format.formatCoordinate('latitude', -33.8688)).toBe('-33.86880°');
    expect(format.formatCoordinate('latitude', -33.8688, 'dms')).toBe(`33° 52' 8" S`);
    expect(format.formatCoordinate('longitude', 151.2093, 'ddm')).toBe(`151° 12.558' E`);
    // Rounds over to the next degree and never shows 60 minutes or seconds.
    expect(format.formatCoordinate('longitude', 1.99999999, 'dms')).toBe(`2° 0' 0" E`);
  });

  test('address or coordinates', () => {
    expect(format.formatAddress({ address: 'Main St', latitude: 1, longitude: 2 })).toBe('Main St');
    expect(format.formatAddress({ address: null, latitude: 1, longitude: 2 })).toBe(
      '1.00000°, 2.00000°',
    );
  });

  test('course as an arrow', () => {
    expect([0, 45, 90, 180, 270, 337, 338, 360, -10].map(format.formatCourse).join('')).toBe(
      '↑↗→↓←↖↑↑↑',
    );
  });

  test('alarms', () => {
    expect(format.formatAlarm('sos,lowBattery', t)).toBe(
      `${t('alarmSos')}, ${t('alarmLowBattery')}`,
    );
    expect(format.formatAlarm(null, t)).toBe('');
  });

  test('states', () => {
    expect(['online', 'offline', 'unknown'].map(format.getStatusColor)).toEqual([
      'success',
      'error',
      'neutral',
    ]);
    expect([70, 31, 30].map(format.getBatteryStatus)).toEqual(['success', 'warning', 'error']);
  });

  test('time', () => {
    expect(format.formatTime(null)).toBe('');
    const value = '2026-03-04T05:06:07Z';
    const shown = new Date(value).toLocaleString(undefined, {
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
    });
    expect(format.formatTime(value, 'minutes')).toBe(shown);
  });

  test('notification titles', () => {
    const base = { id: 7, description: null, type: 'alarm' };
    expect(format.formatNotificationTitle(t, { ...base, attributes: { alarms: 'sos' } })).toBe(
      `${t('eventAlarm')} ${t('alarmSos')}`,
    );
    expect(
      format.formatNotificationTitle(t, { ...base, attributes: { alarms: 'sos,tow' } }, true),
    ).toBe(`${t('eventAlarm')} (2) [7]`);
    expect(
      format.formatNotificationTitle(t, { ...base, description: 'Mine', attributes: {} }, true),
    ).toBe('Mine');
  });
});
