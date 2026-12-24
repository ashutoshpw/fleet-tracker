// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useMemo, useState } from 'react';
import { BottomMenu } from '@/components/common/BottomMenu';
import { StatusCard } from '@/components/common/StatusCard';
import { useDesktop } from '@/lib/hooks';
import { useFeatures } from '@/lib/permissions';
import { useAttributePreference } from '@/lib/preferences';
import { usePersistedState } from '@/lib/use-persisted-state';
import { cn } from '@/lib/utils';
import { devicesActions, useDevicesStore, useGroupsStore, useSessionStore } from '@/store';
import { emptyFilter, filterDevices, type DeviceSort } from './device-filter';
import { DeviceList } from './DeviceList';
import { EventsDrawer } from './EventsDrawer';
import type { FilterState } from './FilterButton';
import { MainMap } from './MainMap';
import { MainToolbar } from './MainToolbar';

/** Width of the panel and the gap around it, as in the classes below. */
const panelOffset = 372;

/** Open on wide screens. On phones it covers the map, so choosing a device closes it. */
const useDevicesOpen = (desktop: boolean) => {
  const mapOnSelect = useAttributePreference('mapOnSelect', true);
  const selectTime = useDevicesStore((state) => state.selectTime);
  const selected = useDevicesStore((state) => state.selectedId !== null);
  const [open, setOpen] = useState(desktop);
  const [seenTime, setSeenTime] = useState(selectTime);

  if (selectTime !== seenTime) {
    setSeenTime(selectTime);
    if (selected && !desktop && mapOnSelect) {
      setOpen(false);
    }
  }
  return [open, setOpen] as const;
};

/** The live map with the device list, and the card of the device that is selected. */
export default function MainPage() {
  const desktop = useDesktop();
  const { disableDeviceList, disableEvents, disableStatusCard, disableTabs } = useFeatures();

  const [keyword, setKeyword] = useState('');
  const [filter, setFilter] = usePersistedState('deviceFilter', emptyFilter);
  const [sort, setSort] = usePersistedState<DeviceSort>('filterSort', '');
  const [filterMap, setFilterMap] = usePersistedState('filterMap', false);
  const filterState: FilterState = { filter, setFilter, sort, setSort, filterMap, setFilterMap };

  const [devicesOpen, setDevicesOpen] = useDevicesOpen(desktop);
  const [eventsOpen, setEventsOpen] = useState(false);

  const devices = useDevicesStore((state) => state.items);
  const selectedId = useDevicesStore((state) => state.selectedId);
  const groups = useGroupsStore((state) => state.items);
  const positions = useSessionStore((state) => state.positions);

  const shownDevices = useMemo(
    () => filterDevices({ devices, groups, positions, keyword, filter, sort }),
    [devices, groups, positions, keyword, filter, sort],
  );
  const mapDevices = filterMap && !disableDeviceList ? shownDevices : null;
  const shownPositions = useMemo(
    () =>
      mapDevices
        ? mapDevices.flatMap((device) => positions[device.id] ?? [])
        : Object.values(positions),
    [mapDevices, positions],
  );
  const selectedPosition = shownPositions.find((position) => position.deviceId === selectedId);

  const startOffset = desktop && !disableDeviceList ? panelOffset : 0;
  const listOpen = devicesOpen && !disableDeviceList;

  return (
    <div className="relative h-full overflow-hidden">
      <div
        className={cn(
          'absolute inset-0 isolate',
          // Below the toolbar, which is not over the map on phones.
          !disableDeviceList && 'max-md:top-13',
        )}
      >
        <MainMap
          positions={shownPositions}
          selectedPosition={selectedPosition}
          onEventsClick={() => setEventsOpen(true)}
          startOffset={startOffset}
        />
      </div>
      <div className="pointer-events-none absolute inset-0 z-10 flex flex-col md:inset-y-3 md:end-auto md:start-3 md:w-90">
        {!disableDeviceList && (
          <>
            <div
              className={cn(
                'pointer-events-auto relative z-10 shrink-0 border-b bg-card md:rounded-t-lg md:border',
                !listOpen && 'md:rounded-b-lg md:shadow-md',
              )}
            >
              <MainToolbar
                devices={shownDevices}
                open={devicesOpen}
                setOpen={setDevicesOpen}
                keyword={keyword}
                setKeyword={setKeyword}
                {...filterState}
              />
            </div>
            <div
              className={cn(
                'pointer-events-auto min-h-0 flex-1 overflow-hidden bg-card md:border-x md:shadow-md',
                (!desktop || disableTabs) && 'md:rounded-b-lg md:border-b',
                !listOpen && 'invisible',
              )}
            >
              <DeviceList devices={shownDevices} />
            </div>
          </>
        )}
        {desktop && !disableTabs && (
          <div
            className={cn(
              'pointer-events-auto mt-auto shrink-0 overflow-hidden rounded-b-lg border border-t-0 shadow-md',
              !listOpen && 'rounded-t-lg',
            )}
          >
            <BottomMenu />
          </div>
        )}
      </div>
      {!disableEvents && <EventsDrawer open={eventsOpen} onClose={() => setEventsOpen(false)} />}
      {selectedId !== null && !disableStatusCard && (
        <StatusCard
          deviceId={selectedId}
          position={selectedPosition}
          onClose={() => devicesActions.selectId(null)}
          startOffset={startOffset}
        />
      )}
    </div>
  );
}
