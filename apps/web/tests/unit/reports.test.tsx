import { expect, test } from 'bun:test';
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import TripReportPage from '@/features/reports/TripReportPage';
import { devicesActions } from '@/store';
import { fakeApi } from '../support/fake-api';
import { device } from '../support/fixtures';
import { renderScreen } from '../support/render';
import { openPage, visited } from '../support/setup';

const trip = {
  deviceId: 1,
  deviceName: 'Van',
  distance: 12000,
  averageSpeed: 20,
  maxSpeed: 40,
  spentFuel: 0,
  startOdometer: 0,
  endOdometer: 12000,
  startTime: '2026-01-01T08:00:00.000+00:00',
  endTime: '2026-01-01T09:00:00.000+00:00',
  business: false,
  startPositionId: 11,
  endPositionId: 12,
  startLat: 1,
  startLon: 2,
  endLat: 3,
  endLon: 4,
  startAddress: null,
  endAddress: null,
  duration: 3600000,
  driverUniqueId: null,
  driverName: null,
};

test('a report runs when it is asked for and keeps its query in the address', async () => {
  const calls = fakeApi({ 'GET reports/trips': [trip] });
  devicesActions.refresh([device(1, { name: 'Van' }), device(2)]);
  openPage('/reports/trips?deviceId=1');
  renderScreen(<TripReportPage />, { user: { attributes: { language: 'en', speedUnit: 'kmh' } } });
  const actor = userEvent.setup();
  await screen.findByText('Choose what to show above to see the report.');
  expect(calls).toHaveLength(0);

  await actor.click(screen.getByRole('button', { name: 'Show' }));
  const row = (await screen.findByText('12.00 km')).closest('tr')!;
  expect(within(row).getByText('Van')).toBeTruthy();
  expect(within(row).getByText('37.04 km/h')).toBeTruthy();
  const query = new URLSearchParams(calls[0]?.path.split('?')[1]);
  expect(query.getAll('deviceId')).toEqual(['1']);
  expect(new URLSearchParams(window.location.search).get('from')).toBe(query.get('from'));
  expect(new URLSearchParams(window.location.search).get('period')).toBe('day');

  await actor.click(within(row).getByRole('button', { name: 'Replay' }));
  expect(visited[0]).toStartWith('/replay?from=2026-01-01T08%3A00%3A00.000%2B00%3A00');
});

test('nothing can be shown before a device or group is chosen', async () => {
  fakeApi({});
  openPage('/reports/trips');
  renderScreen(<TripReportPage />);
  const show = await screen.findByRole<HTMLButtonElement>('button', { name: 'Show' });
  expect(show.disabled).toBe(true);
});

test('a report can be scheduled', async () => {
  const calls = fakeApi({
    'GET calendars': [{ id: 3, name: 'Mondays', data: '', attributes: {} }],
    'POST reports': { id: 8 },
    'POST permissions/bulk': () => new Response(null, { status: 204 }),
  });
  devicesActions.refresh([device(1, { name: 'Van' })]);
  openPage('/reports/trips?deviceId=1&groupId=4');
  renderScreen(<TripReportPage />);
  const actor = userEvent.setup();
  await actor.click(await screen.findByRole('button', { name: 'Actions' }));
  await actor.click(await screen.findByRole('menuitem', { name: 'Schedule' }));
  await actor.type(await screen.findByLabelText('Description'), 'Weekly');
  await actor.click(screen.getByRole('combobox', { name: 'Calendar' }));
  await actor.click(await screen.findByRole('option', { name: 'Mondays' }));
  await actor.click(screen.getByRole('button', { name: 'Schedule' }));
  await waitFor(() => expect(visited).toEqual(['/reports/scheduled']));
  expect(calls.filter((call) => call.method === 'POST').map((call) => call.body)).toEqual([
    { description: 'Weekly', calendarId: 3, attributes: {}, type: 'trips' },
    [{ deviceId: 1, reportId: 8 }],
    [{ groupId: 4, reportId: 8 }],
  ]);
});
