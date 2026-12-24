import { afterEach, describe, expect, test } from 'bun:test';
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import AccumulatorsPage from '@/features/settings/AccumulatorsPage';
import AnnouncementPage from '@/features/settings/AnnouncementPage';
import CalendarPage from '@/features/settings/CalendarPage';
import CommandDevicePage from '@/features/settings/CommandDevicePage';
import CommandGroupPage from '@/features/settings/CommandGroupPage';
import CommandsPage from '@/features/settings/CommandsPage';
import ComputedAttributePage from '@/features/settings/ComputedAttributePage';
import DevicePage from '@/features/settings/DevicePage';
import DevicesPage from '@/features/settings/DevicesPage';
import MaintenancePage from '@/features/settings/MaintenancePage';
import MaintenancesPage from '@/features/settings/MaintenancesPage';
import NotificationPage from '@/features/settings/NotificationPage';
import PreferencesPage from '@/features/settings/PreferencesPage';
import ProtocolsPage from '@/features/settings/ProtocolsPage';
import ServerPage from '@/features/settings/ServerPage';
import SharePage from '@/features/settings/SharePage';
import TenantPage from '@/features/settings/TenantPage';
import TenantsPage from '@/features/settings/TenantsPage';
import UserPage from '@/features/settings/UserPage';
import UsersPage from '@/features/settings/UsersPage';
import type { Attributes, Command } from '@/lib/types';
import { parseSimpleCalendar } from '@/lib/util/simple-calendar';
import { devicesActions, sessionActions, useMessagesStore } from '@/store';
import { fakeApi } from '../support/fake-api';
import * as fixtures from '../support/fixtures';
import { renderScreen } from '../support/render';
import { openPage, visited } from '../support/setup';

type Calls = ReturnType<typeof fakeApi>;

const echo = (call: { body: unknown }) => call.body;
const done = () => new Response(null, { status: 204 });
const find = (calls: Calls, method: string, path: string) =>
  calls.find((call) => call.method === method && call.path.startsWith(path));
const button = (name: string) => screen.getByRole<HTMLButtonElement>('button', { name });
const openSection = (actor: ReturnType<typeof userEvent.setup>, name: string) =>
  actor.click(screen.getByRole('button', { name, expanded: false }));
/** Opens a searchable list, presses the given options and closes it again. */
const choose = async (
  actor: ReturnType<typeof userEvent.setup>,
  label: string,
  ...options: string[]
) => {
  await actor.click(await screen.findByRole('combobox', { name: label }));
  for (const name of options) {
    await actor.click(await screen.findByRole('option', { name }));
  }
  if (screen.queryByRole('listbox')) {
    await actor.keyboard('{Escape}');
  }
};

describe('devices', () => {
  test('a manager sees every device, users on demand and the actions', async () => {
    const calls = fakeApi({
      'GET devices': [fixtures.device(1, { groupId: 7, expirationTime: null, model: 'FMB120' })],
      'GET users': [fixtures.user({ name: 'Ada' }), fixtures.user({ id: 2, name: 'Bob' })],
    });
    openPage('/settings/devices');
    renderScreen(<DevicesPage />, { user: { administrator: true } });
    const actor = userEvent.setup();
    const row = (await screen.findByText('FMB120')).closest('tr')!;
    await actor.click(within(row).getByRole('button', { name: 'Show' }));
    expect(await within(row).findByText('Ada, Bob')).toBeTruthy();
    await actor.click(screen.getByRole('switch', { name: 'All Devices' }));
    await waitFor(() => expect(calls.at(-1)?.path).toBe('devices?all=true&limit=50&offset=0'));
    await screen.findByText('FMB120');
    await actor.click(button('Connections'));
    expect(visited).toEqual(['/settings/device/1/connections']);
  });

  test('someone who may not change devices only gets their connections', async () => {
    fakeApi({ 'GET devices': [fixtures.device(1)] });
    openPage('/settings/devices');
    renderScreen(<DevicesPage />, { user: { deviceReadonly: true } });
    await screen.findByText('Device 1');
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Remove' })).toBeNull();
    expect(button('Connections')).toBeTruthy();
    expect(screen.getByRole('switch').hasAttribute('disabled')).toBe(true);
    expect(screen.queryByText('Users')).toBeNull();
  });

  test('a phone app opens a new device with its own identifier', async () => {
    const calls = fakeApi({
      'POST devices': (call: { body: object }) => ({ id: 9, ...call.body }),
    });
    openPage('/settings/device?uniqueId=555');
    renderScreen(<DevicePage />);
    const actor = userEvent.setup();
    expect((await screen.findByLabelText<HTMLInputElement>('Identifier')).disabled).toBe(true);
    await actor.type(screen.getByLabelText('Name'), 'Phone');
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(find(calls, 'POST', 'devices')?.body).toEqual({
      uniqueId: '555',
      name: 'Phone',
      attributes: {},
    });
  });

  test('a picture is uploaded at once and its name is saved with the device', async () => {
    const calls = fakeApi({
      'GET devices/1': fixtures.device(1, { attributes: { deviceIcon: 'old.png', note: 'x' } }),
      'POST devices/1/image': () => new Response('device.png'),
      'PUT devices/1': echo,
    });
    openPage('/settings/device/1', { id: '1' });
    const { container } = renderScreen(<DevicePage />);
    const actor = userEvent.setup();
    await waitFor(() =>
      expect(screen.getByLabelText<HTMLInputElement>('Name').value).toBe('Device 1'),
    );
    await openSection(actor, 'Device Image');
    const [, image] = container.querySelectorAll<HTMLInputElement>('input[type=file]');
    await actor.upload(image!, new File(['x'], 'photo.png', { type: 'image/png' }));
    await screen.findByText('device.png');
    await actor.click(screen.getAllByRole('button', { name: 'Clear' })[0]!);
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    const saved = find(calls, 'PUT', 'devices/1')?.body as { attributes: Attributes };
    expect(saved.attributes).toEqual({ note: 'x', deviceImage: 'device.png' });
  });

  test('accumulators are entered in hours and in the unit of the user', async () => {
    const calls = fakeApi({ 'PUT devices/3/accumulators': done });
    openPage('/settings/accumulators/3', { deviceId: '3' });
    renderScreen(<AccumulatorsPage />, {
      user: { attributes: { language: 'en', distanceUnit: 'mi' } },
    });
    sessionActions.updatePositions([
      fixtures.position(3, { attributes: { hours: 7_200_000, totalDistance: 1609.344 } }),
    ]);
    const actor = userEvent.setup();
    const hours = await screen.findByLabelText<HTMLInputElement>('Engine Hours');
    expect(hours.value).toBe('2');
    const distance = screen.getByLabelText<HTMLInputElement>('Total Distance (mi)');
    expect(distance.value).toBe('1');
    await actor.clear(distance);
    await actor.type(distance, '10');
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(find(calls, 'PUT', 'devices/3')?.body).toEqual({
      deviceId: 3,
      hours: 7_200_000,
      totalDistance: 16093.44,
    });
  });
});

describe('commands', () => {
  const saved = { id: 4, type: 'custom', description: 'Lock', attributes: { data: 'L' } };

  test('a new command is sent with the fields of its type', async () => {
    const calls = fakeApi({
      'GET commands/send?deviceId=3': [saved],
      'GET commands/types?deviceId=3': [{ type: 'custom' }, { type: 'positionPeriodic' }],
      'POST commands/send': (call: { body: Command }) => Response.json(call.body, { status: 202 }),
    });
    openPage('/settings/device/3/command', { id: '3' });
    renderScreen(<CommandDevicePage />);
    const actor = userEvent.setup();
    await choose(actor, 'Type', 'Periodic Reporting');
    const frequency = screen.getByLabelText('Frequency');
    await actor.clear(frequency);
    await actor.type(frequency, '30');
    await actor.click(screen.getByLabelText('No queue'));
    await actor.click(button('Send'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(find(calls, 'POST', 'commands/send')?.body).toEqual({
      type: 'positionPeriodic',
      deviceId: 3,
      attributes: { frequency: 30, noQueue: true },
    });
    expect(useMessagesStore.getState().messages[0]?.message).toBe('Command queued');
  });

  test('whoever is limited to saved commands can only send those', async () => {
    const calls = fakeApi({
      'GET commands/send?deviceId=3': [saved],
      'GET commands/4': saved,
      'POST commands/send': echo,
    });
    openPage('/settings/device/3/command', { id: '3' });
    renderScreen(<CommandDevicePage />, { user: { limitCommands: true } });
    const actor = userEvent.setup();
    await choose(actor, 'Type', 'Lock');
    await actor.click(button('Send'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(find(calls, 'GET', 'commands/types')).toBeUndefined();
    expect(find(calls, 'POST', 'commands/send')?.body).toEqual({ ...saved, deviceId: 3 });
  });

  test('a group gets a custom command', async () => {
    const calls = fakeApi({ 'POST commands/send': echo });
    openPage('/settings/group/5/command', { id: '5' });
    renderScreen(<CommandGroupPage />, { server: { textEnabled: true } });
    const actor = userEvent.setup();
    expect((await screen.findByRole<HTMLButtonElement>('button', { name: 'Send' })).disabled).toBe(
      true,
    );
    await actor.type(screen.getByLabelText('Data'), 'reboot');
    await actor.click(screen.getByLabelText('Send SMS'));
    await actor.click(button('Send'));
    await waitFor(() => expect(visited).toEqual(['back']));
    const call = find(calls, 'POST', 'commands/send');
    expect(call?.path).toBe('commands/send?groupId=5');
    expect(call?.body).toEqual({
      type: 'custom',
      textChannel: true,
      attributes: { data: 'reboot' },
    });
  });

  test('saved commands cannot be changed with limited commands', async () => {
    fakeApi({ 'GET commands': [saved] });
    openPage('/settings/commands');
    renderScreen(<CommandsPage />, { user: { limitCommands: true } });
    await screen.findByText('Lock');
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    expect(screen.queryByRole('link', { name: 'Add' })).toBeNull();
  });
});

test('a calendar is made weekly on chosen days', async () => {
  const calls = fakeApi({ 'POST calendars': echo, 'GET calendars': [] });
  openPage('/settings/calendar');
  renderScreen(<CalendarPage />);
  const actor = userEvent.setup();
  await actor.type(await screen.findByLabelText('Name'), 'Work');
  await actor.click(screen.getByRole('combobox', { name: 'Recurrence' }));
  await actor.click(await screen.findByRole('option', { name: 'Weekly' }));
  await choose(actor, 'Days', 'Monday', 'Sunday');
  await actor.click(button('Save'));
  await waitFor(() => expect(visited).toEqual(['back']));
  const { data } = find(calls, 'POST', 'calendars')?.body as { data: string };
  expect(parseSimpleCalendar(data)).toMatchObject({ frequency: 'WEEKLY', days: ['MO'] });
});

test('a computed attribute takes the type of a known attribute and can be tested', async () => {
  const calls = fakeApi({
    'GET devices': [fixtures.device(3)],
    'POST attributes/computed/test': () => new Response('42'),
    'POST attributes/computed': echo,
  });
  openPage('/settings/attribute');
  renderScreen(<ComputedAttributePage />, { user: { administrator: true } });
  const actor = userEvent.setup();
  await actor.type(await screen.findByLabelText('Description'), 'Fuel');
  await actor.type(screen.getByLabelText('Expression'), 'adc1 * 2');
  await choose(actor, 'Attribute', 'Fuel Used');
  await openSection(actor, 'Test');
  await choose(actor, 'Device', 'Device 3');
  await actor.click(button('Test Expression'));
  await waitFor(() => expect(useMessagesStore.getState().messages[0]?.message).toBe('42'));
  const expected = {
    description: 'Fuel',
    expression: 'adc1 * 2',
    attribute: 'fuelUsed',
    type: 'number',
  };
  const testCall = find(calls, 'POST', 'attributes/computed/test');
  expect(testCall?.path).toBe('attributes/computed/test?deviceId=3');
  expect(testCall?.body).toEqual(expected);
  await actor.click(button('Save'));
  await waitFor(() => expect(visited).toEqual(['back']));
  expect(calls.find(({ path }) => path === 'attributes/computed')?.body).toEqual(expected);
});

describe('maintenance', () => {
  test('is entered in the unit of the user, or as a date and days', async () => {
    const calls = fakeApi({ 'POST maintenance': echo, 'GET maintenance': [] });
    openPage('/settings/maintenance');
    renderScreen(<MaintenancePage />);
    const actor = userEvent.setup();
    await actor.type(await screen.findByLabelText('Name'), 'Oil');
    await choose(actor, 'Type', 'Fix Time');
    await actor.type(screen.getByLabelText('Start'), '2026-02-03');
    await actor.type(screen.getByLabelText('Period (days)'), '30');
    await choose(actor, 'Type', 'Odometer');
    await actor.type(screen.getByLabelText('Start (km)'), '1.5');
    expect(button('Save').disabled).toBe(true);
    await actor.type(screen.getByLabelText('Period (km)'), '10');
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(find(calls, 'POST', 'maintenance')?.body).toEqual({
      attributes: {},
      name: 'Oil',
      type: 'odometer',
      start: 1500,
      period: 10_000,
    });
  });

  test('is listed with units', async () => {
    fakeApi({
      'GET maintenance': [
        { id: 1, name: 'Oil', type: 'odometer', start: 0, period: 5000, attributes: {} },
        {
          id: 2,
          name: 'Tax',
          type: 'fixTime',
          start: new Date(2026, 1, 3).getTime(),
          period: 86_400_000 * 365,
          attributes: {},
        },
      ],
    });
    openPage('/settings/maintenances');
    renderScreen(<MaintenancesPage />);
    expect(await screen.findByText('5.00 km')).toBeTruthy();
    expect(screen.getByText('2026-02-03')).toBeTruthy();
    expect(screen.getByText('365 days')).toBeTruthy();
  });
});

test('a notification asks for what its type and channels need', async () => {
  const calls = fakeApi({
    'GET notifications/types': [{ type: 'alarm' }, { type: 'geofenceEnter' }],
    'GET notifications/notificators': [{ type: 'web' }, { type: 'command' }],
    'GET commands': [{ id: 4, type: 'custom', description: 'Lock', attributes: {} }],
    'GET geofences': [{ id: 6, name: 'Depot' }],
    'GET calendars': [],
    'POST notifications/test/web': done,
    'POST notifications': echo,
  });
  openPage('/settings/notification');
  renderScreen(<NotificationPage />);
  const actor = userEvent.setup();
  await choose(actor, 'Type', 'Geofence entered');
  await choose(actor, 'Channels', 'Web');
  await actor.click(button('Test Channels'));
  await waitFor(() => expect(find(calls, 'POST', 'notifications/test/web')).toBeTruthy());
  await choose(actor, 'Channels', 'Command');
  expect(button('Save').disabled).toBe(true);
  await choose(actor, 'Saved Command', 'Lock');
  await openSection(actor, 'Extra');
  await choose(actor, 'Geofences', 'Depot');
  await actor.click(button('Save'));
  await waitFor(() => expect(visited).toEqual(['back']));
  expect(calls.find(({ path }) => path === 'notifications')?.body).toEqual({
    type: 'geofenceEnter',
    notificators: 'web,command',
    commandId: 4,
    attributes: { geofenceIds: '6' },
  });
});

test('an announcement goes to the chosen users', async () => {
  const calls = fakeApi({
    'GET users': [fixtures.user({ id: 2, name: 'Bob' }), fixtures.user({ id: 3, name: 'Cid' })],
    'GET notifications/notificators?announcement=true': [{ type: 'mail' }],
    'POST notifications/send/mail': done,
  });
  openPage('/settings/announcement');
  renderScreen(<AnnouncementPage />, { user: { administrator: true } });
  const actor = userEvent.setup();
  await choose(actor, 'Users', 'Bob', 'Cid');
  await choose(actor, 'Channels', 'Email');
  await actor.type(screen.getByLabelText('Subject'), 'Hello');
  await actor.type(screen.getByLabelText('Message'), 'Maintenance tonight');
  await actor.click(button('Send'));
  await waitFor(() => expect(visited).toEqual(['back']));
  const call = find(calls, 'POST', 'notifications/send');
  expect(call?.path).toBe('notifications/send/mail?userId=2&userId=3');
  expect(call?.body).toEqual({ subject: 'Hello', body: 'Maintenance tonight' });
});

describe('protocols', () => {
  const items = [
    { id: 1, protocol: 'osmand', port: 5055, transport: 'TCP' },
    { id: 2, protocol: 'teltonika', port: 5027, transport: 'ALL' },
  ];

  test('an administrator changes a port', async () => {
    const calls = fakeApi({ 'GET protocols': items, 'PUT protocols/2': echo });
    openPage('/settings/protocols');
    renderScreen(<ProtocolsPage />, { user: { administrator: true } });
    const actor = userEvent.setup();
    const row = (await screen.findByText('teltonika')).closest('tr')!;
    await actor.click(within(row).getByRole('button', { name: 'Edit' }));
    const port = screen.getByLabelText('Port');
    await actor.clear(port);
    await actor.type(port, '6027');
    await actor.click(button('Save'));
    expect(await screen.findByText('6027')).toBeTruthy();
    expect(find(calls, 'PUT', 'protocols/2')?.body).toEqual({ ...items[1], port: 6027 });
  });

  test('others can look and search', async () => {
    fakeApi({ 'GET protocols': items });
    openPage('/settings/protocols');
    renderScreen(<ProtocolsPage />);
    const actor = userEvent.setup();
    await screen.findByText('osmand');
    expect(screen.queryByRole('button', { name: 'Edit' })).toBeNull();
    await actor.type(screen.getByRole('searchbox'), '5027');
    await waitFor(() => expect(screen.queryAllByText('osmand').length).toBe(0));
    expect(screen.getByText('teltonika')).toBeTruthy();
  });
});

describe('users', () => {
  test('temporary users of share links are hidden at first', async () => {
    fakeApi({
      'GET users': [
        fixtures.user({ id: 2, name: 'Bob' }),
        fixtures.user({ id: 3, name: 'Link', temporary: true }),
      ],
      'GET devices?userId=2': [fixtures.device(1), fixtures.device(2)],
    });
    openPage('/settings/users');
    renderScreen(<UsersPage />, { user: { administrator: true } });
    const actor = userEvent.setup();
    const row = (await screen.findByText('Bob')).closest('tr')!;
    expect(screen.queryByText('Link')).toBeNull();
    await actor.click(within(row).getByRole('button', { name: 'Show' }));
    expect(await within(row).findByText('2')).toBeTruthy();
    expect(within(row).getByRole('button', { name: 'Log In' })).toBeTruthy();
    await actor.click(screen.getByRole('switch', { name: 'Temporary' }));
    expect(screen.getByText('Link')).toBeTruthy();
  });

  test('people cannot raise their own limits, and open at the attribute they were sent to', async () => {
    const calls = fakeApi({
      'GET server/timezones': ['Asia/Kolkata'],
      'PUT users/1': echo,
    });
    openPage('/settings/user/1?attribute=hereKey', { id: '1' });
    renderScreen(<UserPage />, { user: { fixedEmail: true } });
    const actor = userEvent.setup();
    const key = await screen.findByLabelText('HERE API Key');
    expect(document.activeElement).toBe(key);
    await actor.type(key, 'abc');
    await openSection(actor, 'Required');
    expect(screen.getByLabelText<HTMLInputElement>('Email').disabled).toBe(true);
    await openSection(actor, 'Permissions');
    expect(screen.getByLabelText<HTMLInputElement>('Device Limit').disabled).toBe(true);
    expect(screen.getByLabelText<HTMLInputElement>('Expiration').disabled).toBe(true);
    expect(screen.getByLabelText<HTMLButtonElement>('Admin').disabled).toBe(true);
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    const saved = find(calls, 'PUT', 'users/1')?.body as { attributes: Attributes };
    expect(saved.attributes).toEqual({ language: 'en', hereKey: 'abc' });
  });

  test('deleting an account needs its email address', async () => {
    const calls = fakeApi({ 'GET server/timezones': [], 'DELETE users/1': done });
    openPage('/settings/user/1', { id: '1' });
    renderScreen(<UserPage />);
    const actor = userEvent.setup();
    await screen.findByLabelText('Name');
    await openSection(actor, 'Delete Account');
    const email = screen.getAllByLabelText('Email').at(-1)!;
    await actor.type(email, 'someone@else.test');
    const remove = screen.getAllByRole('button', { name: 'Delete Account' }).at(-1)!;
    await actor.click(remove);
    expect(email.getAttribute('aria-invalid')).toBe('true');
    expect(find(calls, 'DELETE', 'users')).toBeUndefined();
  });

  test('a new user needs a password, and a one-time key when that is forced', async () => {
    const calls = fakeApi({
      'GET server/timezones': [],
      'POST users/totp': () => new Response('SECRET'),
      'POST users': echo,
    });
    openPage('/settings/user');
    renderScreen(<UserPage />, {
      user: { userLimit: 5 },
      server: { attributes: { totpEnable: true, totpForce: true } },
    });
    const actor = userEvent.setup();
    await actor.type(await screen.findByLabelText('Name'), 'Bob');
    await actor.type(screen.getByLabelText('Email'), 'bob@fleet.test');
    expect(button('Save').disabled).toBe(true);
    await actor.type(screen.getByLabelText('Password'), 'pw');
    expect(button('Save').disabled).toBe(true);
    await actor.click(button('Generate'));
    await waitFor(() => expect(button('Save').disabled).toBe(false));
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(calls.find(({ method, path }) => method === 'POST' && path === 'users')?.body).toEqual({
      attributes: {},
      name: 'Bob',
      email: 'bob@fleet.test',
      password: 'pw',
      totpKey: 'SECRET',
    });
  });
});

describe('preferences', () => {
  test('are saved with the account, and a map without its key leads to the key', async () => {
    const calls = fakeApi({ 'GET notifications/types': [], 'PUT users/1': echo });
    openPage('/settings/preferences');
    renderScreen(<PreferencesPage />);
    const actor = userEvent.setup();
    await choose(actor, 'Popup Info', 'Course');
    await actor.click(screen.getByLabelText('Follow'));
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    const saved = find(calls, 'PUT', 'users/1')?.body as { attributes: Attributes };
    expect(saved.attributes).toEqual({
      language: 'en',
      positionItems: 'fixTime,address,speed,totalDistance,course',
      mapFollow: true,
    });
    await actor.click(screen.getByRole('combobox', { name: 'Active Maps' }));
    await actor.click(await screen.findByRole('option', { name: /^TomTom/ }));
    expect(visited.at(-1)).toBe('/settings/user/1?attribute=tomTomKey');
  });

  test('a read-only user can only make a token', async () => {
    const calls = fakeApi({ 'POST session/token': () => new Response('TOKEN') });
    openPage('/settings/preferences');
    renderScreen(<PreferencesPage />, { user: { readonly: true } });
    const actor = userEvent.setup();
    await actor.click(await screen.findByRole('button', { name: 'Token' }));
    expect(screen.queryByRole('button', { name: 'Save' })).toBeNull();
    await actor.click(button('Generate'));
    await screen.findByDisplayValue('TOKEN');
    expect(find(calls, 'POST', 'session/token')?.body).toHaveProperty('expiration');
  });
});

test('server settings are saved, and files right away', async () => {
  const calls = fakeApi({
    'GET server/file': ['logo.svg'],
    'GET server/timezones': [],
    'POST server/file/my%20logo.svg': done,
    'DELETE server/file/logo.svg': done,
    'PUT server': echo,
  });
  openPage('/settings/server');
  const { container } = renderScreen(<ServerPage />, { user: { administrator: true } });
  const actor = userEvent.setup();
  await actor.type(await screen.findByLabelText('Announcement'), 'Hi');
  await actor.click(screen.getByRole('combobox', { name: 'Speed Unit' }));
  await actor.click(await screen.findByRole('option', { name: 'km/h' }));
  await openSection(actor, 'Location');
  const latitude = screen.getByLabelText<HTMLInputElement>('Latitude');
  await actor.clear(latitude);
  await actor.type(latitude, '-33.5');
  await openSection(actor, 'File');
  await actor.upload(
    container.querySelector<HTMLInputElement>('input[type=file]')!,
    new File(['x'], 'my logo.svg'),
  );
  await screen.findByText('my logo.svg');
  const row = screen.getByText('logo.svg').closest('li')!;
  await actor.click(within(row).getByRole('button', { name: 'Remove' }));
  await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remove' }));
  await waitFor(() => expect(screen.queryByText('logo.svg')).toBeNull());
  await actor.click(button('Save'));
  await waitFor(() => expect(visited).toEqual(['back']));
  expect(find(calls, 'PUT', 'server')?.body).toMatchObject({
    announcement: 'Hi',
    latitude: -33.5,
    attributes: { speedUnit: 'kmh' },
  });
});

test('a device is shared until a date, and the link can be removed', async () => {
  const calls = fakeApi({
    'POST share/device': { token: 'a+b', expiration: '2026-05-06T00:00:00.000+00:00' },
    'DELETE share/device/3': done,
  });
  devicesActions.refresh([fixtures.device(3)]);
  openPage('/settings/device/3/share', { id: '3' });
  renderScreen(<SharePage type="device" />);
  const actor = userEvent.setup();
  await waitFor(() => expect(button('Show').disabled).toBe(false));
  expect(button('Copy').disabled).toBe(true);
  await actor.click(button('Show'));
  const link = screen.getByLabelText<HTMLInputElement>('Link');
  await waitFor(() => expect(link.value).toBe(`${window.location.origin}/?token=a%2Bb`));
  expect(find(calls, 'POST', 'share/device')?.body).toMatchObject({ deviceId: '3' });
  await actor.click(button('Remove'));
  await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remove' }));
  await waitFor(() => expect(link.value).toBe(''));
});

describe('organizations', () => {
  const tenant = (id: number, name: string) => ({
    id,
    name,
    disabled: false,
    createdAt: '2026-01-02T03:04:05.000Z',
    users: 1,
    devices: 0,
  });
  const account = { mode: 'saas', platformAdmin: true, tenant: { id: 1, name: 'Home' } };
  // The account is kept per user, so each test signs in as somebody else.
  let userId = 100;
  afterEach(() => {
    userId += 1;
  });

  test('a platform administrator removes one after typing its name', async () => {
    let items = [tenant(1, 'Home'), tenant(2, 'Acme')];
    const calls = fakeApi({
      'GET fleet/account': account,
      'GET fleet/tenants': () => items,
      'DELETE fleet/tenants/2': () => {
        items = [tenant(1, 'Home')];
        return done();
      },
    });
    openPage('/settings/tenants');
    renderScreen(<TenantsPage />, { user: { id: userId } });
    const actor = userEvent.setup();
    await screen.findByRole('link', { name: 'Organizations' });
    const row = (name: string) => screen.getByText(name).closest('tr')!;
    await screen.findByText('Acme');
    expect(within(row('Home')).queryByRole('button', { name: 'Remove' })).toBeNull();
    await actor.click(within(row('Acme')).getByRole('button', { name: 'Remove' }));
    const dialog = within(screen.getByRole('dialog'));
    const remove = dialog.getByRole<HTMLButtonElement>('button', { name: 'Remove' });
    expect(remove.disabled).toBe(true);
    await actor.type(dialog.getByLabelText('Type “Acme” to confirm'), 'Acme');
    await actor.click(remove);
    await waitFor(() => expect(screen.queryByText('Acme')).toBeNull());
    expect(find(calls, 'DELETE', 'fleet/tenants/2')).toBeTruthy();
  });

  test('a new one comes with its first administrator', async () => {
    const calls = fakeApi({ 'GET fleet/account': account, 'POST fleet/tenants': tenant(3, 'New') });
    openPage('/settings/tenant');
    renderScreen(<TenantPage />, { user: { id: userId } });
    const actor = userEvent.setup();
    const [name] = await screen.findAllByLabelText('Name');
    await actor.type(name!, 'New');
    expect(button('Save').disabled).toBe(true);
    await actor.type(screen.getByLabelText('Email'), 'boss@new.test');
    await actor.click(button('Save'));
    await waitFor(() => expect(visited).toEqual(['back']));
    expect(find(calls, 'POST', 'fleet/tenants')?.body).toEqual({
      name: 'New',
      email: 'boss@new.test',
    });
  });

  test('others do not see the entry', async () => {
    fakeApi({
      'GET fleet/account': { ...account, platformAdmin: false },
      'GET server/timezones': [],
    });
    openPage(`/settings/user/${userId}`, { id: String(userId) });
    renderScreen(<UserPage />, { user: { id: userId } });
    const actor = userEvent.setup();
    await actor.click(await screen.findByRole('button', { name: 'Organization' }));
    expect(screen.getByDisplayValue('Home')).toBeTruthy();
    expect(screen.queryByRole('link', { name: 'Organizations' })).toBeNull();
  });
});
