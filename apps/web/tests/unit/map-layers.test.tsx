import { describe, expect, test } from 'bun:test';
import { useState } from 'react';
import { act, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { validateStyleMin } from '@maplibre/maplibre-gl-style-spec';
import type { FeatureCollection } from 'geojson';
import { measure, MapRuler } from '@/components/map/control/MapRuler';
import { MapGeofenceFocus } from '@/components/map/draw/MapGeofenceFocus';
import { MapPointCreate } from '@/components/map/draw/MapPointCreate';
import { createDrawStyles } from '@/components/map/draw/draw-styles';
import { MapAccuracy } from '@/components/map/main/MapAccuracy';
import { MapDefaultCamera } from '@/components/map/main/MapDefaultCamera';
import { MapLiveRoutes } from '@/components/map/main/MapLiveRoutes';
import { MapSelectedDevice, type ShownDevice } from '@/components/map/main/MapSelectedDevice';
import { PoiMap } from '@/components/map/main/PoiMap';
import { MapGeofence } from '@/components/map/MapGeofence';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { MapRoutePath } from '@/components/map/MapRoutePath';
import { MapRoutePoints } from '@/components/map/MapRoutePoints';
import { MapOverlay } from '@/components/map/overlay/MapOverlay';
import type { Position } from '@/lib/types';
import { devicesActions, geofencesActions, sessionActions } from '@/store';
import { fakeApi } from '../support/fake-api';
import { renderOnMap } from '../support/fake-map';
import { device, position } from '../support/fixtures';
import { visited } from '../support/setup';

const kml = `<?xml version="1.0"?><kml xmlns="http://www.opengis.net/kml/2.2"><Document>
<Placemark><name>Depot</name><Point><coordinates>77.2,28.6,210</coordinates></Point></Placemark>
</Document></kml>`;

const route = [
  position(1, { id: 1, latitude: 28.6, longitude: 77.2, speed: 1 }),
  position(1, { id: 2, latitude: 28.7, longitude: 77.3, speed: 9 }),
];

test('every layer of the live map passes the checks of MapLibre', async () => {
  fakeApi({ 'GET points/kml': () => new Response(kml) });
  devicesActions.refresh([device(1), device(2)]);
  geofencesActions.refresh([
    {
      id: 1,
      name: 'Depot',
      area: 'CIRCLE (28.6 77.2, 500)',
      attributes: {},
      calendarId: 0,
      description: null,
    },
  ]);
  const { layers, check, allData, unmount, listenerCount } = await renderOnMap(
    <>
      <MapOverlay />
      <MapGeofence />
      <MapAccuracy positions={[position(1, { accuracy: 50 }), position(2)]} />
      <MapLiveRoutes positions={route} />
      <PoiMap />
      <MapPositionMarkers positions={route} showStatus onMarkerClick={() => undefined} />
      <MapRoutePath positions={route} />
      <MapRoutePoints positions={route} showSpeedControl />
      <MapRuler positions={route} active={false} onActiveChange={() => undefined} />
    </>,
    { user: { attributes: { language: 'en', selectedMapOverlay: 'openSeaMap,openWeatherWind' } } },
  );
  await waitFor(() => {
    expect(allData().filter((data) => JSON.stringify(data)?.includes('"Depot"'))).toHaveLength(2);
  });
  expect(check()).toEqual([]);
  // The weather needs a key, so only one of the two overlays is there.
  expect(layers.filter((layer) => layer.type === 'raster')).toHaveLength(1);
  unmount();
  expect(layers).toEqual([]);
  expect(listenerCount()).toBe(0);
});

test('the styles for drawing pass the checks of MapLibre', () => {
  const errors = validateStyleMin({
    version: 8,
    glyphs: 'https://x/{fontstack}/{range}',
    sources: { draw: { type: 'geojson', data: { type: 'FeatureCollection', features: [] } } },
    layers: createDrawStyles(['Open Sans Regular']).map(
      (style) => ({ ...style, source: 'draw' }) as never,
    ),
  });
  expect(errors.map((error) => error.message)).toEqual([]);
});

describe('live routes', () => {
  const show = async (mapLiveRoutes: string) => {
    devicesActions.refresh([device(1), device(2)]);
    const attributes = { language: 'en', mapLiveRoutes };
    const result = await renderOnMap(<MapLiveRoutes positions={[position(1), position(2)]} />, {
      user: { attributes },
    });
    act(() => {
      route.forEach((it) => sessionActions.updatePositions([it, { ...it, deviceId: 2 }]));
      devicesActions.selectId(2);
    });
    return (result.allData()[0] as FeatureCollection).features.length;
  };
  test('follow the setting', async () => {
    expect(await show('all')).toBe(2);
  });
  test('can be for the selected device only', async () => {
    expect(await show('selected')).toBe(1);
  });
  test('are off by default', async () => {
    expect(await show('none')).toBe(0);
  });
});

describe('the camera', () => {
  function Cameras({ positions }: { positions: Position[] }) {
    const [refs] = useState(() => ({
      initializedRef: { current: false },
      shownRef: { current: null as ShownDevice | null },
    }));
    return (
      <>
        <MapDefaultCamera positions={positions} initializedRef={refs.initializedRef} />
        <MapSelectedDevice shownRef={refs.shownRef} />
      </>
    );
  }

  test('waits for the first positions', async () => {
    const { moves } = await renderOnMap(<Cameras positions={[]} />);
    expect(moves).toEqual([]);
  });

  test('goes to the place in the settings', async () => {
    const { moves } = await renderOnMap(<Cameras positions={[...route]} />, {
      user: { latitude: 10, longitude: 20, zoom: 5 },
    });
    await waitFor(() => expect(moves).toEqual([['jumpTo', { center: [20, 10], zoom: 5 }]]));
  });

  test('goes to a selected device, and follows it only when asked to', async () => {
    const run = async (mapFollow: boolean) => {
      const { moves, unmount } = await renderOnMap(<Cameras positions={[...route]} />, {
        user: { attributes: { language: 'en', mapFollow } },
      });
      await waitFor(() => expect(moves.map(([name]) => name)).toEqual(['fitBounds']));
      act(() => {
        sessionActions.updatePositions([route[0]!]);
        devicesActions.selectId(1);
      });
      act(() => sessionActions.updatePositions([route[1]!]));
      unmount();
      devicesActions.selectId(null);
      return moves
        .slice(1)
        .map(([name, options]) => [name, (options as { center: number[] }).center]);
    };
    expect(await run(false)).toEqual([['easeTo', [77.2, 28.6]]]);
    expect(await run(true)).toEqual([
      ['easeTo', [77.2, 28.6]],
      ['easeTo', [77.3, 28.7]],
    ]);
  });

  test('goes to a geofence', async () => {
    const geofence = {
      id: 1,
      name: 'Line',
      area: 'LINESTRING (10 20, 30 40)',
      attributes: {},
      calendarId: 0,
      description: null,
    };
    const { moves } = await renderOnMap(<MapGeofenceFocus target={{ geofence }} />);
    await waitFor(() => expect(moves).toHaveLength(1));
    const [bounds] = moves[0]![1] as [{ toArray: () => number[][] }];
    expect(bounds.toArray()).toEqual([
      [20, 10],
      [40, 30],
    ]);
  });
});

test('the ruler adds up a line and snaps to devices', async () => {
  // One degree of longitude at the equator.
  expect(measure([[0, 0], [1, 0], [2, 0]]) / 1000).toBeCloseTo(222.39, 0); // prettier-ignore

  function Host() {
    const [active, setActive] = useState(false);
    const near = [position(1, { longitude: 1, latitude: 0 })];
    return <MapRuler positions={near} active={active} onActiveChange={setActive} />;
  }
  const { fire, allData, check } = await renderOnMap(<Host />);
  const click = (lng: number, lat: number) =>
    fire('click', { lngLat: { lng, lat }, point: { x: lng * 20, y: lat * 20 } });
  const button = await screen.findByRole('button', { name: 'Distance' });
  click(5, 5);
  await userEvent.setup().click(button);
  click(5, 5);
  click(0.5, 0);
  const { features } = allData()[0] as FeatureCollection;
  expect(features.map((it) => it.geometry.type)).toEqual(['Point', 'Point', 'LineString']);
  expect(features[2]?.geometry).toEqual({ type: 'LineString', coordinates: [[5, 5], [1, 0]] }); // prettier-ignore
  expect(features[1]?.properties?.label).toMatch(/^\d+\.\d\d km$/);
  expect(check()).toEqual([]);
  await userEvent.setup().click(button);
  expect((allData()[0] as FeatureCollection).features).toEqual([]);
});

test('a point of interest is added where the user clicks', async () => {
  const calls = fakeApi({ 'POST points': { id: 7 } });
  const { fire, canvas } = await renderOnMap(<MapPointCreate />);
  await userEvent.setup().click(await screen.findByRole('button', { name: /Point of Interest/ }));
  expect(canvas.style.cursor).toBe('crosshair');
  fire('click', { lngLat: { lng: 77.2, lat: 28.6 } });
  await waitFor(() => expect(visited).toEqual(['/settings/point/7']));
  expect(calls[0]?.body).toEqual({ name: 'Point of Interest', latitude: 28.6, longitude: 77.2 });
  expect(canvas.style.cursor).toBe('');
});
