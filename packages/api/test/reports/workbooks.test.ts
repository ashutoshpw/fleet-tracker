import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { seed, USER } from './fixture';
import { Comparison, comparisonEnabled, type Settings, textOf } from './harness';
import { readWorkbook } from './read-workbook';

const COLUMNS = { trips: 12, stops: 7, summary: 10, events: 6, route: 8, devices: 8 };
const ATTRIBUTES: Record<string, string> = { events: 'F', route: 'H' };
const PERIODS = [
  'from=2025-12-26T00:00:00Z&to=2025-12-26T14:00:00Z', 'from=2025-12-31T18:00:00Z&to=2026-01-01T06:00:00Z',
  'from=2025-12-27T00:00:00Z&to=2026-01-02T00:00:00Z',
];
const PREFERENCES = [
  {},
  { distanceUnit: 'mi', speedUnit: 'mph', volumeUnit: 'usGal', timezone: 'America/New_York' },
  { distanceUnit: 'nmi', speedUnit: 'kmh', volumeUnit: 'impGal', timezone: 'Asia/Kolkata' },
];

describe.skipIf(!comparisonEnabled)('workbooks against stock Traccar, cell by cell', () => {
  let api: Comparison;

  beforeAll(async () => {
    api = await Comparison.start();
    await seed(api);
  }, 120_000);
  afterAll(() => api?.stop());

  async function same(report: keyof typeof COLUMNS, path: string, settings: Settings = 'standard') {
    const { stock, fleet } = await api.request(path, USER, settings, { headers: { Accept: '*/*' } });
    expect([path, fleet.status, stock.status, fleet.status === 200 ? '' : textOf(fleet)]).toEqual([path, 200, 200, '']);
    for (const header of ['Content-Type', 'Content-Disposition']) {
      expect(fleet.headers.get(header)).toBe(stock.headers.get(header));
    }
    const read = (body: Uint8Array) => readWorkbook(body, COLUMNS[report], ATTRIBUTES[report]);
    const [actual, expected] = [await read(fleet.body), await read(stock.body)];
    // Device by device, since a set of chosen devices has no order in Traccar.
    const sorted = <T extends { name: string }>(sheets: T[]) => sheets.sort((a, b) => (a.name < b.name ? -1 : 1));
    expect(sorted(actual)).toEqual(sorted(expected));
    return actual;
  }

  for (const preferences of PREFERENCES) {
    test(`reports with ${JSON.stringify(preferences)}`, async () => {
      await api.sql('UPDATE tc_users SET attributes = $1 WHERE id = 2', [JSON.stringify(preferences)]);
      let cells = 0;
      for (const report of ['trips', 'stops', 'events', 'route', 'summary'] as const) {
        for (const period of PERIODS) {
          // Rows of chosen devices have no fixed order in Traccar, so the summary is of all.
          const devices = report === 'summary' ? '' : 'deviceId=1&deviceId=2&deviceId=4&';
          const sheets = await same(report, `/reports/${report}/xlsx?${devices}${period}`);
          cells += sheets.reduce((sum, sheet) => sum + Object.keys(sheet.cells).length, 0);
        }
        await same(report, `/reports/${report}/xlsx?deviceId=3&${PERIODS[0]}`, 'variant');
      }
      expect(cells).toBeGreaterThan(5000);
      await same('summary', `/reports/summary/xlsx?daily=true&${PERIODS[2]}`);
      await same('events', `/reports/events/xlsx?groupId=1&type=alarm&alarm=sos&${PERIODS[2]}`);
      await same('devices', '/reports/devices/xlsx');
    }, 90_000);
  }
});
