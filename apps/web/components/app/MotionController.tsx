// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { useRestriction } from '@/lib/permissions';
import { useAttributePreference } from '@/lib/preferences';
import type { FleetEvent } from '@/lib/types';
import { motionActions, reportError, type MotionSegment } from '@/store';

const day = 24 * 60 * 60 * 1000;
const refreshInterval = 5 * 60 * 1000;

type MotionEvent = Pick<FleetEvent, 'type' | 'eventTime'>;

/** Turns events in order of time into stretches of moving and standing that fill the period. */
export const buildSegments = (
  events: readonly MotionEvent[],
  from: number,
  to: number,
): MotionSegment[] => {
  const segments: MotionSegment[] = [];
  let cursor = from;
  let state: MotionSegment['type'] = events[0]?.type === 'deviceStopped' ? 'moving' : 'stopped';
  const extendTo = (time: number) => {
    if (time > cursor) {
      segments.push({ type: state, value: time - cursor });
      cursor = time;
    }
  };
  events.forEach((event) => {
    extendTo(Math.min(to, Date.parse(event.eventTime)));
    state = event.type === 'deviceMoving' ? 'moving' : 'stopped';
  });
  extendTo(to);
  return segments;
};

const loadMotion = async (signal: AbortSignal): Promise<void> => {
  const to = Date.now();
  const from = to - day;
  const events = await api.report<FleetEvent>(
    'events',
    {
      from: new Date(from).toISOString(),
      to: new Date(to).toISOString(),
      type: ['deviceMoving', 'deviceStopped'],
    },
    signal,
  );
  if (!signal.aborted) {
    const byDevice = Object.groupBy(events, (event) => String(event.deviceId));
    motionActions.set(
      Object.fromEntries(
        Object.entries(byDevice).map(([id, items = []]) => [id, buildSegments(items, from, to)]),
      ),
    );
  }
};

/** Loads what the bars in the device list show, while the user has chosen them in the settings. */
export function MotionController() {
  const shown = useAttributePreference('deviceSecondary', '') === 'motion';
  const shownAsTitle = useAttributePreference('devicePrimary', 'name') === 'motion';
  // The server refuses the report then.
  const disabled = useRestriction('disableReports');
  const active = (shown || shownAsTitle) && !disabled;

  useAsyncTask(
    async ({ signal }) => {
      if (!active) {
        motionActions.clear();
        return undefined;
      }
      await loadMotion(signal);
      const timer = setInterval(() => {
        loadMotion(signal).catch(reportError);
      }, refreshInterval);
      return () => clearInterval(timer);
    },
    [active],
  );

  return null;
}
