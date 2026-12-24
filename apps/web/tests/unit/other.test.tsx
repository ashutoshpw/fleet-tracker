import { afterEach, describe, expect, spyOn, test } from 'bun:test';
import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { GET as serviceWorker } from '@/app/sw.js/route';
import { MapGeofenceEdit } from '@/components/map/draw/MapGeofenceEdit';
import { MapGeocoder } from '@/components/map/control/MapGeocoder';
import EmulatorPage, { sendPosition } from '@/features/other/EmulatorPage';
import EventPage from '@/features/other/EventPage';
import GeofencesPage, { gpxToArea } from '@/features/other/GeofencesPage';
import NetworkPage from '@/features/other/NetworkPage';
import PointsPage from '@/features/other/PointsPage';
import PositionPage from '@/features/other/PositionPage';
import ReplayPage from '@/features/other/ReplayPage';
import StreamPage from '@/features/other/StreamPage';
import type { Geofence } from '@/lib/types';
import { devicesActions, geofencesActions, useGeofencesStore, useMessagesStore } from '@/store';
import { fakeApi } from '../support/fake-api';
import { installFakeMap, renderOnMap } from '../support/fake-map';
import { device, event, position } from '../support/fixtures';
import { renderScreen } from '../support/render';
import { openPage, visited } from '../support/setup';

const geofence = (id: number, changes: Partial<Geofence> = {}): Geofence => ({
  id,
  name: `Geofence ${id}`,
  area: 'POLYGON ((10 20, 10 21, 11 21, 10 20))',
  attributes: {},
  calendarId: 0,
  description: null,
  ...changes,
});
const messages = () => useMessagesStore.getState().messages.map((it) => it.message);
const empty = () => new Response(null, { status: 204 });

describe('drawing geofences', () => {
  const show = async () => {
    const stored = [geofence(1), geofence(2, { area: 'nonsense' })];
    const calls = fakeApi({
      'GET geofences': stored,
      'POST geofences': { id: 9 },
      'PUT geofences/1': (call: { body: unknown }) => call.body,
      'DELETE geofences/1': empty,
    });
    geofencesActions.refresh(stored);
    const fake = await renderOnMap(<MapGeofenceEdit showHint />);
    // The library draws in the next frame.
    await waitFor(() => expect(JSON.stringify(fake.allData())).toContain('Geofence 1'));
    return { ...fake, calls };
  };
  const shape = (coordinates: number[][], id: string | number = 'new') => ({
    features: [
      {
        type: 'Feature',
        id,
        properties: {},
        geometry: { type: 'Polygon', coordinates: [coordinates] },
      },
    ],
  });
  const triangle = [[30, 5], [31, 5], [31, 6], [30, 5]]; // prettier-ignore

  test('shows the stored ones, and saves a new one before it is edited', async () => {
    const { check, fire, calls } = await show();
    expect(check()).toEqual([]);
    expect(screen.getByRole('tooltip').textContent).toBe(
      'Choose a shape to start drawing a geofence.',
    );
    await userEvent.setup().click(screen.getByRole('button', { name: 'Polygon' }));
    expect(screen.queryByRole('tooltip')).toBeNull();
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Polygon' }).ariaPressed ?? 'true').toBe('true'),
    );
    fire('draw.create', shape(triangle));
    await waitFor(() => expect(visited).toEqual(['/settings/geofence/9']));
    expect(calls.find((call) => call.method === 'POST')?.body).toEqual({
      name: 'Geofence',
      area: 'POLYGON ((5 30, 5 31, 6 31, 5 30))',
    });
  });

  test('saves a changed shape with everything else as it was', async () => {
    const { fire, calls } = await show();
    fire('draw.update', shape(triangle, 1));
    await waitFor(() => expect(calls.some((call) => call.method === 'PUT')).toBe(true));
    expect(calls.find((call) => call.method === 'PUT')?.body).toEqual(
      geofence(1, { area: 'POLYGON ((5 30, 5 31, 6 31, 5 30))' }),
    );
  });

  test('does not save what is left when corners are removed', async () => {
    const { fire, calls } = await show();
    fire('draw.update', shape(triangle.slice(1), 1));
    await waitFor(() => expect(calls.filter((call) => call.method === 'GET').length).toBe(2));
    expect(calls.some((call) => call.method === 'PUT')).toBe(false);
  });

  test('asks before it removes one', async () => {
    const { fire, calls } = await show();
    const actor = userEvent.setup();
    fire('draw.delete', shape(triangle, 1));
    await actor.click(await screen.findByRole('button', { name: 'Cancel' }));
    expect(calls.some((call) => call.method === 'DELETE')).toBe(false);
    fire('draw.delete', shape(triangle, 1));
    await actor.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Remove' }),
    );
    await waitFor(() => expect(calls.some((call) => call.method === 'DELETE')).toBe(true));
  });
});

describe('the geofences page', () => {
  const gpx = `<gpx xmlns="http://www.topografix.com/GPX/1/1"><trk><trkseg>
    <trkpt lat="28.6" lon="77.2"/><trkpt lat="28.7" lon="77.3"/></trkseg></trk></gpx>`;

  test('reads the track of a GPX file', () => {
    expect(gpxToArea(gpx)).toBe('LINESTRING (28.6 77.2, 28.7 77.3)');
    expect(gpxToArea('<gpx/>')).toBeNull();
    expect(gpxToArea('not xml')).toBeNull();
  });

  test('shows a geofence that is chosen, and takes files', async () => {
    const calls = fakeApi({ 'GET geofences': [geofence(1)], 'POST geofences': { id: 5 } });
    const { moves } = installFakeMap();
    renderScreen(<GeofencesPage />);
    const actor = userEvent.setup();
    await waitFor(() => expect(useGeofencesStore.getState().items[1]).toBeTruthy());
    await actor.click(await screen.findByRole('button', { name: 'Geofence 1' }));
    await actor.click(screen.getByRole('button', { name: 'Geofence 1' }));
    expect(moves.map(([name]) => name)).toEqual(['fitBounds', 'fitBounds']);

    const input = screen.getByLabelText<HTMLInputElement>('Upload');
    await actor.upload(input, new File(['<gpx/>'], 'empty.gpx'));
    await waitFor(() => expect(messages()).toEqual(['empty.gpx: No data']));
    await actor.upload(input, new File([gpx], 'route.gpx'));
    await waitFor(() => expect(visited).toEqual(['/settings/geofence/5']));
    expect(calls.at(-1)?.body).toEqual({
      name: 'Geofence',
      area: 'LINESTRING (28.6 77.2, 28.7 77.3)',
    });
  });

  test('only shows them to people who may not change them', async () => {
    fakeApi({});
    installFakeMap();
    geofencesActions.refresh([geofence(1)]);
    renderScreen(<GeofencesPage />, { user: { readonly: true } });
    await screen.findByRole('button', { name: 'Geofence 1' });
    for (const name of ['Polygon', 'Edit', 'Remove', 'Upload (GPX)']) {
      expect(screen.queryAllByRole('button', { name })).toHaveLength(0);
    }
  });
});

test('the points page shows a point that is chosen, and loads again after one is removed', async () => {
  const calls = fakeApi({
    'GET points': [{ id: 3, name: 'Fuel', latitude: 1, longitude: 2, attributes: {} }],
    'GET points/kml': () => new Response('<kml/>'),
    'DELETE points/3': empty,
  });
  const { moves } = installFakeMap();
  renderScreen(<PointsPage />);
  const actor = userEvent.setup();
  await actor.click(await screen.findByRole('button', { name: 'Fuel' }));
  expect(moves).toEqual([['jumpTo', { center: [2, 1], zoom: 10 }]]);
  await actor.click(screen.getByRole('button', { name: 'Remove' }));
  await actor.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Remove' }));
  await waitFor(() => expect(calls.filter((call) => call.path === 'points/kml')).toHaveLength(2));
});

describe('the page of a position', () => {
  test('lists every property and attribute', async () => {
    fakeApi({ 'GET positions?id=4': [position(1, { id: 4, attributes: { hdop: 1.5, id: 'x' } })] });
    devicesActions.refresh([device(1, { name: 'Van' })]);
    openPage('/position/4', { id: '4' });
    renderScreen(<PositionPage />);
    const row = (await screen.findByText('latitude')).closest('tr')!;
    expect(within(row).getByText('Latitude')).toBeTruthy();
    expect(within(row).getByText('28.60000°')).toBeTruthy();
    expect(screen.getByRole('heading', { name: 'Van' })).toBeTruthy();
    expect(screen.getByText('hdop')).toBeTruthy();
    // Both the property and the attribute of that name.
    expect(screen.getAllByText('id')).toHaveLength(2);
    expect(screen.queryByText('attributes')).toBeNull();
  });

  test('says when there is none', async () => {
    fakeApi({ 'GET positions': [] });
    openPage('/position/4', { id: '4' });
    renderScreen(<PositionPage />);
    expect(await screen.findByText('No data')).toBeTruthy();
  });

  test('has a page for the networks', async () => {
    const network = {
      homeMobileCountryCode: null,
      homeMobileNetworkCode: null,
      radioType: 'gsm',
      carrier: null,
      considerIp: false,
      cellTowers: [
        {
          radioType: null,
          cellId: 44,
          locationAreaCode: 33,
          mobileCountryCode: 404,
          mobileNetworkCode: 10,
          signalStrength: null,
        },
      ],
      wifiAccessPoints: [{ macAddress: 'aa:bb', signalStrength: -60, channel: null }],
    };
    fakeApi({ 'GET positions': [position(1, { network })] });
    openPage('/network/4', { id: '4' });
    renderScreen(<NetworkPage />);
    expect((await screen.findByText('404')).closest('tr')?.textContent).toBe('404103344');
    expect(screen.getByText('aa:bb').closest('tr')?.textContent).toBe('aa:bb-60');
  });
});

test('an event is shown on the map', async () => {
  fakeApi({
    'GET events/6': event(6, { type: 'alarm', positionId: 8, attributes: { alarm: 'sos' } }),
    'GET positions?id=8': [position(1, { id: 8 })],
  });
  devicesActions.refresh([device(1)]);
  const { moves } = installFakeMap();
  openPage('/event/6', { id: '6' });
  renderScreen(<EventPage />);
  await screen.findByRole('heading', { name: 'Alarm SOS' });
  await waitFor(() => expect(moves).toEqual([['jumpTo', { center: [77.2, 28.6], zoom: 10 }]]));
  await userEvent.setup().click(screen.getByRole('button', { name: 'Back' }));
  expect(visited).toEqual(['/']);
});

describe('the replay', () => {
  const route = [1, 2, 3].map((id) =>
    position(1, { id, latitude: 28 + id, speed: id, fixTime: `2026-01-02T03:0${id}:00Z` }),
  );
  const from = '2026-01-02T00:00:00.000Z';
  const to = '2026-01-03T00:00:00.000Z';

  test('steps through a route and plays it', async () => {
    const calls = fakeApi({ 'GET positions': route });
    devicesActions.refresh([device(1, { name: 'Van' })]);
    const { moves, check } = installFakeMap();
    openPage(`/replay?deviceId=1&from=${from}&to=${to}`);
    renderScreen(<ReplayPage />);
    const actor = userEvent.setup();
    await screen.findByText('1/3');
    expect(calls.map((call) => new URLSearchParams(call.path.split('?')[1]).get('from'))).toEqual([
      from,
    ]);
    expect(moves.map(([name]) => name)).toEqual(['fitBounds']);
    expect(check()).toEqual([]);
    expect(
      screen.getByRole<HTMLButtonElement>('button', { name: 'Previous position' }).disabled,
    ).toBe(true);
    await actor.click(screen.getByRole('button', { name: 'Next position' }));
    expect(screen.getByText('2/3')).toBeTruthy();
    await actor.click(screen.getByRole('button', { name: 'Previous position' }));
    await actor.click(screen.getByRole('button', { name: 'Play' }));
    await waitFor(() => expect(screen.getByText('3/3')).toBeTruthy(), { timeout: 3000 });
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Play' }).disabled).toBe(true);
    expect(screen.getByRole('link', { name: 'Download route' }).getAttribute('href')).toBe(
      `/api/positions/kml?${new URLSearchParams({ deviceId: '1', from, to })}`,
    );
    await actor.click(screen.getByRole('button', { name: 'Filter' }));
    expect(screen.queryByText('3/3')).toBeNull();
  });

  test('says when there is nothing to play', async () => {
    fakeApi({ 'GET positions': [] });
    installFakeMap();
    openPage(`/replay?deviceId=1&from=${from}&to=${to}`);
    renderScreen(<ReplayPage />);
    await waitFor(() => expect(messages()).toEqual(['No data']));
    expect(screen.getByRole('combobox', { name: 'Device' })).toBeTruthy();
  });
});

describe('the emulator', () => {
  const realFetch = globalThis.fetch;
  afterEach(() => {
    delete process.env.NEXT_PUBLIC_FLEET_TRACKER_URL;
    globalThis.fetch = realFetch;
  });
  const record = () => {
    const sent: [string, RequestInit | undefined][] = [];
    globalThis.fetch = (async (url: URL, init?: RequestInit) => {
      sent.push([String(url), init]);
      return new Response('');
    }) as unknown as typeof fetch;
    return sent;
  };

  test('reports to the port for the OsmAnd protocol', async () => {
    const sent = record();
    await sendPosition('a b', 1.5, 2.5);
    expect(sent[0]?.[0]).toBe('http://localhost:5055/?id=a+b&lat=1.5&lon=2.5');
    expect(sent[0]?.[1]?.mode).toBe('no-cors');
  });

  test('or to the address that is configured', async () => {
    process.env.NEXT_PUBLIC_FLEET_TRACKER_URL = 'https://track.example.com';
    const sent = record();
    await sendPosition('a', 1, 2);
    expect(sent[0]?.[0]).toBe('https://track.example.com/?id=a&lat=1&lon=2');
  });

  test('sends the place that is clicked for the chosen device', async () => {
    devicesActions.refresh([device(1, { name: 'Van', uniqueId: 'van-1' })]);
    const { fire } = installFakeMap();
    renderScreen(<EmulatorPage />);
    const actor = userEvent.setup();
    await actor.click(await screen.findByRole('combobox', { name: 'Device' }));
    await actor.click(screen.getByRole('option', { name: 'Van' }));
    const sent = record();
    fire('click', { lngLat: { lng: 77, lat: 28 } });
    await waitFor(() => expect(sent[0]?.[0]).toContain('id=van-1&lat=28&lon=77'));
  });
});

test('live video is asked for and stopped again', async () => {
  const calls = fakeApi({ 'POST commands/send': {} });
  devicesActions.refresh([device(1, { name: 'Bus' })]);
  openPage('/stream?deviceId=1');
  renderScreen(<StreamPage />);
  const actor = userEvent.setup();
  await screen.findByRole('heading', { name: 'Bus' });
  const channel = screen.getByRole<HTMLInputElement>('spinbutton');
  await actor.clear(channel);
  await actor.type(channel, '2');
  // An empty field counts as channel 1, so the new digit comes after it.
  expect(channel.value).toBe('12');
  await actor.click(screen.getByRole('button', { name: 'Start Video' }));
  expect(channel.disabled).toBe(true);
  await actor.click(screen.getByRole('button', { name: 'Stop Video' }));
  await waitFor(() => expect(calls.filter((call) => call.method === 'POST')).toHaveLength(2));
  expect(calls.filter((call) => call.method === 'POST').map((call) => call.body)).toEqual([
    { deviceId: 1, type: 'videoStart', attributes: { index: 12 } },
    { deviceId: 1, type: 'videoStop', attributes: { index: 12 } },
  ]);
});

test('an address is searched for once typing pauses', async () => {
  const asked: string[] = [];
  const spy = spyOn(globalThis, 'fetch').mockImplementation((async (url: string) => {
    asked.push(new URL(url).searchParams.get('q')!);
    const properties = { place_id: 1, display_name: 'Delhi, India' };
    return Response.json({ features: [{ properties, bbox: [76, 28, 78, 29] }] });
  }) as unknown as typeof fetch);
  const { moves } = await renderOnMap(<MapGeocoder />);
  const actor = userEvent.setup();
  await actor.click(screen.getByRole('button', { name: 'Search' }));
  await actor.type(screen.getByRole('searchbox'), 'delhi');
  await actor.click(await screen.findByRole('button', { name: 'Delhi, India' }));
  expect(asked).toEqual(['delhi']);
  expect(moves).toEqual([['fitBounds', [[[76, 28], [78, 29]], { padding: 40 }]]]); // prettier-ignore
  expect(screen.queryByRole('searchbox')).toBeNull();
  spy.mockRestore();
});

test('each build has a service worker of its own', async () => {
  process.env.VERCEL_DEPLOYMENT_ID = 'dpl_1';
  const first = await serviceWorker().text();
  process.env.VERCEL_DEPLOYMENT_ID = 'dpl_2';
  const second = await serviceWorker().text();
  delete process.env.VERCEL_DEPLOYMENT_ID;
  expect(first).toContain('importScripts("/service-worker.js?v=dpl_1")');
  expect(second).not.toBe(first);
});
