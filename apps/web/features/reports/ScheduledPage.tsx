// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useReducer, useState } from 'react';
import { TableShimmer } from '@/components/common/TableShimmer';
import { ReportLayout } from '@/components/reports/ReportLayout';
import { CollectionActions } from '@/components/settings/CollectionActions';
import {
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from '@/components/ui/table';
import { api } from '@/lib/api';
import { useAsyncTask } from '@/lib/hooks';
import { useTranslation } from '@/lib/i18n/provider';
import type { TranslationKey } from '@/lib/i18n/types';
import type { ScheduledReport } from '@/lib/types';
import { useCalendarsStore } from '@/store';

const typeTitles = new Map<string, TranslationKey>([
  ['events', 'reportEvents'],
  ['route', 'reportPositions'],
  ['summary', 'reportSummary'],
  ['trips', 'reportTrips'],
  ['stops', 'reportStops'],
]);

/** The reports that the server sends by e-mail when their calendar says so. */
export default function ScheduledPage() {
  const t = useTranslation();
  const calendars = useCalendarsStore((state) => state.items);
  const [reloadKey, reload] = useReducer((key: number) => key + 1, 0);
  const [items, setItems] = useState<ScheduledReport[]>([]);
  const [loading, setLoading] = useState(true);

  useAsyncTask(
    async ({ signal }) => {
      void reloadKey;
      try {
        setItems(await api.list('reports', undefined, signal));
      } finally {
        if (!signal.aborted) {
          setLoading(false);
        }
      }
    },
    [reloadKey],
  );

  return (
    <ReportLayout title="reportScheduled">
      <Table>
        <TableHeader>
          <TableRow>
            <TableHead>{t('sharedType')}</TableHead>
            <TableHead>{t('sharedDescription')}</TableHead>
            <TableHead>{t('sharedCalendar')}</TableHead>
            <TableHead className="w-px" />
          </TableRow>
        </TableHeader>
        <TableBody>
          {loading && <TableShimmer columns={4} endAction />}
          {items.map((item) => (
            <TableRow key={item.id}>
              <TableCell>{t(typeTitles.get(item.type) ?? item.type)}</TableCell>
              <TableCell>{item.description}</TableCell>
              <TableCell>{calendars[item.calendarId]?.name}</TableCell>
              <TableCell>
                <CollectionActions
                  itemId={item.id}
                  itemName={item.description}
                  endpoint="reports"
                  onReload={reload}
                />
              </TableCell>
            </TableRow>
          ))}
          {!loading && !items.length && (
            <TableRow className="hover:bg-transparent">
              <TableCell colSpan={4} className="h-24 text-center text-muted-foreground">
                {t('sharedNoData')}
              </TableCell>
            </TableRow>
          )}
        </TableBody>
      </Table>
    </ReportLayout>
  );
}
