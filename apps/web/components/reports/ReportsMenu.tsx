// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { usePathname, useSearchParams } from 'next/navigation';
import {
  BellRingIcon,
  CalendarClockIcon,
  ChartColumnIcon,
  ChartLineIcon,
  CirclePauseIcon,
  CirclePlayIcon,
  HistoryIcon,
  LayersIcon,
  ListIcon,
  MapPinnedIcon,
  RouteIcon,
  ScrollTextIcon,
  ShieldCheckIcon,
} from 'lucide-react';
import { MenuItem, MenuList } from '@/components/common/MenuItem';
import { Separator } from '@/components/ui/separator';
import { useTranslation } from '@/lib/i18n/provider';
import { useAdministrator, useRestriction } from '@/lib/permissions';

/** These show one device only. */
const singleDevicePages = ['/reports/chart', '/reports/route', '/replay'];

/** A link to another report that keeps the chosen devices and groups. */
export const buildReportLink = (path: string, current: URLSearchParams): string => {
  const params = new URLSearchParams();
  const deviceIds = current.getAll('deviceId');
  if (singleDevicePages.includes(path)) {
    const first = deviceIds.find((id) => id !== 'all');
    if (first !== undefined) {
      params.append('deviceId', first);
    }
  } else {
    deviceIds.forEach((id) => params.append('deviceId', id));
    current.getAll('groupId').forEach((id) => params.append('groupId', id));
  }
  const search = params.toString();
  return search ? `${path}?${search}` : path;
};

export function ReportsMenu() {
  const t = useTranslation();
  const pathname = usePathname();
  const searchParams = new URLSearchParams(useSearchParams());
  const admin = useAdministrator();
  const readonly = useRestriction('readonly');

  const reports = [
    { path: '/reports/combined', title: t('reportCombined'), icon: LayersIcon },
    { path: '/reports/events', title: t('reportEvents'), icon: BellRingIcon },
    { path: '/reports/geofences', title: t('sharedGeofences'), icon: MapPinnedIcon },
    { path: '/reports/trips', title: t('reportTrips'), icon: CirclePlayIcon },
    { path: '/reports/stops', title: t('reportStops'), icon: CirclePauseIcon },
    { path: '/reports/summary', title: t('reportSummary'), icon: ListIcon },
    { path: '/reports/chart', title: t('reportChart'), icon: ChartLineIcon },
    { path: '/replay', title: t('reportReplay'), icon: HistoryIcon },
    { path: '/reports/route', title: t('reportPositions'), icon: RouteIcon },
  ];

  return (
    <>
      <MenuList>
        {reports.map(({ path, title, icon }) => (
          <MenuItem
            key={path}
            title={title}
            link={buildReportLink(path, searchParams)}
            icon={icon}
            selected={pathname === path}
          />
        ))}
      </MenuList>
      <Separator />
      <MenuList>
        <MenuItem
          title={t('sharedLogs')}
          link="/reports/logs"
          icon={ScrollTextIcon}
          selected={pathname === '/reports/logs'}
        />
        {!readonly && (
          <MenuItem
            title={t('reportScheduled')}
            link="/reports/scheduled"
            icon={CalendarClockIcon}
            selected={pathname === '/reports/scheduled'}
          />
        )}
        {admin && (
          <MenuItem
            title={t('statisticsTitle')}
            link="/reports/statistics"
            icon={ChartColumnIcon}
            selected={['/reports/statistics', '/reports/device-statistics'].includes(pathname)}
          />
        )}
        {admin && (
          <MenuItem
            title={t('reportAudit')}
            link="/reports/audit"
            icon={ShieldCheckIcon}
            selected={pathname === '/reports/audit'}
          />
        )}
      </MenuList>
    </>
  );
}
