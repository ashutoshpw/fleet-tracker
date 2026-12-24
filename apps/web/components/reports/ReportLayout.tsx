// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import type { PointerEvent as ReactPointerEvent, ReactNode } from 'react';
import { PageLayout } from '@/components/common/PageLayout';
import { MapView } from '@/components/map/core/MapView';
import { MapScale } from '@/components/map/MapScale';
import type { TranslationKey } from '@/lib/i18n/types';
import { ReportsMenu } from './ReportsMenu';

/** The bar between map and table. Dragging it changes how high the map is. */
function ResizeHandle() {
  const onPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    const container = event.currentTarget.parentElement?.getBoundingClientRect();
    if (!container) {
      return;
    }
    event.preventDefault();
    const onMove = (move: PointerEvent) => {
      const percentage = ((move.clientY - container.top) / container.height) * 100;
      const limited = Math.max(10, Math.min(90, percentage));
      document.documentElement.style.setProperty('--report-map-height', `${limited}%`);
    };
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  };

  return (
    <div
      className="flex h-2 shrink-0 cursor-ns-resize touch-none items-center justify-center border-y bg-muted print:hidden"
      onPointerDown={onPointerDown}
    >
      <div className="h-0.5 w-8 rounded-full bg-input" />
    </div>
  );
}

interface Props {
  /** Translation key of the report's name. */
  title: TranslationKey;
  /** Map layers. The map is only shown while this is set. */
  map?: ReactNode;
  /** The `ReportFilter`, or other controls above the table. */
  filter?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
}

/** The frame of a report: an optional map on top, then the filter and the table. */
export function ReportLayout({ title, map, filter, actions, children }: Props) {
  return (
    <PageLayout menu={<ReportsMenu />} breadcrumbs={['reportTitle', title]} actions={actions}>
      {map && (
        <>
          <div className="shrink-0 basis-(--report-map-height,40%)">
            <MapView>
              {map}
              <MapScale />
            </MapView>
          </div>
          <ResizeHandle />
        </>
      )}
      <div className="flex min-h-0 flex-1 flex-col overflow-auto print:overflow-visible">
        {filter}
        {children}
      </div>
    </PageLayout>
  );
}
