// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useRef, useState } from 'react';
import { ListIcon, MapIcon, PlusIcon, SearchIcon } from 'lucide-react';
import { IconButton } from '@/components/common/IconButton';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { useDeviceReadonly } from '@/lib/permissions';
import type { Device } from '@/lib/types';
import { useDevicesStore } from '@/store';
import { useMinute } from './DeviceList';
import { DeviceRow } from './DeviceRow';
import { FilterButton, type FilterState } from './FilterButton';

/** How many matches the search shows while the list is closed. */
const maxSuggestions = 3;

function Suggestions({
  devices,
  onShowAll,
  onDone,
}: {
  devices: readonly Device[];
  onShowAll: () => void;
  onDone: () => void;
}) {
  const t = useTranslation();
  const minute = useMinute();
  return (
    <div
      className="absolute inset-x-2 top-full z-10 mt-1 overflow-hidden rounded-md border bg-popover text-popover-foreground shadow-md"
      // The search field keeps the focus until the click counts, because losing it closes this.
      onMouseDown={(event) => event.preventDefault()}
      onClick={onDone}
    >
      {devices.slice(0, maxSuggestions).map((device) => (
        <DeviceRow key={device.id} device={device} minute={minute} />
      ))}
      {devices.length > maxSuggestions && (
        <Button variant="ghost" className="w-full rounded-none border-t" onClick={onShowAll}>
          {t('notificationAlways')}
        </Button>
      )}
    </div>
  );
}

interface Props extends FilterState {
  devices: readonly Device[];
  /** Whether the list is open. */
  open: boolean;
  setOpen: (open: boolean) => void;
  keyword: string;
  setKeyword: (keyword: string) => void;
}

/** Search, filter, and the buttons that show the list and add a device. */
export function MainToolbar({ devices, open, setOpen, keyword, setKeyword, ...filter }: Props) {
  const t = useTranslation();
  const navigate = useNavigate();
  const deviceReadonly = useDeviceReadonly();
  const noDevices = useDevicesStore(
    (state) => state.loaded && Object.keys(state.items).length === 0,
  );
  const input = useRef<HTMLInputElement>(null);
  const [searching, setSearching] = useState(false);
  const hint = noDevices && !deviceReadonly;

  return (
    <div className="relative flex h-13 shrink-0 items-center gap-1 px-2">
      <IconButton
        label={t(open ? 'fleetHideDevices' : 'fleetShowDevices')}
        aria-expanded={open}
        size="icon"
        onClick={() => setOpen(!open)}
      >
        {open ? <MapIcon /> : <ListIcon />}
      </IconButton>
      <div className="relative min-w-0 flex-1">
        <SearchIcon className="pointer-events-none absolute inset-y-0 start-2.5 my-auto size-4 text-muted-foreground" />
        <Input
          ref={input}
          type="search"
          autoComplete="off"
          aria-label={t('sharedSearchDevices')}
          placeholder={t('sharedSearchDevices')}
          className="ps-8 pe-9"
          value={keyword}
          onChange={(event) => setKeyword(event.target.value)}
          onFocus={() => setSearching(true)}
          onBlur={() => setSearching(false)}
        />
        <div className="absolute inset-y-0 end-1.5 flex items-center">
          <FilterButton {...filter} />
        </div>
      </div>
      <IconButton
        label={t(hint ? 'deviceRegisterFirst' : 'sharedAdd')}
        size="icon"
        variant={hint ? 'default' : 'ghost'}
        disabled={deviceReadonly}
        onClick={() => navigate('/settings/device')}
      >
        <PlusIcon />
      </IconButton>
      {searching && !open && devices.length > 0 && (
        <Suggestions
          devices={devices}
          onShowAll={() => setOpen(true)}
          onDone={() => input.current?.blur()}
        />
      )}
      {hint && !open && (
        <p className="absolute end-2 top-full z-10 mt-1 rounded-md bg-foreground px-2.5 py-1 text-xs text-background">
          {t('deviceRegisterFirst')}
        </p>
      )}
    </div>
  );
}
