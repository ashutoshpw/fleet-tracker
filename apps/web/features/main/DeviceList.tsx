// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useState } from 'react';
import { VirtualList } from '@/components/common/VirtualList';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { Device } from '@/lib/types';
import { devicesActions, useDevicesStore } from '@/store';
import { DeviceRow, deviceRowHeight } from './DeviceRow';

/** Counts the minutes while the component is there. */
export const useMinute = (): number => {
  const [minute, setMinute] = useState(0);
  useEffect(() => {
    const timer = setInterval(() => setMinute((count) => count + 1), 60_000);
    return () => clearInterval(timer);
  }, []);
  return minute;
};

export function DeviceList({ devices }: { devices: readonly Device[] }) {
  const t = useTranslation();
  const minute = useMinute();
  const loaded = useDevicesStore((state) => state.loaded);

  // Coming back from another page, there may be devices that were added or removed there.
  useAsyncTask(async ({ signal }) => {
    if (useDevicesStore.getState().loaded) {
      devicesActions.refresh(await api.list('devices', undefined, signal));
    }
  }, []);

  if (loaded && !devices.length) {
    return <p className="p-6 text-center text-muted-foreground">{t('sharedNoData')}</p>;
  }
  return (
    <VirtualList
      items={devices}
      rowHeight={deviceRowHeight}
      keyOf={(device) => device.id}
      renderRow={(device) => <DeviceRow device={device} minute={minute} />}
      label={t('deviceTitle')}
      className="h-full"
    />
  );
}
