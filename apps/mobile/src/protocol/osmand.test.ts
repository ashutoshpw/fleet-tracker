import { describe, expect, test } from 'bun:test';

import {
  buildOsmandParams,
  buildOsmandUrl,
  classifyStatus,
  encodeParams,
  normalizeServerUrl,
  type Fix,
} from './osmand';

const fix: Fix = {
  latitude: 28.6139391,
  longitude: 77.2090212,
  timestamp: 1_766_571_000_123,
  speed: 10,
  bearing: 90.04,
  altitude: 215.27,
  accuracy: 4.5,
  battery: 87.4,
  charging: false,
};

describe('buildOsmandParams', () => {
  test('maps a full fix to OsmAnd parameters', () => {
    expect(buildOsmandParams('1234567890', fix)).toEqual([
      ['id', '1234567890'],
      ['lat', '28.6139391'],
      ['lon', '77.2090212'],
      ['timestamp', '1766571000'],
      ['speed', '19.44'],
      ['bearing', '90'],
      ['altitude', '215.3'],
      ['accuracy', '4.5'],
      ['batt', '87'],
      ['charge', 'false'],
    ]);
  });

  test('converts m/s to knots', () => {
    const params = Object.fromEntries(buildOsmandParams('1', { ...fix, speed: 1 }));
    expect(params.speed).toBe('1.94');
  });

  test('leaves out unknown values', () => {
    const params = Object.fromEntries(
      buildOsmandParams('1', {
        ...fix,
        speed: -1,
        bearing: null,
        altitude: null,
        accuracy: null,
        battery: null,
        charging: null,
      }),
    );
    expect(Object.keys(params)).toEqual(['id', 'lat', 'lon', 'timestamp']);
  });

  test('keeps a zero speed and negative altitude', () => {
    const params = Object.fromEntries(buildOsmandParams('1', { ...fix, speed: 0, altitude: -12 }));
    expect(params.speed).toBe('0');
    expect(params.altitude).toBe('-12');
  });

  test('clamps battery to 100 and reports charging', () => {
    const params = Object.fromEntries(
      buildOsmandParams('1', { ...fix, battery: 100.4, charging: true }),
    );
    expect(params.batt).toBe('100');
    expect(params.charge).toBe('true');
  });
});

describe('encoding and URLs', () => {
  test('encodes reserved characters', () => {
    expect(encodeParams([['id', 'a b&c'], ['lat', '-1.5']])).toBe('id=a%20b%26c&lat=-1.5');
  });

  test('builds the request URL on the server root', () => {
    const url = buildOsmandUrl('https://fleet.example.com/', '42', fix);
    expect(url.startsWith('https://fleet.example.com/?id=42&lat=28.6139391&lon=77.2090212&')).toBe(true);
  });

  test('normalizes server URLs', () => {
    expect(normalizeServerUrl('  https://fleet.example.com ')).toBe('https://fleet.example.com/');
    expect(normalizeServerUrl('demo.traccar.org:5055')).toBe('http://demo.traccar.org:5055/');
    expect(normalizeServerUrl('HTTPS://a.example/osmand')).toBe('https://a.example/osmand');
    expect(normalizeServerUrl('')).toBeNull();
    expect(normalizeServerUrl('ftp://example.com')).toBeNull();
    expect(normalizeServerUrl('https://example.com/?x=1')).toBeNull();
  });
});

describe('classifyStatus', () => {
  test('200 is success, 400 is an unknown device, others are errors', () => {
    expect(classifyStatus(200)).toEqual({ kind: 'ok' });
    expect(classifyStatus(400)).toEqual({ kind: 'unknown-device', status: 400 });
    expect(classifyStatus(503)).toEqual({ kind: 'http-error', status: 503 });
  });
});
