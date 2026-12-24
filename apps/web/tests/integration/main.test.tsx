/** The live map and the pages around it, against a real server. See app.test.tsx for how to run. */
import { afterAll, beforeAll, describe, expect, setDefaultTimeout, test } from 'bun:test';
import type { ReactElement } from 'react';
import { act, configure, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import type { FeatureCollection } from 'geojson';
import { AppShell } from '@/components/app/AppShell';
import { Providers } from '@/components/app/Providers';
import MainPage from '@/features/main/MainPage';
import EmulatorPage from '@/features/other/EmulatorPage';
import EventPage from '@/features/other/EventPage';
import GeofencesPage from '@/features/other/GeofencesPage';
import PointsPage from '@/features/other/PointsPage';
import PositionPage from '@/features/other/PositionPage';
import ReplayPage from '@/features/other/ReplayPage';
import { api } from '@/lib/api';
import type { Device, FleetEvent } from '@/lib/types';
import { devicesActions, useMessagesStore, useSessionStore } from '@/store';
import { installFakeMap } from '../support/fake-map';
import { appUrl, openPage, visited } from '../support/setup';

setDefaultTimeout(30_000);
configure({ asyncUtilTimeout: 8000 });

const available = await fetch(`${appUrl}/api/server`).then(
  (response) => response.ok,
  () => false,
);

const messages = () => useMessagesStore.getState().messages.map((it) => it.message);
const inShell = (page: ReactElement) =>
  render(
    <Providers>
      <AppShell>{page}</AppShell>
    </Providers>,
  );

/**
 * happy-dom asks for permission before a `no-cors` request, which browsers do not, and it cannot
 * read an XML declaration in single quotes, which is what Traccar writes.
 */
const patchFetch = () => {
  const original = globalThis.fetch;
  globalThis.fetch = (async (input: string | URL, init?: RequestInit) => {
    if (init?.mode === 'no-cors') {
      return Bun.fetch(input, { ...init, mode: undefined });
    }
    const response = await original(input, init);
    return String(input).endsWith('/points/kml')
      ? new Response((await response.text()).replace(/^<\?xml.*?\?>/, ''))
      : response;
  }) as typeof fetch;
  return () => {
    globalThis.fetch = original;
  };
};

describe.skipIf(!available)('the live map with a real server', () => {
  const name = `Emulated ${Date.now()}`;
  let created: Device;
  let restoreFetch: () => void;

  beforeAll(async () => {
    restoreFetch = patchFetch();
    process.env.NEXT_PUBLIC_FLEET_SOCKET_URL =
      process.env.TRACCAR_SOCKET_URL ?? 'ws://localhost:8082/api/socket';
    await api.session.login(
      process.env.FLEET_DEMO_EMAIL ?? 'admin@fleet.test',
      process.env.FLEET_DEMO_PASSWORD ?? 'admin',
    );
    created = await api.create('devices', { name, uniqueId: `emulated-${Date.now()}` });
  });
  afterAll(async () => {
    await api.remove('devices', created.id);
    restoreFetch();
  });

  test('shows a position from the emulator as soon as it arrives', async () => {
    const { fire, layers } = installFakeMap();
    openPage('/emulator');
    const emulator = inShell(<EmulatorPage />);
    await waitFor(() => expect(useSessionStore.getState().socket).toBe(true));
    act(() => devicesActions.selectId(created.id));
    // The base map loads first, and then what is on it.
    await waitFor(() => expect(layers.length).toBeGreaterThan(0));
    fire('click', { lngLat: { lng: 77.25, lat: 28.55 } });
    await waitFor(() =>
      expect(useSessionStore.getState().positions[created.id]?.latitude).toBe(28.55),
    );
    expect(messages()).toEqual([]);
    emulator.unmount();

    const { allData, check, moves } = installFakeMap();
    openPage('/');
    inShell(<MainPage />);
    const actor = userEvent.setup();
    await actor.type(await screen.findByRole('searchbox', { name: 'Search Devices' }), name);
    const list = screen.getByRole('list', { name: 'Devices' });
    await waitFor(() => expect(within(list).getAllByRole('listitem')).toHaveLength(1));
    await actor.click(within(list).getByRole('button', { name: new RegExp(name) }));
    const card = await screen.findByRole('region', { name });
    expect(within(card).getByText('Speed')).toBeTruthy();
    await waitFor(() => {
      const shown = allData().flatMap((data) => (data as FeatureCollection)?.features ?? []);
      expect(shown.some((it) => it.properties?.title === name)).toBe(true);
    });
    expect(moves.map(([type]) => type)).toContain('easeTo');
    expect(check()).toEqual([]);
    expect(messages()).toEqual([]);
  });

  test('turns the place of a device into a geofence, which the map page removes', async () => {
    const [position] = await api.positions({ deviceId: created.id });
    expect(position).toBeTruthy();
    installFakeMap();
    openPage('/');
    devicesActions.selectId(created.id);
    const main = inShell(<MainPage />);
    const actor = userEvent.setup();
    const card = await screen.findByRole('region', { name });
    const extra = within(card).getByRole<HTMLButtonElement>('button', { name: 'Extra' });
    await waitFor(() => expect(extra.disabled).toBe(false));
    await actor.click(extra);
    await actor.click(await screen.findByRole('menuitem', { name: 'Create Geofence' }));
    await waitFor(() => expect(visited.at(-1)).toMatch(/^\/settings\/geofence\/\d+$/));
    main.unmount();

    const [geofence] = await api.list('geofences', { deviceId: created.id });
    expect(geofence?.area).toBe('CIRCLE (28.55 77.25, 50)');
    const label = `${name} depot`;
    await api.update('geofences', { ...geofence!, name: label });

    const { check, fire, allData } = installFakeMap();
    openPage('/geofences');
    inShell(<GeofencesPage />);
    const row = (await screen.findByRole('button', { name: label })).closest('li')!;
    const ring = [[77, 28], [77.1, 28], [77.1, 28.1], [77, 28]]; // prettier-ignore
    await waitFor(() => expect(JSON.stringify(allData())).toContain(label));
    fire('draw.update', {
      features: [{ id: geofence!.id, geometry: { type: 'Polygon', coordinates: [ring] } }],
    });
    await waitFor(async () =>
      expect((await api.get('geofences', geofence!.id)).area).toStartWith('POLYGON ((28 77'),
    );
    expect(check()).toEqual([]);
    await actor.click(within(row).getByRole('button', { name: 'Remove' }));
    await actor.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
    );
    await waitFor(() => expect(screen.queryAllByRole('button', { name: label })).toHaveLength(0));
    expect(messages()).toEqual([]);
  });

  test('adds a point of interest and shows it on the map', async () => {
    const { fire } = installFakeMap();
    openPage('/points');
    const first = inShell(<PointsPage />);
    const actor = userEvent.setup();
    await actor.click(await screen.findByRole('button', { name: 'Add: Point of Interest' }));
    fire('click', { lngLat: { lng: 77.5, lat: 28.5 } });
    await waitFor(() => expect(visited.at(-1)).toMatch(/^\/settings\/point\/\d+$/));
    const id = Number(visited.at(-1)!.split('/').at(-1));
    first.unmount();
    const label = `${name} point`;
    await api.update('points', { ...(await api.get('points', id)), name: label });

    const { allData, check } = installFakeMap();
    inShell(<PointsPage />);
    const row = (await screen.findByRole('button', { name: label })).closest('li')!;
    await waitFor(() => expect(JSON.stringify(allData())).toContain(label));
    expect(check()).toEqual([]);
    await actor.click(within(row).getByRole('button', { name: 'Remove' }));
    await actor.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
    );
    await waitFor(() => expect(screen.queryAllByRole('button', { name: label })).toHaveLength(0));
    expect(messages()).toEqual([]);
  });

  test('replays the day of a demo device', async () => {
    const [van] = await api.list('devices', { uniqueId: 'demo-van-1' });
    const latest = (await api.positions({ deviceId: van!.id }))[0]!;
    const { allData, check, moves } = installFakeMap();
    const query = new URLSearchParams({
      deviceId: String(van!.id),
      from: new Date(Date.parse(latest.fixTime) - 24 * 3600_000).toISOString(),
      to: new Date(Date.parse(latest.fixTime) + 1000).toISOString(),
    });
    openPage(`/replay?${query}`);
    inShell(<ReplayPage />);
    await screen.findByText(/^1\/\d\d+$/);
    expect(moves.map(([type]) => type)).toContain('fitBounds');
    expect(check()).toEqual([]);
    expect(JSON.stringify(allData())).toContain('LineString');
    const link = screen.getByRole<HTMLAnchorElement>('link', { name: 'Download route' });
    const file = await fetch(new URL(link.getAttribute('href')!, appUrl));
    expect(await file.text()).toContain('<kml');
    expect(messages()).toEqual([]);
  });

  test('shows a position and an event', async () => {
    const [van] = await api.list('devices', { uniqueId: 'demo-van-1' });
    const latest = (await api.positions({ deviceId: van!.id }))[0]!;
    openPage(`/position/${latest.id}`, { id: String(latest.id) });
    const page = inShell(<PositionPage />);
    await screen.findByRole('heading', { name: 'Van 1' });
    expect(screen.getByText('totalDistance')).toBeTruthy();
    page.unmount();

    const events = await api.report<FleetEvent>('events', {
      deviceId: van!.id,
      from: new Date(Date.parse(latest.fixTime) - 24 * 3600_000).toISOString(),
      to: new Date().toISOString(),
      type: 'deviceMoving',
    });
    const { moves } = installFakeMap();
    openPage(`/event/${events[0]!.id}`, { id: String(events[0]!.id) });
    inShell(<EventPage />);
    await screen.findByRole('heading', { name: 'Device moving' });
    await waitFor(() => expect(moves.map(([type]) => type)).toEqual(['jumpTo']));
    expect(messages()).toEqual([]);
  });
});
