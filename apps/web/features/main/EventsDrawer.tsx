// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { Trash2Icon, XIcon } from 'lucide-react';
import { IconButton } from '@/components/common/IconButton';
import { Button } from '@/components/ui/button';
import { Sheet, SheetClose, SheetContent, SheetTitle } from '@/components/ui/sheet';
import { useTranslation } from '@/lib/i18n/provider';
import { useNavigate } from '@/lib/navigation';
import { formatEventTitle, formatTime } from '@/lib/util/formatter';
import { eventsActions, useDeviceNames, useEventsStore } from '@/store';

function EventsList() {
  const t = useTranslation();
  const navigate = useNavigate();
  const devices = useDeviceNames();
  const events = useEventsStore((state) => state.items);

  if (!events.length) {
    return <p className="p-6 text-center text-muted-foreground">{t('sharedNoData')}</p>;
  }
  return (
    <ul className="min-h-0 flex-1 overflow-y-auto py-1">
      {events.map((event, index) => (
        // Events that only live in the socket have no ID, so the place in the list is part of it.
        <li key={event.id || `new-${events.length - index}`} className="flex items-center pe-2">
          <button
            type="button"
            disabled={!event.id}
            className="min-w-0 flex-1 px-4 py-2 text-start outline-none enabled:hover:bg-accent focus-visible:ring-[3px] focus-visible:ring-ring/50 focus-visible:ring-inset"
            onClick={() => navigate(`/event/${event.id}`)}
          >
            <span className="block truncate">
              {[devices[event.deviceId]?.name, formatEventTitle(t, event)]
                .filter(Boolean)
                .join(' • ')}
            </span>
            <span className="block truncate text-xs text-muted-foreground tabular-nums">
              {formatTime(event.eventTime, 'seconds')}
            </span>
          </button>
          <IconButton
            label={t('sharedRemove')}
            className="text-muted-foreground"
            onClick={() => eventsActions.delete(event)}
          >
            <Trash2Icon />
          </IconButton>
        </li>
      ))}
    </ul>
  );
}

/** The latest events, newest first, in a panel at the end of the screen. */
export function EventsDrawer({ open, onClose }: { open: boolean; onClose: () => void }) {
  const t = useTranslation();
  const empty = useEventsStore((state) => !state.items.length);

  return (
    <Sheet open={open} onOpenChange={(next) => !next && onClose()}>
      <SheetContent side="end" aria-describedby={undefined}>
        <header className="flex h-12 shrink-0 items-center gap-1 border-b ps-4 pe-2">
          <SheetTitle className="min-w-0 flex-1 truncate">{t('reportEvents')}</SheetTitle>
          <Button variant="ghost" size="sm" disabled={empty} onClick={eventsActions.deleteAll}>
            {t('fleetClear')}
          </Button>
          <SheetClose asChild>
            <Button variant="ghost" size="icon-sm" aria-label={t('fleetClose')}>
              <XIcon />
            </Button>
          </SheetClose>
        </header>
        <EventsList />
      </SheetContent>
    </Sheet>
  );
}
