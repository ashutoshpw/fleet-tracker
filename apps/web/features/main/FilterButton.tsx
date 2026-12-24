// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { SlidersHorizontalIcon } from 'lucide-react';
import { CheckboxField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useTranslation } from '@/lib/i18n/provider';
import type { DeviceStatus, Geofence, Group } from '@/lib/types';
import { formatStatus } from '@/lib/util/formatter';
import { useDevicesStore, useGeofencesStore, useGroupsStore } from '@/store';
import { isFiltering, type DeviceFilter, type DeviceSort } from './device-filter';

const statuses: DeviceStatus[] = ['online', 'offline', 'unknown'];
const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name);

export interface FilterState {
  filter: DeviceFilter;
  setFilter: (filter: DeviceFilter) => void;
  sort: DeviceSort;
  setSort: (sort: DeviceSort) => void;
  /** Whether the map only shows the devices that match, too. */
  filterMap: boolean;
  setFilterMap: (filterMap: boolean) => void;
}

function FilterFields({ filter, setFilter, sort, setSort, filterMap, setFilterMap }: FilterState) {
  const t = useTranslation();
  const devices = useDevicesStore((state) => state.items);
  const groups = useGroupsStore((state) => state.items);
  const geofences = useGeofencesStore((state) => state.items);

  const count = (status: DeviceStatus) =>
    Object.values(devices).filter((device) => device.status === status).length;

  return (
    <>
      <SelectField<{ id: DeviceStatus; name: string }, string>
        label={t('deviceStatus')}
        data={statuses.map((id) => ({ id, name: `${formatStatus(id, t)} (${count(id)})` }))}
        value={filter.statuses}
        onChange={(values) => setFilter({ ...filter, statuses: values })}
        multiple
      />
      <SelectField<Group>
        label={t('settingsGroups')}
        data={Object.values(groups).sort(byName)}
        value={filter.groups}
        onChange={(values) => setFilter({ ...filter, groups: values })}
        multiple
      />
      <SelectField<Geofence>
        label={t('sharedGeofences')}
        data={Object.values(geofences).sort(byName)}
        value={filter.geofences}
        onChange={(values) => setFilter({ ...filter, geofences: values })}
        multiple
      />
      <SelectField<{ id: DeviceSort; name: string }, DeviceSort>
        label={t('sharedSortBy')}
        data={[
          { id: 'name', name: t('sharedName') },
          { id: 'lastUpdate', name: t('deviceLastUpdate') },
        ]}
        value={sort || null}
        onChange={(value) => setSort(value ?? '')}
      />
      <CheckboxField label={t('sharedFilterMap')} checked={filterMap} onChange={setFilterMap} />
    </>
  );
}

/** Opens the filter and sort order of the device list. A dot says that a filter is on. */
export function FilterButton(props: FilterState) {
  const t = useTranslation();
  const label = t('fleetFilter');

  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="icon-xs" aria-label={label} title={label}>
          <span className="relative">
            <SlidersHorizontalIcon className="size-4" />
            {isFiltering(props.filter) && (
              <span
                data-testid="filter-active"
                className="absolute -end-1 -top-1 size-2 rounded-full bg-primary ring-2 ring-card"
              />
            )}
          </span>
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        sideOffset={8}
        collisionPadding={8}
        className="flex max-h-(--radix-popover-content-available-height) w-80 max-w-[calc(100vw-1rem)] flex-col gap-4 overflow-y-auto"
      >
        <FilterFields {...props} />
      </PopoverContent>
    </Popover>
  );
}
