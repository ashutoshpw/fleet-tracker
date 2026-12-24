/** Creates, changes and removes one of each through the settings pages. See app.test.tsx. */
import {
  afterAll,
  beforeAll,
  beforeEach,
  describe,
  expect,
  setDefaultTimeout,
  test,
} from 'bun:test';
import type { ComponentType, ReactElement } from 'react';
import { cleanup, configure, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { AppShell } from '@/components/app/AppShell';
import { Providers } from '@/components/app/Providers';
import AccumulatorsPage from '@/features/settings/AccumulatorsPage';
import AnnouncementPage from '@/features/settings/AnnouncementPage';
import CalendarPage from '@/features/settings/CalendarPage';
import CalendarsPage from '@/features/settings/CalendarsPage';
import CommandDevicePage from '@/features/settings/CommandDevicePage';
import CommandGroupPage from '@/features/settings/CommandGroupPage';
import CommandPage from '@/features/settings/CommandPage';
import CommandsPage from '@/features/settings/CommandsPage';
import ComputedAttributePage from '@/features/settings/ComputedAttributePage';
import ComputedAttributesPage from '@/features/settings/ComputedAttributesPage';
import DeviceConnectionsPage from '@/features/settings/DeviceConnectionsPage';
import DevicePage from '@/features/settings/DevicePage';
import DevicesPage from '@/features/settings/DevicesPage';
import DriverPage from '@/features/settings/DriverPage';
import DriversPage from '@/features/settings/DriversPage';
import GeofencePage from '@/features/settings/GeofencePage';
import GroupConnectionsPage from '@/features/settings/GroupConnectionsPage';
import MaintenancePage from '@/features/settings/MaintenancePage';
import MaintenancesPage from '@/features/settings/MaintenancesPage';
import NotificationPage from '@/features/settings/NotificationPage';
import NotificationsPage from '@/features/settings/NotificationsPage';
import PointPage from '@/features/settings/PointPage';
import PreferencesPage from '@/features/settings/PreferencesPage';
import ProtocolsPage from '@/features/settings/ProtocolsPage';
import ServerPage from '@/features/settings/ServerPage';
import SharePage from '@/features/settings/SharePage';
import TenantPage from '@/features/settings/TenantPage';
import TenantsPage from '@/features/settings/TenantsPage';
import UserConnectionsPage from '@/features/settings/UserConnectionsPage';
import UserPage from '@/features/settings/UserPage';
import UsersPage from '@/features/settings/UsersPage';
import { api, type ResourceName } from '@/lib/api';
import type { Device, Group } from '@/lib/types';
import { useMessagesStore, useSessionStore } from '@/store';
import { appUrl, openPage, visited } from '../support/setup';

setDefaultTimeout(60_000);
configure({ asyncUtilTimeout: 10_000 });

const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';

const available = await fetch(`${appUrl}/api/server`).then(
  (response) => response.ok,
  () => false,
);

const messages = () => useMessagesStore.getState().messages.map((it) => it.message);
const button = (name: string) => screen.getByRole<HTMLButtonElement>('button', { name });
type Actor = ReturnType<typeof userEvent.setup>;

const open = async (path: string, page: ReactElement, params: Record<string, string> = {}) => {
  cleanup();
  visited.length = 0;
  openPage(path, params);
  render(
    <Providers>
      <AppShell>{page}</AppShell>
    </Providers>,
  );
  await screen.findByRole('main');
};

const choose = async (actor: Actor, label: string, ...options: string[]) => {
  await actor.click(await screen.findByRole('combobox', { name: label }));
  for (const name of options) {
    await actor.click(await screen.findByRole('option', { name }));
  }
  if (screen.queryByRole('listbox')) {
    await actor.keyboard('{Escape}');
  }
};

const save = async (actor: Actor) => {
  await waitFor(() => expect(button('Save').disabled).toBe(false));
  await actor.click(button('Save'));
  await waitFor(() => expect(visited).toEqual(['back']));
};

const section = async (actor: Actor, name: string) =>
  actor.click(await screen.findByRole('button', { name, expanded: false }));

describe.skipIf(!available)('settings with a real server', () => {
  const stamp = `Check ${Date.now()}`;
  let device: Device;
  let group: Group;

  beforeAll(async () => {
    process.env.NEXT_PUBLIC_FLEET_SOCKET_URL =
      process.env.TRACCAR_SOCKET_URL ?? 'ws://localhost:8082/api/socket';
    await api.session.login(email, password);
    group = await api.create('groups', { name: stamp, attributes: {} });
    device = await api.create('devices', {
      name: stamp,
      uniqueId: `check-${Date.now()}`,
      groupId: group.id,
      attributes: {},
    });
  });
  afterAll(async () => {
    cleanup();
    await api.remove('devices', device.id);
    await api.remove('groups', group.id);
  });
  beforeEach(() => window.localStorage.setItem('language', '"en"'));

  /** Finds the item by its name in the list and removes it there. */
  const removeInList = async (actor: Actor, path: string, List: ComponentType, name = stamp) => {
    await open(path, <List />);
    await actor.type(await screen.findByRole('searchbox'), name);
    const row = (await screen.findByText(name)).closest('tr')!;
    await actor.click(within(row).getByRole('button', { name: 'Remove' }));
    await actor.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
    );
    await waitFor(() => expect(screen.queryAllByText(name).length).toBe(0));
    expect(messages()).toEqual([]);
  };
  const latest = async (name: ResourceName) => (await api.list(name)).at(-1)!.id;

  test('a driver', async () => {
    const actor = userEvent.setup();
    await open('/settings/driver', <DriverPage />);
    await actor.type(await screen.findByLabelText('Name'), stamp);
    await actor.type(screen.getByLabelText('Identifier'), `id-${stamp}`);
    await save(actor);
    await removeInList(actor, '/settings/drivers', DriversPage);
  });

  test('a calendar', async () => {
    const actor = userEvent.setup();
    await open('/settings/calendar', <CalendarPage />);
    await actor.type(await screen.findByLabelText('Name'), stamp);
    await choose(actor, 'Recurrence', 'Monthly');
    await save(actor);
    const id = String(await latest('calendars'));
    await open(`/settings/calendar/${id}`, <CalendarPage />, { id });
    expect(await screen.findByRole('combobox', { name: 'Days' })).toBeTruthy();
    await removeInList(actor, '/settings/calendars', CalendarsPage);
  });

  test('maintenance', async () => {
    const actor = userEvent.setup();
    await open('/settings/maintenance', <MaintenancePage />);
    await actor.type(await screen.findByLabelText('Name'), stamp);
    await choose(actor, 'Type', 'Engine Hours');
    await actor.type(screen.getByLabelText('Start (hours)'), '100');
    await actor.type(screen.getByLabelText('Period (hours)'), '50');
    await save(actor);
    await removeInList(actor, '/settings/maintenances', MaintenancesPage);
  });

  test('a saved command', async () => {
    const actor = userEvent.setup();
    await open('/settings/command', <CommandPage />);
    await actor.type(await screen.findByLabelText('Description'), stamp);
    await choose(actor, 'Type', 'Custom Command');
    await actor.type(screen.getByLabelText('Data'), 'ping');
    await save(actor);
    await removeInList(actor, '/settings/commands', CommandsPage);
  });

  test('a computed attribute, after testing it', async () => {
    const actor = userEvent.setup();
    const [van] = await api.list('devices', { keyword: 'Van 1' });
    await open('/settings/attribute', <ComputedAttributePage />);
    await actor.type(await screen.findByLabelText('Description'), stamp);
    await choose(actor, 'Attribute', 'Fuel');
    await actor.type(screen.getByLabelText('Expression'), '6 * 7');
    if (van) {
      await section(actor, 'Test');
      await choose(actor, 'Device', van.name);
      await actor.click(button('Test Expression'));
      await waitFor(() => expect(messages()).toEqual(['42']));
      useMessagesStore.setState({ messages: [] });
    }
    await save(actor);
    await removeInList(actor, '/settings/attributes', ComputedAttributesPage);
  });

  test('a notification', async () => {
    const actor = userEvent.setup();
    await open('/settings/notification', <NotificationPage />);
    await choose(actor, 'Type', 'Alarm');
    await choose(actor, 'Alarms', 'SOS');
    await choose(actor, 'Channels', 'Web');
    await actor.click(button('Test Channels'));
    // The browser gets it over the live socket.
    await waitFor(() => expect(messages()).toEqual(['test']));
    useMessagesStore.setState({ messages: [] });
    await section(actor, 'Extra');
    await actor.type(screen.getByLabelText('Description'), stamp);
    await save(actor);
    await removeInList(actor, '/settings/notifications', NotificationsPage);
  });

  test('a geofence and a point of interest', async () => {
    const actor = userEvent.setup();
    const geofence = await api.create('geofences', { name: 'x', area: 'CIRCLE (1 1, 10)' });
    const point = await api.create('points', { name: 'x', latitude: 1, longitude: 1 });
    const cases = [
      ['geofence', 'geofences', geofence.id, <GeofencePage key="geofence" />],
      ['point', 'points', point.id, <PointPage key="point" />],
    ] as const;
    try {
      for (const [path, resource, id, page] of cases) {
        await open(`/settings/${path}/${id}`, page, { id: String(id) });
        const name = await screen.findByLabelText('Name');
        await actor.clear(name);
        await actor.type(name, stamp);
        await save(actor);
        expect((await api.list(resource)).find((it) => it.id === id)?.name).toBe(stamp);
      }
    } finally {
      await api.remove('geofences', geofence.id);
      await api.remove('points', point.id);
    }
    expect(messages()).toEqual([]);
  });

  test('a device with a picture and a unit', async () => {
    const actor = userEvent.setup();
    const id = String(device.id);
    await open(`/settings/device/${id}`, <DevicePage />, { id });
    await section(actor, 'Device Image');
    const [icon] = document.querySelectorAll<HTMLInputElement>('input[type=file]');
    await actor.upload(icon!, new File(['x'], 'icon.png', { type: 'image/png' }));
    await waitFor(() => expect(screen.queryAllByText('Select File').length).toBe(1));
    await section(actor, 'Extra');
    await actor.type(screen.getByLabelText('Model'), 'FMB120');
    await save(actor);
    const saved = await api.get('devices', id);
    expect(saved.model).toBe('FMB120');
    expect(saved.attributes.deviceIcon).toBeTruthy();

    await open('/settings/devices', <DevicesPage />);
    await actor.type(await screen.findByRole('searchbox'), stamp);
    const row = (await screen.findByText('FMB120')).closest('tr')!;
    expect(within(row).getAllByText(stamp).length).toBe(2);
    expect(messages()).toEqual([]);
  });

  test('links of a device, a group and a user', async () => {
    const actor = userEvent.setup();
    const driver = await api.create('drivers', { name: stamp, uniqueId: stamp });
    const title = `${stamp} (${stamp})`;
    const userId = String(useSessionStore.getState().user?.id ?? (await api.session.current())?.id);
    try {
      const pages = [
        ['device', device.id, <DeviceConnectionsPage key="device" />],
        ['group', group.id, <GroupConnectionsPage key="group" />],
      ] as const;
      for (const [owner, id, page] of pages) {
        await open(`/settings/${owner}/${id}/connections`, page, { id: String(id) });
        await choose(actor, 'Drivers', title);
        await waitFor(() => expect(messages()).toEqual(['Saved']));
        useMessagesStore.setState({ messages: [] });
        const linked = await api.list('drivers', { [`${owner}Id`]: id });
        expect(linked.map((it) => it.id)).toEqual([driver.id]);
      }
      const path = `/settings/user/${userId}/connections`;
      await open(path, <UserConnectionsPage />, { id: userId });
      expect(screen.getAllByRole('combobox').length).toBe(11);
      await actor.click(screen.getByRole('combobox', { name: 'Devices' }));
      const option = `${device.name} (${device.uniqueId})`;
      expect(await screen.findByRole('option', { name: option })).toBeTruthy();
    } finally {
      await api.remove('drivers', driver.id);
    }
    expect(messages()).toEqual([]);
  });

  test('a share link of a device and of a group', async () => {
    const actor = userEvent.setup();
    for (const [type, { id }] of [
      ['device', device],
      ['group', group],
    ] as const) {
      await open(`/settings/${type}/${id}/share`, <SharePage type={type} />, { id: String(id) });
      await waitFor(() => expect(button('Show').disabled).toBe(false));
      await actor.click(button('Show'));
      const link = screen.getByLabelText<HTMLInputElement>('Link');
      await waitFor(() => expect(link.value).toContain('/?token='));
      await actor.click(button('Remove'));
      await actor.click(
        within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
      );
      await waitFor(() => expect(link.value).toBe(''));
    }
    expect(messages()).toEqual([]);
  });

  test('the forms for commands of a device and a group', async () => {
    const actor = userEvent.setup();
    const id = String(device.id);
    await open(`/settings/device/${id}/command`, <CommandDevicePage />, { id });
    await choose(actor, 'Type', 'Custom Command');
    await actor.type(screen.getByLabelText('Data'), 'ping');
    await actor.click(button('Send'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(messages()).toEqual(['Command queued']);
    useMessagesStore.setState({ messages: [] });

    await open(`/settings/group/${group.id}/command`, <CommandGroupPage />, {
      id: String(group.id),
    });
    await actor.type(await screen.findByLabelText('Data'), 'ping');
    await actor.click(button('Send'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(messages()).toEqual(['Command queued']);
    useMessagesStore.setState({ messages: [] });
  });

  test('accumulators', async () => {
    const actor = userEvent.setup();
    const [van] = await api.list('devices', { keyword: 'Bike 3' });
    const deviceId = String(van?.id);
    await open(`/settings/accumulators/${deviceId}`, <AccumulatorsPage />, { deviceId });
    const distance = await screen.findByLabelText<HTMLInputElement>(/^Total Distance/);
    await save(actor);
    expect(Number(distance.value)).toBeGreaterThan(0);
    expect(messages()).toEqual([]);
  });

  test('a user', async () => {
    const actor = userEvent.setup();
    const address = `check-${Date.now()}@fleet.test`;
    await open('/settings/user', <UserPage />);
    await actor.type(await screen.findByLabelText('Name'), stamp);
    await actor.type(screen.getByLabelText('Email'), address);
    await actor.type(screen.getByLabelText('Password'), 'secret');
    await section(actor, 'Preferences');
    await actor.click(await screen.findByRole('combobox', { name: 'Timezone' }));
    await actor.type(await screen.findByPlaceholderText('Search'), 'kolkata');
    await actor.click(await screen.findByRole('option', { name: 'Asia/Kolkata' }));
    await save(actor);
    const [created] = await api.list('users', { keyword: address });
    expect(created?.deviceLimit).toBe(-1);
    expect(created?.attributes.timezone).toBe('Asia/Kolkata');
    await removeInList(actor, '/settings/users', UsersPage);
  });

  test('preferences, protocols, the server and announcements', async () => {
    const actor = userEvent.setup();
    await open('/settings/preferences', <PreferencesPage />);
    await section(actor, 'Token');
    await actor.click(button('Generate'));
    const token = screen
      .getAllByLabelText<HTMLTextAreaElement>('Token')
      .find((element) => element.tagName === 'TEXTAREA')!;
    await waitFor(() => expect(token.value.length).toBeGreaterThan(20));
    await save(actor);

    await open('/settings/protocols', <ProtocolsPage />);
    await screen.findByText('osmand');

    await open('/settings/server', <ServerPage />);
    await section(actor, 'File');
    const name = `${stamp}.txt`;
    const input = document.querySelector<HTMLInputElement>('input[type=file]')!;
    await actor.upload(input, new File(['x'], name));
    const row = (await screen.findByText(name)).closest('li')!;
    await actor.click(within(row).getByRole('button', { name: 'Remove' }));
    await actor.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
    );
    await waitFor(() => expect(screen.queryAllByText(name).length).toBe(0));
    await save(actor);

    await open('/settings/announcement', <AnnouncementPage />);
    await actor.click(await screen.findByRole('combobox', { name: 'Users' }));
    expect(await screen.findAllByRole('option')).toBeTruthy();
    expect(messages()).toEqual([]);
  });

  /** Only the Fleet API has organizations, and only a platform administrator can see them. */
  test('an organization', async () => {
    if (!(await api.fleetAccount())?.platformAdmin) {
      console.warn('Skipped: no platform administrator at this server');
      return;
    }
    const actor = userEvent.setup();
    await open('/settings/tenant', <TenantPage />);
    const [name] = await screen.findAllByLabelText('Name');
    await actor.type(name!, stamp);
    await actor.type(screen.getByLabelText('Email'), `boss-${Date.now()}@fleet.test`);
    await save(actor);

    const id = String((await api.list('fleet/tenants')).find((it) => it.name === stamp)?.id);
    await open(`/settings/tenant/${id}`, <TenantPage />, { id });
    await actor.click(await screen.findByLabelText('Disabled'));
    await save(actor);
    expect((await api.get('fleet/tenants', id)).disabled).toBe(true);

    await open('/settings/tenants', <TenantsPage />);
    const row = (await screen.findByText(stamp)).closest('tr')!;
    await actor.click(within(row).getByRole('button', { name: 'Remove' }));
    const dialog = within(await screen.findByRole('dialog'));
    await actor.type(dialog.getByLabelText(/to confirm$/), stamp);
    await actor.click(dialog.getByRole('button', { name: 'Remove' }));
    await waitFor(() => expect(screen.queryAllByText(stamp).length).toBe(0));
    expect(messages()).toEqual([]);
  });
});
