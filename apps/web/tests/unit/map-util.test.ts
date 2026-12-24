import { describe, expect, test } from 'bun:test';
import type { Polygon } from 'geojson';
import { useMapStore } from '@/components/map/core/map';
import {
  areaToGeometry,
  fromMapCoordinates,
  geofenceToFeature,
  geometryToArea,
  toMapCoordinates,
} from '@/components/map/core/map-util';
import { eventIconKey, mapIconKey, mapIcons, svgToUrl } from '@/components/map/core/map-images';
import { deviceCategories } from '@/lib/util/device-categories';

describe('areas', () => {
  test('are stored with the latitude first', () => {
    const area = 'POLYGON ((10 20, 30 40, 50 60, 10 20))';
    expect(areaToGeometry(area)).toEqual({
      type: 'Polygon',
      coordinates: [
        [
          [20, 10],
          [40, 30],
          [60, 50],
          [20, 10],
        ],
      ],
    });
    expect(geometryToArea(areaToGeometry(area)!)).toBe(area);
  });

  test('can be a line or a circle', () => {
    expect(areaToGeometry('LINESTRING (1 2, 3 4)')?.type).toBe('LineString');
    const circle = areaToGeometry('CIRCLE (28.6 77.2, 500)') as Polygon;
    const latitudes = circle.coordinates[0]!.map((it) => it[1]!);
    expect(circle.coordinates[0]).toHaveLength(33);
    // 500 metres are about 0.0045 degrees of latitude.
    expect(Math.max(...latitudes) - 28.6).toBeCloseTo(0.0045, 3);
  });

  test('that cannot be read are skipped', () => {
    const geofence = { id: 1, calendarId: 0, name: 'x', description: null, attributes: {} };
    expect(geofenceToFeature({ ...geofence, area: 'nonsense' })).toBeNull();
  });
});

test('shifted Chinese maps are converted there and back', () => {
  useMapStore.setState({ coordinateSystem: 'gcj02' });
  const shifted = toMapCoordinates(116.4, 39.9);
  expect(shifted[0]).not.toBeCloseTo(116.4, 3);
  const [longitude, latitude] = fromMapCoordinates(...shifted);
  expect(longitude).toBeCloseTo(116.4, 4);
  expect(latitude).toBeCloseTo(39.9, 4);
  useMapStore.setState({ coordinateSystem: null });
  expect(toMapCoordinates(116.4, 39.9)).toEqual([116.4, 39.9]);
});

test('every device category has an icon', () => {
  expect(deviceCategories.filter((it) => !mapIcons[it])).toEqual([]);
  expect(mapIconKey('pickup')).toBe('car');
  expect(mapIconKey('spaceship')).toBe('default');
  expect(mapIconKey('constructor')).toBe('default');
  expect(eventIconKey('unknown')).toBe('alarm');
  expect(decodeURIComponent(svgToUrl(mapIcons.car!, '#ffffff'))).toContain('stroke="#ffffff"');
});
