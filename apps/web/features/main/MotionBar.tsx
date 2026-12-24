// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { MotionSegment } from '@/store';
import { useMotionStore } from '@/store';
import { cn } from '@/lib/utils';

const noSegments: MotionSegment[] = [];

/** When a device moved in the last 24 hours, as a bar with coloured parts. */
export function MotionBar({ deviceId }: { deviceId: number }) {
  const segments = useMotionStore((state) => state.items[deviceId]) ?? noSegments;

  return (
    <span className="inline-flex h-2 w-32 overflow-hidden rounded-xs bg-muted align-middle">
      {segments.map((segment, index) => (
        <span
          key={index}
          className={cn(
            segment.type === 'moving' ? 'bg-success' : 'bg-destructive/60',
            segments.length <= 16 && 'min-w-1',
          )}
          style={{ flexGrow: segment.value }}
        />
      ))}
    </span>
  );
}
