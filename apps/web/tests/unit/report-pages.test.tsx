import { afterEach, beforeEach, describe, expect, test } from 'bun:test';
import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import AuditPage from '@/features/reports/AuditPage';
import ChartReportPage from '@/features/reports/ChartReportPage';
import CombinedReportPage from '@/features/reports/CombinedReportPage';
import DeviceStatisticsPage from '@/features/reports/DeviceStatisticsPage';
import EventReportPage from '@/features/reports/EventReportPage';
import GeofenceReportPage from '@/features/reports/GeofenceReportPage';
import LogsPage from '@/features/reports/LogsPage';
import PositionsReportPage from '@/features/reports/PositionsReportPage';
import ScheduledPage from '@/features/reports/ScheduledPage';
import StatisticsPage from '@/features/reports/StatisticsPage';
import StopReportPage from '@/features/reports/StopReportPage';
import SummaryReportPage from '@/features/reports/SummaryReportPage';
import {
  calendarsActions,
  devicesActions,
  geofencesActions,
  sessionActions,
  useSessionStore,
} from '@/store';
import { fakeApi } from '../support/fake-api';
import { device, event, position } from '../support/fixtures';
import { renderScreen } from '../support/render';
import { openPage, visited } from '../support/setup';

const range = 'from=2026-01-01T00:00:00.000Z&to=2026-01-02T00:00:00.000Z';
const base = {
  deviceId: 1,
  deviceName: 'Van',
  distance: 12000,
  averageSpeed: 10,
  maxSpeed: 0,
  spentFuel: 2,
  startOdometer: 5000,
  endOdometer: 17000,
  startTime: '2026-01-01T08:00:00.000+00:00',
  endTime: '2026-01-01T09:30:00.000+00:00',
};
const user = { attributes: { language: 'en', speedUnit: 'kmh' } };
const admin = { ...user, administrator: true };

const queryOf = (path: string | undefined) => new URLSearchParams(path?.split('?')[1]);
const rowOf = (element: HTMLElement) => within(element.closest('tr')!);

/** What the page has handed to the user as a file. */
let files: { name: string; blob: Blob }[] = [];
const { error } = console;
const { createObjectURL } = URL;
const { click } = HTMLAnchorElement.prototype;

beforeEach(() => {
  devicesActions.refresh([device(1, { name: 'Van' }), device(2, { name: 'Bike' })]);
  // Without WebGL the map says that it is not available, at great length.
  console.error = () => undefined;
  files = [];
  let latest: Blob;
  URL.createObjectURL = (blob: Blob) => {
    latest = blob;
    return 'blob:test';
  };
  HTMLAnchorElement.prototype.click = function () {
    files.push({ name: this.download, blob: latest });
  };
});
afterEach(() => {
  console.error = error;
  URL.createObjectURL = createObjectURL;
  HTMLAnchorElement.prototype.click = click;
});

const chooseAction = async (name: string) => {
  const actor = userEvent.setup();
  await actor.click(screen.getByRole('button', { name: 'Actions' }));
  await actor.click(await screen.findByRole('menuitem', { name }));
};
const readExcel = async () => {
  await waitFor(() => expect(files).toHaveLength(1));
  const { default: ExcelJS } = await import('exceljs');
  const workbook = new ExcelJS.Workbook();
  await workbook.xlsx.load(await files[0]!.blob.arrayBuffer());
  return workbook;
};

describe('events', () => {
  const events = [
    event(1, { type: 'alarm', attributes: { alarm: 'sos' }, positionId: 100 }),
    event(2, { type: 'media', attributes: { file: 'a b.jpg' } }),
    event(3, { type: 'deviceOverspeed', attributes: { speed: 10 }, deviceId: 2, positionId: 100 }),
    event(4, { type: 'geofenceEnter', geofenceId: 7 }),
  ];

  test('are shown with address and details, and exported', async () => {
    const calls = fakeApi({
      'GET notifications/types': [{ type: 'alarm' }, { type: 'media' }],
      'GET reports/events': events,
      'GET positions': [position(1, { address: 'Main Street 1' })],
    });
    openPage(`/reports/events?deviceId=1&${range}`);
    renderScreen(<EventReportPage />, { user });
    const alarm = rowOf(await screen.findByText('SOS'));
    expect(alarm.getByText('Main Street 1')).toBeTruthy();
    expect(alarm.getByRole('button', { name: 'Show on map' })).toBeTruthy();
    const media = rowOf(screen.getByRole('link', { name: 'a b.jpg' }));
    expect(media.getByRole('link').getAttribute('href')).toBe('/api/media/unique-1/a%20b.jpg');
    expect(media.queryByRole('button')).toBeNull();
    expect(rowOf(screen.getByText('Bike')).getByText('18.52 km/h')).toBeTruthy();
    expect(queryOf(calls.find((it) => it.path.startsWith('reports'))?.path).getAll('type')).toEqual(
      ['allEvents'],
    );
    expect(calls.filter((it) => it.path.startsWith('positions')).map((it) => it.path)).toEqual([
      'positions?id=100',
    ]);

    await chooseAction('Export (XLSX)');
    const workbook = await readExcel();
    expect(files[0]?.name).toBe('events.xlsx');
    expect(workbook.worksheets.map(({ name }) => name)).toEqual(['Van', 'Bike']);
    expect(workbook.getWorksheet('Van')?.getCell('C3').value).toBe('Main Street 1');
    expect(workbook.getWorksheet('Van')?.getCell('D4').value).toBe('a b.jpg');
  });

  test('alarms can be chosen once the type is alarm', async () => {
    const calls = fakeApi({
      'GET notifications/types': [{ type: 'alarm' }],
      'GET reports/events': [],
    });
    openPage(`/reports/events?deviceId=1&eventType=alarm&alarmType=sos&${range}`);
    renderScreen(<EventReportPage />, { user });
    await screen.findByText('No data');
    const query = queryOf(calls.find((it) => it.path.startsWith('reports'))?.path);
    expect([query.getAll('type'), query.getAll('alarm')]).toEqual([['alarm'], ['sos']]);

    const actor = userEvent.setup();
    await actor.click(screen.getByRole('combobox', { name: 'Alarms' }));
    await actor.click(await screen.findByRole('option', { name: 'Low Battery' }));
    const address = new URLSearchParams(window.location.search);
    expect(address.getAll('alarmType')).toEqual(['sos', 'lowBattery']);
    expect(address.has('from')).toBe(false);
  });

  test('many positions are asked for in parts', async () => {
    const calls = fakeApi({
      'GET notifications/types': [],
      'GET reports/events': Array.from({ length: 300 }, (_, index) =>
        event(index + 1, { positionId: index + 1 }),
      ),
      'GET positions': [],
    });
    openPage(`/reports/events?deviceId=1&${range}`);
    renderScreen(<EventReportPage />, { user });
    await screen.findAllByText('Status online');
    const parts = calls.filter((it) => it.path.startsWith('positions'));
    expect(parts.map((it) => queryOf(it.path).getAll('id').length)).toEqual([128, 128, 44]);
    // Only the first rows are drawn. Printing needs all of them.
    expect(screen.getAllByText('Status online')).toHaveLength(200);
    act(() => void window.dispatchEvent(new Event('beforeprint')));
    expect(screen.getAllByText('Status online')).toHaveLength(300);
  });

  test('a schedule keeps the chosen types', async () => {
    const calls = fakeApi({
      'GET notifications/types': [{ type: 'alarm' }, { type: 'media' }],
      'GET calendars': [{ id: 3, name: 'Mondays', data: '', attributes: {} }],
      'POST reports': { id: 8 },
    });
    openPage('/reports/events?deviceId=all&eventType=alarm&eventType=media');
    renderScreen(<EventReportPage />, { user });
    await screen.findByText('Choose what to show above to see the report.');
    await chooseAction('Schedule');
    const actor = userEvent.setup();
    await actor.type(await screen.findByLabelText('Description'), 'Weekly');
    await actor.click(screen.getByRole('combobox', { name: 'Calendar' }));
    await actor.click(await screen.findByRole('option', { name: 'Mondays' }));
    await actor.click(screen.getByRole('button', { name: 'Schedule' }));
    await waitFor(() => expect(visited).toEqual(['/reports/scheduled']));
    expect(calls.find((it) => it.method === 'POST')?.body).toEqual({
      description: 'Weekly',
      calendarId: 3,
      type: 'events',
      attributes: { types: 'alarm,media' },
    });
  });
});

test('combined names a device once and shows a map', async () => {
  fakeApi({
    'GET reports/combined': [
      {
        deviceId: 1,
        route: [[77.2, 28.6]],
        events: [event(1, { positionId: 100 }), event(2, { type: 'deviceOffline' })],
        positions: [position(1)],
      },
      { deviceId: 9, route: [], events: [event(3, { deviceId: 9 })], positions: [] },
    ],
  });
  openPage(`/reports/combined?deviceId=all&${range}`);
  renderScreen(<CombinedReportPage />, { user });
  expect(rowOf(await screen.findByText('Van')).getByText('Status online')).toBeTruthy();
  expect(rowOf(screen.getByText('Status offline')).queryByText('Van')).toBeNull();
  // A device that is not known here any more is shown by its ID.
  expect(screen.getByText('9')).toBeTruthy();
  expect(screen.getAllByRole('button', { name: 'Show on map' })).toHaveLength(1);
});

test('geofences are filtered, timed and exported', async () => {
  geofencesActions.refresh([
    { id: 7, name: 'Depot', description: null, area: '', attributes: {}, calendarId: 0 },
  ]);
  const calls = fakeApi({
    'GET geofences': [{ id: 7, name: 'Depot' }],
    'GET reports/geofences': [{ ...base, geofenceId: 7 }],
  });
  window.localStorage.setItem('geofenceColumns', '["geofenceId","duration"]');
  openPage(`/reports/geofences?groupId=4&geofenceId=7&${range}`);
  renderScreen(<GeofenceReportPage />, { user });
  expect(rowOf(await screen.findByText('1 h 30 m')).getByText('Depot')).toBeTruthy();
  const query = queryOf(calls.find((it) => it.path.startsWith('reports'))?.path);
  expect([query.get('groupId'), query.get('geofenceId')]).toEqual(['4', '7']);
  await chooseAction('Export (XLSX)');
  expect((await readExcel()).getWorksheet('Van')?.getCell('B3').value).toBe('1 h 30 m');
});

test('stops show and export their address', async () => {
  fakeApi({
    'GET reports/stops': [
      {
        ...base,
        positionId: 5,
        latitude: 1.5,
        longitude: 2.5,
        address: null,
        duration: 60_000,
        engineHours: 0,
      },
    ],
  });
  openPage(`/reports/stops?deviceId=1&${range}`);
  renderScreen(<StopReportPage />, { user, server: { geocoderEnabled: false } });
  const row = rowOf(await screen.findByText('1.50000°, 2.50000°'));
  expect(row.getByText('5.00 km')).toBeTruthy();
  const actor = userEvent.setup();
  await actor.click(row.getByRole('button', { name: 'Show on map' }));
  expect(await screen.findByRole('button', { name: 'Hide map' })).toBeTruthy();
  await chooseAction('Export (XLSX)');
  expect((await readExcel()).getWorksheet('Van')?.getCell('D3').value).toBe('1.50000°, 2.50000°');
});

test('summary can be daily and exports one table', async () => {
  const calls = fakeApi({
    'GET reports/summary': [
      { ...base, startHours: 0, endHours: 0, engineHours: 0 },
      { ...base, deviceId: 2, startHours: 0, endHours: 0, engineHours: 0 },
    ],
  });
  openPage(`/reports/summary?deviceId=all&daily=true&${range}`);
  renderScreen(<SummaryReportPage />, { user });
  const row = rowOf(await screen.findByText('Van'));
  expect(row.getByText('12.00 km')).toBeTruthy();
  expect(row.getByText('18.52 km/h')).toBeTruthy();
  expect(queryOf(calls[0]?.path).get('daily')).toBe('true');
  await chooseAction('Export (XLSX)');
  const sheet = (await readExcel()).getWorksheet('Daily Summary');
  expect(sheet?.getCell('A2').value).toBe('Device');
  expect([sheet?.getCell('A3').value, sheet?.getCell('A4').value]).toEqual(['Van', 'Bike']);
});

test('positions offer the columns they have, and can be removed', async () => {
  const calls = fakeApi({
    'GET geofences': [{ id: 7, name: 'Depot' }],
    'GET positions': [
      position(1, { id: 11, attributes: { batteryLevel: 80, custom: 'x' }, address: 'First' }),
      position(1, { id: 12, address: 'Second' }),
    ],
    'DELETE positions/11': () => new Response(null, { status: 204 }),
  });
  openPage(`/reports/route?deviceId=1&geofenceId=7&${range}`);
  renderScreen(<PositionsReportPage />, { user });
  await screen.findByText('First');
  expect(queryOf(calls.find((it) => it.path.startsWith('positions'))?.path).get('geofenceId')).toBe(
    '7',
  );
  const actor = userEvent.setup();
  await actor.click(screen.getByRole('combobox', { name: 'Columns' }));
  expect(screen.queryByRole('option', { name: 'network' })).toBeNull();
  await actor.click(await screen.findByRole('option', { name: 'Battery Level' }));
  await actor.click(await screen.findByRole('option', { name: 'custom' }));
  await actor.keyboard('{Escape}');
  expect(rowOf(screen.getByText('First')).getByText('80%')).toBeTruthy();

  await actor.click(rowOf(screen.getByText('First')).getByRole('button', { name: 'Remove' }));
  await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remove' }));
  await waitFor(() => expect(screen.queryAllByText('First')).toHaveLength(0));
  expect(screen.getByText('Second')).toBeTruthy();
});

test('positions cannot be removed by a user who may only read', async () => {
  fakeApi({ 'GET geofences': [], 'GET positions': [position(1, { address: 'First' })] });
  openPage(`/reports/route?deviceId=1&${range}`);
  renderScreen(<PositionsReportPage />, { user: { ...user, readonly: true } });
  await screen.findByText('First');
  expect(screen.queryByRole('button', { name: 'Remove' })).toBeNull();
});

test('the chart shows values for the pointer and the keyboard', async () => {
  const at = (minute: number) => new Date(Date.UTC(2026, 0, 1, 8, minute)).toISOString();
  fakeApi({
    'GET reports/route': [0, 10, 20].map((minute, index) =>
      position(1, {
        id: index + 1,
        fixTime: at(minute),
        speed: index * 10,
        attributes: { batteryLevel: 80 - index },
      }),
    ),
  });
  openPage(`/reports/chart?deviceId=1&deviceId=2&${range}`);
  renderScreen(<ChartReportPage />, { user });
  const chart = await screen.findByRole('slider', { name: 'Chart' });
  expect(chart.querySelectorAll('section')).toHaveLength(1);

  const actor = userEvent.setup();
  await actor.click(screen.getByRole('combobox', { name: 'Chart Type' }));
  await actor.click(await screen.findByRole('option', { name: 'Battery Level' }));
  await actor.keyboard('{Escape}');
  // Another unit gets an axis of its own.
  expect(chart.querySelectorAll('section')).toHaveLength(2);

  act(() => chart.focus());
  await actor.keyboard('{ArrowRight}{ArrowRight}');
  expect(within(chart).getByText('18.52 km/h')).toBeTruthy();
  expect(within(chart).getByText('79%')).toBeTruthy();
  await actor.keyboard('{Enter}');
  expect(document.querySelector('.cursor-ns-resize')).toBeTruthy();
  await actor.keyboard('{Enter}');
  expect(document.querySelector('.cursor-ns-resize')).toBeNull();

  fireEvent.pointerMove(chart, { clientX: 620 });
  expect(within(chart).getByText('37.04 km/h')).toBeTruthy();
  fireEvent.click(chart, { clientX: 620 });
  expect(document.querySelector('.cursor-ns-resize')).toBeTruthy();
});

test('statistics of the server lead to those of the devices', async () => {
  const calls = fakeApi({
    'GET statistics': [
      {
        id: 1,
        captureTime: '2026-01-01T12:00:00Z',
        activeUsers: 3,
        activeDevices: 41,
        messagesStored: 977,
      },
    ],
    'GET statistics/devices': [{ deviceId: 1, deviceName: 'Van', messagesStored: 61 }],
    'GET users': [
      { id: 1, name: 'Ada' },
      { id: 2, name: 'Bob' },
    ],
  });
  openPage(`/reports/statistics?${range}`);
  const { unmount } = renderScreen(<StatisticsPage />, { user: admin });
  expect(rowOf(await screen.findByText('977')).getByText('41')).toBeTruthy();
  const actor = userEvent.setup();
  await actor.click(screen.getByRole('combobox', { name: 'Type' }));
  await actor.click(await screen.findByRole('option', { name: 'Devices' }));
  expect(visited[0]).toStartWith('/reports/device-statistics?from=2026');
  unmount();

  renderScreen(<DeviceStatisticsPage />, { user: admin });
  expect(rowOf(await screen.findByText('Van')).getByText('61')).toBeTruthy();
  await actor.click(screen.getByRole('combobox', { name: 'Users' }));
  await actor.click(await screen.findByRole('option', { name: 'Bob' }));
  await waitFor(() =>
    expect(
      calls
        .filter((it) => it.path.startsWith('statistics/devices'))
        .map((it) => queryOf(it.path).get('userId')),
    ).toEqual(['1', '2']),
  );
});

test('the audit log names users', async () => {
  const action = { attributes: {}, address: null, actionTime: base.startTime, objectId: 0 };
  fakeApi({
    'GET users': [{ id: 1, name: 'Ada' }],
    'GET audit': [
      { ...action, id: 1, userId: 1, userEmail: 'a@fleet.test', actionType: 'login' },
      { ...action, id: 2, userId: 5, userEmail: 'gone@fleet.test', actionType: 'edit' },
    ],
  });
  openPage(`/reports/audit?${range}`);
  renderScreen(<AuditPage />, { user: admin });
  expect(rowOf(await screen.findByText('Ada')).getByText('login')).toBeTruthy();
  expect(rowOf(screen.getByText('gone@fleet.test')).getByText('edit')).toBeTruthy();
});

test('scheduled reports can be removed', async () => {
  calendarsActions.refresh([{ id: 3, name: 'Mondays', data: '', attributes: {} }]);
  let items = [
    { id: 1, type: 'route', description: 'Weekly', calendarId: 3, attributes: {} },
    { id: 2, type: 'stops', description: 'No calendar', calendarId: 9, attributes: {} },
  ];
  fakeApi({
    'GET reports': () => items,
    'DELETE reports/1': () => {
      items = items.slice(1);
      return new Response(null, { status: 204 });
    },
  });
  openPage('/reports/scheduled');
  renderScreen(<ScheduledPage />, { user });
  const row = rowOf(await screen.findByText('Weekly'));
  expect(row.getByText('Positions')).toBeTruthy();
  expect(row.getByText('Mondays')).toBeTruthy();
  const actor = userEvent.setup();
  await actor.click(row.getByRole('button', { name: 'Remove' }));
  await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remove' }));
  await waitFor(() => expect(screen.queryAllByText('Weekly')).toHaveLength(0));
  expect(screen.getByText('No calendar')).toBeTruthy();
});

test('logs run while the page is open and lead to a new device', async () => {
  openPage('/reports/logs');
  const { unmount } = renderScreen(<LogsPage />, { user });
  await screen.findByText('No data');
  expect(useSessionStore.getState().includeLogs).toBe(true);
  act(() =>
    sessionActions.updateLogs([
      { protocol: 'osmand', uniqueId: 'known', deviceId: 1, data: '0a0b' },
      { protocol: 'h02', uniqueId: 'new one', deviceId: 0, data: '*HQ' },
    ]),
  );
  expect(rowOf(screen.getByText('known')).queryByRole('button')).toBeNull();
  const actor = userEvent.setup();
  const follow = screen.getByRole('button', { name: 'Scroll to new messages' });
  await actor.click(follow);
  expect(follow.getAttribute('aria-pressed')).toBe('true');
  await actor.click(rowOf(screen.getByText('new one')).getByRole('button', { name: 'Register' }));
  expect(visited).toEqual(['/settings/device?uniqueId=new+one']);
  unmount();
  expect(useSessionStore.getState().includeLogs).toBe(false);
});
