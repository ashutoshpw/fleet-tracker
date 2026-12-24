// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useTranslation } from '@/lib/i18n/provider';
import { useAttributePreference } from '@/lib/preferences';
import type { FleetEvent } from '@/lib/types';
import { formatEventData } from '@/lib/util/format-event-data';
import { mediaUrl } from '@/lib/util/media-url';
import { useDevicesStore } from '@/store';

/** The details of an event. A photo, video or sound is a link to the file. */
export function EventData({ event }: { event: FleetEvent }) {
  const t = useTranslation();
  const speedUnit = useAttributePreference('speedUnit');
  const uniqueId = useDevicesStore((state) => state.items[event.deviceId]?.uniqueId);

  const text = formatEventData(event, { speedUnit, t });
  if (event.type === 'media' && uniqueId && text) {
    return (
      <a
        className="text-primary hover:underline"
        href={mediaUrl(uniqueId, text)}
        target="_blank"
        rel="noreferrer"
      >
        {text}
      </a>
    );
  }
  return text;
}
