import { describe, expect, test } from 'bun:test';
import { changeShown } from '@/components/reports/chart/ChartBrush';
import {
  linePath,
  nearestIndex,
  paddedDomain,
  scaleLinear,
  timeTicks,
  valueTicks,
} from '@/lib/util/chart';
import { findChartTypes, toChartPanels } from '@/lib/util/chart-panels';
import { position } from '../support/fixtures';

describe('chart axes', () => {
  test('have round values', () => {
    expect(valueTicks([0, 1], 5)).toEqual([0, 0.2, 0.4, 0.6, 0.8, 1]);
    expect(valueTicks([-7, 104], 5)).toEqual([0, 50, 100]);
    expect(valueTicks([3, 3], 5)).toEqual([]);
  });

  test('have full hours and days of local time', () => {
    const start = new Date('2026-03-04T05:10:00').getTime();
    const hours = timeTicks([start, start + 4 * 3600_000], 5).map((it) => new Date(it));
    expect(hours.map((it) => it.getHours())).toEqual([6, 7, 8, 9]);
    expect(hours.every((it) => it.getMinutes() === 0)).toBe(true);
    const days = timeTicks([start, start + 3 * 24 * 3600_000], 4).map((it) => new Date(it));
    expect(days.map((it) => [it.getDate(), it.getHours()])).toEqual([
      [5, 0],
      [6, 0],
      [7, 0],
    ]);
  });

  test('leave room around the values, but do not go below zero for no reason', () => {
    expect(paddedDomain([10, null, 110])).toEqual([0, 120]);
    expect(paddedDomain([-10, 10])).toEqual([-12, 12]);
    expect(paddedDomain([0, 0])).toEqual([0, 1]);
    expect(paddedDomain([null])).toEqual([0, 100]);
  });

  test('find the closest time in any order', () => {
    expect(nearestIndex([10, 30, 20], 22)).toBe(2);
    expect(nearestIndex([], 22)).toBe(-1);
  });
});

describe('chart lines', () => {
  const line = (times: number[], values: (number | null)[], shown: [number, number]) =>
    linePath({
      times,
      values,
      shown,
      x: scaleLinear(shown, [0, 100]),
      y: scaleLinear([0, 10], [100, 0]),
    });

  test('connect over missing values', () => {
    expect(line([0, 5, 10], [0, null, 10], [0, 10])).toBe('M0.0 100.0L100.0 0.0');
  });

  test('run out of the shown part on both sides', () => {
    expect(line([0, 10, 20, 30], [1, null, 2, 3], [15, 25])).toBe(
      'M-150.0 90.0L50.0 80.0L150.0 70.0',
    );
    expect(line([0, 10], [1, 2], [20, 30])).toBe('');
  });

  test('keep the peaks when many values share a pixel', () => {
    const times = Array.from({ length: 50_000 }, (_, index) => index);
    const values = times.map((index) => (index === 31_234 ? 10 : 1));
    const path = line(times, values, [0, 49_999]);
    expect(path.split('L').length).toBeLessThan(500);
    expect(path).toContain(' 0.0');
  });

  test('the brush stays inside the time and keeps a part of it', () => {
    expect(changeShown('move', [20, 40], 100, [0, 100])).toEqual([80, 100]);
    expect(changeShown('move', [20, 40], -100, [0, 100])).toEqual([0, 20]);
    expect(changeShown('from', [20, 40], 100, [0, 100])).toEqual([39.5, 40]);
    expect(changeShown('to', [20, 40], 100, [0, 100])).toEqual([20, 100]);
  });
});

describe('chart values', () => {
  const definitions = {
    speed: { name: 'Speed', dataType: 'speed' },
    obdSpeed: { name: 'OBD speed', dataType: 'speed' },
    hours: { name: 'Hours', dataType: 'hours' },
  } as const;
  const positions = [
    position(1, { speed: 10, attributes: { obdSpeed: 50, io5: 3, ignition: true } }),
    position(1, { speed: 20, attributes: { hours: 5_400_000 } }),
  ];

  test('are every number, the known ones first', () => {
    const types = findChartTypes(positions, definitions);
    expect(types.slice(0, 3)).toEqual(['speed', 'obdSpeed', 'hours']);
    expect(types).toContain('io5');
    expect(types).not.toContain('ignition');
    expect(types).not.toContain('id');
  });

  test('share a panel when they have the same unit', () => {
    const panels = toChartPanels({
      positions,
      types: ['speed', 'io5', 'obdSpeed', 'hours'],
      definitions,
      units: { speedUnit: 'kmh' },
      t: (key) => key,
    });
    expect(panels.map(({ unit, series }) => [unit, series.map(({ key }) => key)])).toEqual([
      ['sharedKmh', ['speed', 'obdSpeed']],
      ['', ['io5']],
      ['sharedHours', ['hours']],
    ]);
    expect(panels[0]?.series[1]?.values[0]).toBeCloseTo(50);
    expect(panels[1]?.series[0]?.values).toEqual([3, null]);
    expect(panels[2]?.series[0]?.values).toEqual([null, 1.5]);
  });
});
