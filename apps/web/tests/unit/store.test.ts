import { beforeEach, describe, expect, test } from 'bun:test';
import { isSoundEvent } from '@/components/app/SocketController';
import { getFeatures } from '@/lib/permissions';
import { selectAttributePreference, selectPreference } from '@/lib/preferences';
import {
  clearSession,
  devicesActions,
  driversActions,
  eventsActions,
  messagesActions,
  sessionActions,
  useDevicesStore,
  useDriversStore,
  useEventsStore,
  useMessagesStore,
  useSessionStore,
} from '@/store';
import { UpdateThrottle, type ThrottleClock } from '@/store/throttle';
import { device, event, position, server, user } from '../support/fixtures';

const session = () => useSessionStore.getState();

describe('stores', () => {
  beforeEach(() => {
    sessionActions.updateServer(server());
    sessionActions.updateUser(user());
  });

  test('devices are replaced by a refresh and merged by an update', () => {
    devicesActions.refresh([device(1), device(2)]);
    devicesActions.update([device(2, { name: 'Renamed' }), device(3)]);
    expect(Object.values(useDevicesStore.getState().items).map((it) => it.name)).toEqual([
      'Device 1',
      'Renamed',
      'Device 3',
    ]);
    devicesActions.remove(1);
    expect(Object.keys(useDevicesStore.getState().items)).toEqual(['2', '3']);
    expect(useDevicesStore.getState().loaded).toBe(true);
  });

  test('drivers are found by their own identifier', () => {
    driversActions.refresh([{ id: 9, uniqueId: 'card-1', name: 'Bo', attributes: {} }]);
    expect(useDriversStore.getState().items['card-1']?.name).toBe('Bo');
  });

  test('the newest 50 events are kept', () => {
    eventsActions.add(Array.from({ length: 50 }, (_, index) => event(index)));
    eventsActions.add([event(100)]);
    const { items } = useEventsStore.getState();
    expect(items).toHaveLength(50);
    expect(items[0]?.id).toBe(100);
  });

  test('live routes keep the last points and skip a device that stands still', () => {
    sessionActions.updateUser(
      user({ attributes: { mapLiveRoutes: 'all', 'web.liveRouteLength': 3 } }),
    );
    [1, 2, 2, 3, 4].forEach((longitude) =>
      sessionActions.updatePositions([position(1, { longitude, latitude: 0 })]),
    );
    expect(session().history[1]).toEqual([
      [2, 0],
      [3, 0],
      [4, 0],
    ]);
    expect(session().positions[1]?.longitude).toBe(4);
  });

  test('there is no history while live routes are off', () => {
    sessionActions.updatePositions([position(1)]);
    expect(session().history).toEqual({});
  });

  test('logs are dropped when they are switched off', () => {
    sessionActions.enableLogs(true);
    sessionActions.updateLogs([{ protocol: 'osmand', uniqueId: 'a', deviceId: 1, data: '' }]);
    expect(session().logs).toHaveLength(1);
    sessionActions.enableLogs(false);
    expect(session().logs).toEqual([]);
  });

  test('signing out forgets everything about the user but not the server', () => {
    devicesActions.refresh([device(1)]);
    sessionActions.updatePositions([position(1)]);
    eventsActions.add([event(1)]);
    clearSession();
    expect(session().user).toBeNull();
    expect(session().positions).toEqual({});
    expect(session().server).not.toBeNull();
    expect(useDevicesStore.getState()).toMatchObject({ items: {}, loaded: false });
    expect(useEventsStore.getState().items).toEqual([]);
  });

  test('errors stay until they are closed and other messages do not', () => {
    messagesActions.push('Broken');
    messagesActions.push({ message: 'Saved', severity: 'success' });
    expect(useMessagesStore.getState().messages).toMatchObject([
      { message: 'Broken', severity: 'error', duration: null },
      { message: 'Saved', severity: 'success', duration: 1500 },
    ]);
  });
});

describe('preferences', () => {
  const state = (forceSettings: boolean, userValue: unknown, serverValue: unknown) => ({
    ...session(),
    server: server({ forceSettings, map: 'osm', attributes: { speedUnit: serverValue as string } }),
    user: user({ map: null, attributes: { speedUnit: userValue as string } }),
  });

  test('the user wins, unless the server settings are forced', () => {
    const select = selectAttributePreference('speedUnit');
    expect(select(state(false, 'kmh', 'mph'))).toBe('kmh');
    expect(select(state(false, null, 'mph'))).toBe('mph');
    expect(select(state(true, 'kmh', 'mph'))).toBe('mph');
    expect(select(state(true, 'kmh', undefined))).toBe('kmh');
    expect(select(state(false, '', 'mph'))).toBe('');
    expect(select(state(false, undefined, undefined))).toBeUndefined();
  });

  test('null in a field means that it is not set', () => {
    expect(selectPreference('map')(state(false, null, null))).toBe('osm');
  });
});

describe('features', () => {
  const hidden = { 'ui.disableVehicleFeatures': true };

  test('vehicle features include drivers and maintenance', () => {
    const features = getFeatures(server({ attributes: hidden }), user());
    expect(features).toMatchObject({
      disableDrivers: true,
      disableMaintenance: true,
      disableGroups: false,
    });
  });

  test('administrators see everything', () => {
    const features = getFeatures(server({ attributes: hidden }), user({ administrator: true }));
    expect(Object.values(features).some(Boolean)).toBe(false);
  });
});

test('sounds are played for chosen events and alarms', () => {
  const alarm = event(1, { type: 'alarm', attributes: { alarm: 'sos' } });
  expect(isSoundEvent(alarm, '', 'sos,tow')).toBe(true);
  expect(isSoundEvent(alarm, '', 'tow')).toBe(false);
  expect(isSoundEvent(event(2), 'deviceOnline', '')).toBe(true);
  expect(isSoundEvent(event(2), '', 'sos')).toBe(false);
});

describe('update throttle', () => {
  const setup = () => {
    const applied: string[] = [];
    let run: () => void = () => undefined;
    const clock: ThrottleClock = {
      now: () => 0,
      setTimeout: (callback) => {
        run = callback;
        return 1;
      },
      clearTimeout: () => undefined,
    };
    const throttle = new UpdateThrottle(
      {
        updateDevices: (items) => applied.push(`devices ${items.map((it) => it.name)}`),
        updatePositions: (items) => applied.push(`positions ${items.map((it) => it.deviceId)}`),
      },
      clock,
    );
    throttle.start();
    return { applied, throttle, tick: () => run() };
  };

  test('passes a few updates straight through', () => {
    const { applied, throttle } = setup();
    throttle.updatePositions([position(1)]);
    throttle.updateDevices([device(1)]);
    expect(applied).toEqual(['positions 1', 'devices Device 1']);
  });

  test('merges a burst per device and applies it on the next tick', () => {
    const { applied, throttle, tick } = setup();
    for (let count = 0; count < 20; count += 1) {
      throttle.updatePositions([position(count % 2)]);
    }
    const passed = applied.length;
    expect(passed).toBe(5);
    throttle.updateDevices([device(1, { name: 'old' })]);
    throttle.updateDevices([device(1, { name: 'new' })]);
    tick();
    expect(applied.slice(passed)).toEqual(['devices new', 'positions 1,0']);
  });

  test('goes back to direct updates when it is quiet', () => {
    const { applied, throttle, tick } = setup();
    for (let count = 0; count < 20; count += 1) {
      throttle.updatePositions([position(1)]);
    }
    tick();
    tick();
    const before = applied.length;
    throttle.updatePositions([position(7)]);
    expect(applied.slice(before)).toEqual(['positions 7']);
  });
});
