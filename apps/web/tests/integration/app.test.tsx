/**
 * Runs the real screens against a real server. Start the app with FLEET_API_PROXY first:
 *   FLEET_API_PROXY=http://localhost:8082 bun run dev --port 3100
 *   node scripts/seed-demo.mjs
 *   bun run test:integration
 * There is no layout and no WebGL here, so the map only shows that it is not available.
 */
import {
  afterAll,
  afterEach,
  beforeAll,
  describe,
  expect,
  setDefaultTimeout,
  test,
} from 'bun:test';
import type { ReactElement } from 'react';
import { configure, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { AppShell } from '@/components/app/AppShell';
import { Providers } from '@/components/app/Providers';
import { LoginPage } from '@/features/login/LoginPage';
import MainPage from '@/features/main/MainPage';
import TripReportPage from '@/features/reports/TripReportPage';
import GroupPage from '@/features/settings/GroupPage';
import GroupsPage from '@/features/settings/GroupsPage';
import { api } from '@/lib/api';
import { useDevicesStore, useMessagesStore, useSessionStore } from '@/store';
import { appUrl, openPage, visited } from '../support/setup';

setDefaultTimeout(30_000);
configure({ asyncUtilTimeout: 5000 });

const email = process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test';
const password = process.env.FLEET_DEMO_PASSWORD ?? 'admin';
const socketUrl = process.env.TRACCAR_SOCKET_URL ?? 'ws://localhost:8082/api/socket';

const available = await fetch(`${appUrl}/api/server`).then(
  (response) => response.ok,
  () => false,
);
if (!available) {
  console.warn(`Skipped: nothing answers at ${appUrl}/api`);
}

const messages = () => useMessagesStore.getState().messages.map((it) => it.message);
const inShell = (page: ReactElement) =>
  render(
    <Providers>
      <AppShell>{page}</AppShell>
    </Providers>,
  );

describe.skipIf(!available)('with a real server', () => {
  const errors: unknown[][] = [];
  const { error } = console;
  beforeAll(() => {
    // The socket on another host gets a token, as it does in production.
    process.env.NEXT_PUBLIC_FLEET_SOCKET_URL = socketUrl;
    console.error = (...values: unknown[]) => {
      // happy-dom logs refused and cancelled requests. Signing in and leaving a page cause some.
      // A request that really fails ends up in the messages store, which the tests check.
      if (!/^[A-Z]+ http\S+ 40[14] |socket hang up/.test(String(values[0]))) {
        errors.push(values);
      }
    };
  });
  afterEach(() => {
    errors.length = 0;
  });
  afterAll(() => {
    console.error = error;
  });

  test('asks to sign in, signs in and opens the page that was asked for', async () => {
    await api.session.logout().catch(() => undefined);
    openPage('/settings/groups?x=1');
    const shell = inShell(<GroupsPage />);
    await waitFor(() => expect(visited).toEqual(['/login']));
    shell.unmount();

    render(
      <Providers>
        <LoginPage googleEnabled={false} />
      </Providers>,
    );
    const actor = userEvent.setup();
    await actor.type(await screen.findByLabelText('Email'), email);
    await actor.click(screen.getByRole('button', { name: 'Continue with Email' }));
    await actor.type(await screen.findByLabelText('Password'), 'wrong');
    await actor.click(screen.getByRole('button', { name: 'Sign in' }));
    await screen.findByText('Incorrect email address or password');
    await actor.clear(screen.getByLabelText('Password'));
    await actor.type(screen.getByLabelText('Password'), password);
    await actor.click(screen.getByRole('button', { name: 'Sign in' }));
    await waitFor(() => expect(visited.at(-1)).toBe('/settings/groups?x=1'));
    expect(errors).toEqual([]);
  });

  test('gets live updates over a socket that is opened with a token', async () => {
    openPage('/settings/groups');
    inShell(<GroupsPage />);
    await waitFor(() => expect(useSessionStore.getState().socket).toBe(true));
    await waitFor(() => {
      expect(Object.keys(useSessionStore.getState().positions).length).toBeGreaterThan(2);
    });
    expect(useDevicesStore.getState().loaded).toBe(true);
    expect(messages()).toEqual([]);
    expect(errors).toEqual([]);
  });

  test('creates, finds, changes and removes a group', async () => {
    const name = `Test ${Date.now()}`;
    const actor = userEvent.setup();

    openPage('/settings/group');
    const create = inShell(<GroupPage />);
    await actor.type(await screen.findByLabelText('Name'), name);
    await actor.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(visited).toEqual(['back']));
    create.unmount();

    const id = String((await api.list('groups', { keyword: name }))[0]?.id);
    openPage(`/settings/group/${id}`, { id });
    const edit = inShell(<GroupPage />);
    const field = await screen.findByLabelText<HTMLInputElement>('Name');
    await waitFor(() => expect(field.value).toBe(name));
    await actor.type(field, ' B');
    await actor.click(screen.getByRole('button', { name: 'Save' }));
    await waitFor(() => expect(visited).toEqual(['back', 'back']));
    edit.unmount();

    openPage('/settings/groups');
    inShell(<GroupsPage />);
    await actor.type(await screen.findByRole('searchbox'), name);
    // Not `toBeNull`, which spends seconds on printing the element each time it fails.
    await waitFor(() => expect(screen.queryAllByText('Demo vans').length).toBe(0));
    const row = (await screen.findByText(`${name} B`)).closest('tr')!;
    await actor.click(within(row).getByRole('button', { name: 'Remove' }));
    await actor.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
    );
    await screen.findByText('No data');
    expect(messages()).toEqual([]);
    expect(errors).toEqual([]);
  });

  test('shows the trips of the demo devices', async () => {
    const [group] = await api.list('groups', { keyword: 'Demo vans' });
    const query = new URLSearchParams({
      groupId: String(group?.id),
      from: new Date(Date.now() - 24 * 3600 * 1000).toISOString(),
      to: new Date().toISOString(),
    });
    openPage(`/reports/trips?${query}`);
    inShell(<TripReportPage />);
    const [cell] = await screen.findAllByText('Van 1');
    expect(within(cell!.closest('tr')!).getByText(/^\d+\.\d\d km$/)).toBeTruthy();
    expect(messages()).toEqual([]);
    expect(errors).toEqual([]);
  });

  test('keeps the rest of the page when the map cannot start', async () => {
    openPage('/');
    inShell(<MainPage />);
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Reports' })).toBeTruthy();
  });
});
