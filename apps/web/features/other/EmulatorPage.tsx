// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useMemo } from 'react';
import { MapListLayout } from '@/components/common/MapListLayout';
import { SelectField } from '@/components/common/SelectField';
import { MapPositionMarkers } from '@/components/map/MapPositionMarkers';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { devicesActions, useDeviceNames, useDevicesStore, useSessionStore } from '@/store';

/**
 * Where made-up reports go: the server's port for the OsmAnd protocol. On a site with HTTPS a
 * browser only talks to HTTPS, so the port then needs an address of its own, or a server that takes
 * reports at the site's address, as Traccar's does.
 */
const trackerUrl = (): string => {
  const configured = process.env.NEXT_PUBLIC_FLEET_TRACKER_URL;
  if (configured) {
    return configured;
  }
  const { protocol, hostname, origin } = window.location;
  return protocol === 'https:' ? `${origin}/` : `http://${hostname}:5055/`;
};

export const sendPosition = async (
  uniqueId: string,
  latitude: number,
  longitude: number,
): Promise<void> => {
  const url = new URL(trackerUrl());
  const params = new URLSearchParams({
    id: uniqueId,
    lat: String(latitude),
    lon: String(longitude),
  });
  if (url.origin === window.location.origin) {
    const response = await fetch(url, { method: 'POST', body: params });
    if (!response.ok) {
      throw new Error((await response.text()) || `HTTP ${response.status}`);
    }
  } else {
    // The port answers without CORS headers, so the answer cannot be read.
    url.search = params.toString();
    await fetch(url, { method: 'POST', mode: 'no-cors' });
  }
};

/** Sends positions in the name of a device, by clicking on the map. For trying things out. */
export default function EmulatorPage() {
  const t = useTranslation();
  const devices = useDeviceNames();
  const deviceId = useDevicesStore((state) => state.selectedId);
  const positions = useSessionStore((state) => state.positions);

  const deviceList = useMemo(
    () => Object.values(devices).sort((a, b) => a.name.localeCompare(b.name)),
    [devices],
  );
  const positionList = useMemo(() => Object.values(positions), [positions]);

  const onMapClick = useCatch(async (latitude: number, longitude: number) => {
    const device = deviceId === null ? undefined : useDevicesStore.getState().items[deviceId];
    if (device) {
      await sendPosition(device.uniqueId, latitude, longitude);
    }
  });

  return (
    <MapListLayout
      title={t('sharedEmulator')}
      list={
        <SelectField
          label={t('reportDevice')}
          data={deviceList}
          value={deviceId}
          onChange={devicesActions.selectId}
          className="p-4"
        />
      }
    >
      <MapPositionMarkers positions={positionList} onMapClick={onMapClick} showStatus />
    </MapListLayout>
  );
}
