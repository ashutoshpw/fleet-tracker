import { describe, expect, test } from 'bun:test';

import { shouldRecord } from '../tracking/filter';
import { generateDeviceId, parseSettings, validateSettings } from './settings';

describe('generateDeviceId', () => {
  test('is 10 digits and never starts with 0', () => {
    for (let i = 0; i < 200; i++) expect(generateDeviceId()).toMatch(/^[1-9]\d{9}$/);
    expect(generateDeviceId(() => 0)).toBe('1000000000');
  });
});

describe('parseSettings', () => {
  test('fills defaults', () => {
    expect(parseSettings(null, '123')).toEqual({
      serverUrl: '',
      deviceId: '123',
      intervalSeconds: 30,
      distanceMeters: 0,
      accuracy: 'high',
    });
  });

  test('clamps and ignores bad values', () => {
    const s = parseSettings(
      { intervalSeconds: 1, distanceMeters: -5, accuracy: 'extreme', deviceId: '  ' },
      '9',
    );
    expect(s.intervalSeconds).toBe(5);
    expect(s.distanceMeters).toBe(0);
    expect(s.accuracy).toBe('high');
    expect(s.deviceId).toBe('9');
  });

  test('validates', () => {
    expect(validateSettings(parseSettings({ serverUrl: 'https://a/' }, '1'))).toEqual([]);
    expect(validateSettings(parseSettings({}, '1'))).toEqual(['Enter the server URL.']);
    expect(validateSettings(parseSettings({ serverUrl: 'https://a/', deviceId: 'a b' }, '1'))).toHaveLength(1);
  });
});

describe('shouldRecord', () => {
  const at = (ms: number) => ({
    latitude: 0,
    longitude: 0,
    timestamp: ms,
    speed: null,
    bearing: null,
    altitude: null,
    accuracy: null,
    battery: null,
    charging: null,
  });

  test('throttles to one fix per interval with some slack', () => {
    expect(shouldRecord(null, at(0), 30)).toBe(true);
    expect(shouldRecord(0, at(10_000), 30)).toBe(false);
    expect(shouldRecord(0, at(25_000), 30)).toBe(true);
    expect(shouldRecord(30_000, at(30_000), 30)).toBe(false);
  });
});
