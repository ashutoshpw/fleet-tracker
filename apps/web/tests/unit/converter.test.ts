import { describe, expect, test } from 'bun:test';
import * as converter from '@/lib/util/converter';

const t = (key: string) => key;

describe('converter', () => {
  test.each([
    ['speed', 'kmh', converter.speedFromKnots, converter.speedToKnots, 100, 185.2],
    ['speed', 'mph', converter.speedFromKnots, converter.speedToKnots, 100, 115.077944802],
    ['speed', 'kn', converter.speedFromKnots, converter.speedToKnots, 100, 100],
    ['distance', 'km', converter.distanceFromMeters, converter.distanceToMeters, 1234, 1.234],
    ['distance', 'mi', converter.distanceFromMeters, converter.distanceToMeters, 1609.344, 1],
    ['distance', 'nmi', converter.distanceFromMeters, converter.distanceToMeters, 1852, 1],
    ['altitude', 'ft', converter.altitudeFromMeters, converter.altitudeToMeters, 0.3048, 1],
    ['altitude', 'm', converter.altitudeFromMeters, converter.altitudeToMeters, 12, 12],
    ['volume', 'usGal', converter.volumeFromLiters, converter.volumeToLiters, 3.785411784, 1],
    ['volume', 'impGal', converter.volumeFromLiters, converter.volumeToLiters, 4.54609, 1],
    ['volume', 'ltr', converter.volumeFromLiters, converter.volumeToLiters, 7, 7],
  ] as const)('converts %s to %s and back', (_, unit, from, to, stored, shown) => {
    expect(from(stored, unit)).toBeCloseTo(shown, 8);
    expect(to(from(stored, unit), unit)).toBeCloseTo(stored, 6);
  });

  test('removes rounding noise', () => {
    expect(converter.distanceFromMeters(1100)).toBe(1.1);
  });

  test('falls back to the unit that is stored', () => {
    expect(converter.speedFromKnots(5)).toBe(5);
    expect(converter.distanceFromMeters(5000)).toBe(5);
    expect(converter.speedUnitString(undefined, t)).toBe('sharedKn');
    expect(converter.distanceUnitString(undefined, t)).toBe('sharedKm');
    expect(converter.altitudeUnitString(undefined, t)).toBe('sharedMeters');
    expect(converter.volumeUnitString(undefined, t)).toBe('sharedLiterAbbreviation');
  });
});
