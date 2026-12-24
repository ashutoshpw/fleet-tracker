// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { create } from 'zustand';
import type { Device } from '@/lib/types';
import { deviceEquality } from '@/lib/util/device-equality';

export interface DevicesState {
  items: Record<string, Device>;
  selectedId: number | null;
  /** Changes with every selection, so that selecting the same device again is noticed. */
  selectTime: number | null;
  /** Whether the first full list has arrived. */
  loaded: boolean;
}

const initialState: DevicesState = { items: {}, selectedId: null, selectTime: null, loaded: false };

export const useDevicesStore = create<DevicesState>()(() => initialState);

const toMap = (devices: readonly Device[]): Record<string, Device> =>
  Object.fromEntries(devices.map((device) => [device.id, device]));

export const devicesActions = {
  refresh: (devices: readonly Device[]) =>
    useDevicesStore.setState({ items: toMap(devices), loaded: true }),
  update: (devices: readonly Device[]) =>
    useDevicesStore.setState((state) => ({ items: { ...state.items, ...toMap(devices) } })),
  selectId: (id: number | null) =>
    useDevicesStore.setState({ selectedId: id, selectTime: Date.now() }),
  remove: (id: number) =>
    useDevicesStore.setState((state) => {
      const { [id]: _removed, ...items } = state.items;
      return { items };
    }),
  reset: () => useDevicesStore.setState(initialState),
};

const sameNames = deviceEquality(['id', 'name']);
let namedDevices: DevicesState['items'] = {};

/**
 * The devices by ID, with only `id` and `name`. The result stays the same object until a device is
 * added, removed or renamed, so a component that lists names does not render on every report.
 */
export const useDeviceNames = (): Readonly<Record<string, Pick<Device, 'id' | 'name'>>> =>
  useDevicesStore(({ items }) => {
    if (!sameNames(namedDevices, items)) {
      namedDevices = items;
    }
    return namedDevices;
  });
