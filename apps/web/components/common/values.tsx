// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useState } from 'react';
import { Button } from '@/components/ui/button';
import { api } from '@/lib/api';
import { useCatch } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import { usePreference } from '@/lib/preferences';
import { formatAddress } from '@/lib/util/formatter';
import { useDriversStore, useGeofencesStore, useServer } from '@/store';

interface AddressProps {
  latitude: number;
  longitude: number;
  originalAddress?: string | null;
}

function LazyAddress({ latitude, longitude }: Omit<AddressProps, 'originalAddress'>) {
  const t = useTranslation();
  const { geocoderEnabled } = useServer();
  const coordinateFormat = usePreference('coordinateFormat');
  const [address, setAddress] = useState('');

  const showAddress = useCatch(async () => setAddress(await api.geocode(latitude, longitude)));

  if (address) {
    return address;
  }
  if (geocoderEnabled) {
    return (
      <Button variant="link" className="h-auto p-0 font-normal" onClick={showAddress}>
        {t('sharedShowAddress')}
      </Button>
    );
  }
  return formatAddress({ latitude, longitude }, coordinateFormat);
}

/** The address of a place. When it is not known, a link that looks it up, or the coordinates. */
export function AddressValue({ latitude, longitude, originalAddress }: AddressProps) {
  if (originalAddress) {
    return originalAddress;
  }
  // The key drops an address that was looked up for another place.
  return <LazyAddress key={`${latitude},${longitude}`} latitude={latitude} longitude={longitude} />;
}

export function DriverValue({ driverUniqueId }: { driverUniqueId: string }) {
  const driver = useDriversStore((state) => state.items[driverUniqueId]);
  return driver?.name || driverUniqueId;
}

export function GeofencesValue({ geofenceIds }: { geofenceIds: readonly number[] }) {
  const geofences = useGeofencesStore((state) => state.items);
  return geofenceIds.flatMap((id) => geofences[id]?.name ?? []).join(', ');
}
