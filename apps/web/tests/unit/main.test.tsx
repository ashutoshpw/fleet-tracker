import { describe, expect, test } from 'bun:test';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { buildSegments, MotionController } from '@/components/app/MotionController';
import { StatusCard } from '@/components/common/StatusCard';
import { VirtualList } from '@/components/common/VirtualList';
import { emptyFilter, filterDevices } from '@/features/main/device-filter';
import { EventsDrawer } from '@/features/main/EventsDrawer';
import MainPage from '@/features/main/MainPage';
import type { Device } from '@/lib/types';
import {
  devicesActions,
  eventsActions,
  geofencesActions,
  groupsActions,
  sessionActions,
  useDevicesStore,
  useEventsStore,
  useMotionStore,
} from '@/store';
import { fakeApi } from '../support/fake-api';
import { installFakeMap } from '../support/fake-map';
import { device, event, position, user } from '../support/fixtures';
import { renderScreen } from '../support/render';
import { visited } from '../support/setup';

const byId = <T extends { id: number }>(items: T[]) =>
  Object.fromEntries(items.map((item) => [item.id, item]));

describe('the device filter', () => {
  const group = (id: number, groupId: number) => ({ id, groupId, name: `G${id}`, attributes: {} });
  const devices = byId([
    device(1, { name: 'Van', groupId: 3, lastUpdate: '2026-01-01T00:00:00Z' }),
    device(2, {
      name: 'bus',
      status: 'offline',
      phone: '+91 98',
      lastUpdate: '2026-01-02T00:00:00Z',
    }),
    device(3, { name: 'Car', status: 'unknown', groupId: 1 }),
  ]);
  const run = (changes: Partial<Parameters<typeof filterDevices>[0]>) =>
    filterDevices({
      devices,
      groups: byId([group(1, 0), group(2, 1), group(3, 2)]),
      positions: { 1: position(1, { geofenceIds: [7] }), 2: position(2) },
      keyword: '',
      filter: emptyFilter,
      sort: '',
      ...changes,
    }).map((it) => it.id);

  test('searches in names, identifiers and phone numbers', () => {
    expect(run({})).toEqual([1, 2, 3]);
    expect(run({ keyword: 'VAN' })).toEqual([1]);
    expect(run({ keyword: 'unique-3' })).toEqual([3]);
    expect(run({ keyword: '98' })).toEqual([2]);
  });

  test('goes by state, group with its groups inside, and geofence', () => {
    expect(run({ filter: { ...emptyFilter, statuses: ['offline', 'unknown'] } })).toEqual([2, 3]);
    expect(run({ filter: { ...emptyFilter, groups: [1] } })).toEqual([1, 3]);
    expect(run({ filter: { ...emptyFilter, groups: [2] } })).toEqual([1]);
    expect(run({ filter: { ...emptyFilter, geofences: [7] } })).toEqual([1]);
    expect(run({ filter: { statuses: ['offline'], groups: [1], geofences: [] } })).toEqual([]);
  });

  test('survives groups that contain each other', () => {
    const groups = byId([group(1, 3), group(2, 1), group(3, 2)]);
    expect(run({ groups, filter: { ...emptyFilter, groups: [9] } })).toEqual([]);
  });

  test('sorts by name or by the latest report', () => {
    expect(run({ sort: 'name' })).toEqual([2, 3, 1]);
    expect(run({ sort: 'lastUpdate' })).toEqual([2, 1, 3]);
  });
});

test('a long list only draws the rows in view', () => {
  const items = Array.from({ length: 5000 }, (_, id) => ({ id }));
  const { container } = render(
    <VirtualList
      items={items}
      rowHeight={60}
      keyOf={(item) => item.id}
      renderRow={(item) => `Row ${item.id}`}
      label="Rows"
    />,
  );
  const rows = () => screen.getAllByRole('listitem').map((row) => row.textContent);
  expect(rows()[0]).toBe('Row 0');
  expect(rows().length).toBeLessThan(30);
  const list = container.firstElementChild as HTMLElement;
  list.scrollTop = 60_000;
  fireEvent.scroll(list);
  expect(rows()).toContain('Row 1000');
  expect(rows()).not.toContain('Row 0');
  expect(screen.getByText('Row 1000').getAttribute('aria-posinset')).toBe('1001');
});

describe('the motion bar', () => {
  const at = (type: string, minute: number) => ({
    type,
    eventTime: new Date(minute * 60_000).toISOString(),
  });
  const minutes = (...events: ReturnType<typeof at>[]) =>
    buildSegments(events, 0, 60 * 60_000).map(({ type, value }) => [type, value / 60_000]);

  test('is filled from the first to the last minute', () => {
    expect(minutes()).toEqual([['stopped', 60]]);
    expect(minutes(at('deviceMoving', 10), at('deviceStopped', 30))).toEqual([
      ['stopped', 10],
      ['moving', 20],
      ['stopped', 30],
    ]);
    // It must have been moving before it stopped.
    expect(minutes(at('deviceStopped', 15))).toEqual([
      ['moving', 15],
      ['stopped', 45],
    ]);
  });

  test('is only loaded when it is shown, and allowed', async () => {
    const calls = fakeApi({ 'GET reports/events': [event(1, { type: 'deviceMoving' })] });
    const attributes = { language: 'en', deviceSecondary: 'motion' };
    renderScreen(<MotionController />, { user: { attributes, disableReports: true } });
    await act(async () => undefined);
    expect(calls).toEqual([]);
    act(() => sessionActions.updateUser(user({ attributes })));
    await waitFor(() => expect(Object.keys(useMotionStore.getState().items)).toEqual(['1']));
    expect(calls[0]?.path).toMatch(/type=deviceMoving&type=deviceStopped$/);
  });
});

describe('the main page', () => {
  const show = async (devices: Device[], user = {}) => {
    installFakeMap();
    fakeApi({ 'GET devices': devices, 'GET points/kml': () => new Response('<kml/>') });
    devicesActions.refresh(devices);
    sessionActions.updatePositions(
      devices.map((it) =>
        position(it.id, {
          attributes: { batteryLevel: 50, ignition: true, alarm: 'sos' },
          address: 'Main Street 1',
        }),
      ),
    );
    renderScreen(<MainPage />, { user });
    return screen.findByRole('list', { name: 'Devices' });
  };

  test('lists devices with their state, and opens the card of the one that is clicked', async () => {
    const list = await show([device(1, { name: 'Van' }), device(2, { name: 'Bus' })]);
    const row = within(list).getByRole('button', { name: /Van/ });
    expect(within(row).getByText('Online')).toBeTruthy();
    expect(within(row).getByRole('img', { name: 'Battery Level: 50%' })).toBeTruthy();
    expect(within(row).getByRole('img', { name: 'Ignition: Yes' })).toBeTruthy();
    expect(within(row).getByRole('img', { name: 'Alarm: SOS' })).toBeTruthy();
    const actor = userEvent.setup();
    await actor.click(row);
    const card = screen.getByRole('region', { name: 'Van' });
    expect(within(card).getByText('Main Street 1')).toBeTruthy();
    await actor.click(within(card).getByRole('button', { name: 'Close' }));
    expect(useDevicesStore.getState().selectedId).toBeNull();
    expect(screen.queryAllByRole('region').length).toBe(0);
  });

  test('searches, and offers matches while the list is closed', async () => {
    await show(
      ['Van 1', 'Van 2', 'Van 3', 'Van 4', 'Bus'].map((name, id) => device(id + 1, { name })),
    );
    const actor = userEvent.setup();
    const search = screen.getByRole('searchbox', { name: 'Search Devices' });
    await actor.type(search, 'van');
    expect(screen.queryAllByText('Bus').length).toBe(0);
    await actor.click(screen.getByRole('button', { name: 'Hide devices' }));
    await actor.click(search);
    // Three matches and a button for the rest. The list behind it is hidden, but still there.
    await actor.click(screen.getByRole('button', { name: 'All Devices' }));
    expect(screen.getByRole('button', { name: 'Hide devices' })).toBeTruthy();
  });

  test('filters by state and remembers it', async () => {
    const list = await show([
      device(1, { name: 'Van' }),
      device(2, { name: 'Bus', status: 'offline' }),
    ]);
    const actor = userEvent.setup();
    expect(screen.queryByTestId('filter-active')).toBeNull();
    await actor.click(screen.getByRole('button', { name: 'Filter' }));
    await actor.click(screen.getByRole('combobox', { name: 'Status' }));
    await actor.click(screen.getByRole('option', { name: 'Offline (1)' }));
    expect(within(list).queryAllByText('Van').length).toBe(0);
    expect(screen.getByTestId('filter-active')).toBeTruthy();
    expect(JSON.parse(window.localStorage.getItem('deviceFilter')!).statuses).toEqual(['offline']);
  });

  test('shows what the settings choose for each device', async () => {
    geofencesActions.refresh([
      { id: 7, name: 'Depot', area: '', attributes: {}, calendarId: 0, description: null },
    ]);
    const list = await show([device(1, { name: 'Van', phone: '123' })], {
      attributes: { language: 'en', devicePrimary: 'phone', deviceSecondary: 'geofenceIds' },
    });
    act(() => sessionActions.updatePositions([position(1, { geofenceIds: [7] })]));
    expect(within(list).getByText('123')).toBeTruthy();
    expect(await within(list).findByText(/Depot/)).toBeTruthy();
  });

  test('leaves out what the administrator has switched off', async () => {
    fakeApi({});
    const { container } = installFakeMap();
    devicesActions.refresh([device(1)]);
    devicesActions.selectId(1);
    renderScreen(<MainPage />, {
      server: {
        attributes: {
          'ui.disableDeviceList': true,
          'ui.disableStatusCard': true,
          'ui.disableTabs': true,
        },
      },
    });
    await waitFor(() => expect(container.isConnected).toBe(true));
    expect(screen.queryByRole('searchbox')).toBeNull();
    expect(screen.queryByRole('region')).toBeNull();
    expect(screen.queryByRole('navigation')).toBeNull();
  });
});

describe('the status card', () => {
  const card = (user = {}, protocol = 'osmand') => {
    devicesActions.refresh([device(1, { name: 'Van' })]);
    const onClose = () => devicesActions.selectId(null);
    renderScreen(
      <StatusCard deviceId={1} position={position(1, { protocol })} onClose={onClose} />,
      { user },
    );
    return screen.findByRole('region', { name: 'Van' });
  };

  test('links to other pages', async () => {
    const region = await card();
    const actor = userEvent.setup();
    for (const name of ['Replay', 'Command', 'Edit']) {
      await actor.click(within(region).getByRole('button', { name }));
    }
    expect(visited).toEqual([
      '/replay?deviceId=1',
      '/settings/device/1/command',
      '/settings/device/1',
    ]);
    expect(within(region).getByText('More Details').getAttribute('href')).toBe('/position/100');
  });

  test('makes a geofence at the place of the device', async () => {
    const calls = fakeApi({
      'POST geofences': { id: 9 },
      'POST permissions': () => new Response(null, { status: 204 }),
    });
    const region = await card();
    const actor = userEvent.setup();
    await actor.click(within(region).getByRole('button', { name: 'Extra' }));
    expect(screen.getByRole('menuitem', { name: 'Live Video' }).getAttribute('aria-disabled')).toBe(
      'true',
    );
    expect(screen.getByRole('menuitem', { name: 'Google Maps' }).getAttribute('href')).toBe(
      'https://www.google.com/maps/search/?api=1&query=28.6%2C77.2',
    );
    await actor.click(screen.getByRole('menuitem', { name: 'Create Geofence' }));
    await waitFor(() => expect(visited).toEqual(['/settings/geofence/9']));
    expect(calls.map((call) => call.body)).toEqual([
      { name: 'Geofence', area: 'CIRCLE (28.6 77.2, 50)' },
      { deviceId: 1, geofenceId: 9 },
    ]);
  });

  test('removes a device after asking', async () => {
    fakeApi({
      'DELETE devices/1': () => new Response(null, { status: 204 }),
      'GET devices': [],
    });
    const region = await card();
    const actor = userEvent.setup();
    await actor.click(within(region).getByRole('button', { name: 'Remove' }));
    await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remove' }));
    await waitFor(() => expect(Object.keys(useDevicesStore.getState().items)).toEqual([]));
  });

  test('does not offer changes to people who may not make them', async () => {
    const region = await card({ readonly: true });
    const button = (name: string) =>
      within(region).getByRole<HTMLButtonElement>('button', { name }).disabled;
    expect([button('Edit'), button('Remove'), button('Replay')]).toEqual([true, true, false]);
    await userEvent.setup().click(within(region).getByRole('button', { name: 'Extra' }));
    expect(screen.queryByRole('menuitem', { name: 'Create Geofence' })).toBeNull();
  });
});

test('events can be opened and cleared', async () => {
  devicesActions.refresh([device(1, { name: 'Van' })]);
  groupsActions.refresh([]);
  eventsActions.add([
    event(1),
    event(2, { type: 'alarm', attributes: { alarm: 'sos' } }),
    event(0, { type: 'textMessage' }),
  ]);
  renderScreen(<EventsDrawer open onClose={() => undefined} />);
  const actor = userEvent.setup();
  await actor.click(await screen.findByRole('button', { name: /Van • Alarm SOS/ }));
  expect(visited).toEqual(['/event/2']);
  expect(screen.getByRole<HTMLButtonElement>('button', { name: /Text message/i }).disabled).toBe(
    true,
  );
  await actor.click(screen.getAllByRole('button', { name: 'Remove' })[0]!);
  expect(useEventsStore.getState().items.map((it) => it.id)).toEqual([2, 0]);
  await actor.click(screen.getByRole('button', { name: 'Clear' }));
  expect(screen.getByText('No data')).toBeTruthy();
});
