// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import { useState } from 'react';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import type { Position } from '@/lib/types';

/** One stored position. Undefined while it loads, null when there is none with that ID. */
export const usePosition = (id: number | string | undefined): Position | null | undefined => {
  const [position, setPosition] = useState<Position | null>();
  useAsyncTask(
    async ({ signal }) => {
      if (id) {
        const [first] = await api.positions({ id }, signal);
        setPosition(first ?? null);
      }
    },
    [id],
  );
  return position;
};
