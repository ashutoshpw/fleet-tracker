// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { createPortal } from 'react-dom';
import { BellIcon } from 'lucide-react';
import { useLocalization } from '@/lib/i18n/provider';
import { cn } from '@/lib/utils';
import { controlPosition } from '../core/map';
import { useMapControl } from './useMapControl';

interface Props {
  /** Whether there are events that the user has not cleared. */
  active: boolean;
  onClick: () => void;
}

/** The map button that opens the list of events. */
export function MapNotification({ active, onClick }: Props) {
  const { t, direction } = useLocalization();
  const container = useMapControl(controlPosition('top', 'end', direction));
  const label = t('reportEvents');

  return createPortal(
    <button
      type="button"
      aria-label={label}
      title={label}
      className="fleet-map-button"
      onClick={onClick}
    >
      <BellIcon className={cn('size-4.5', active && 'fill-current text-destructive')} />
    </button>,
    container,
  );
}
