// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useEffect, useMemo, useState, type ReactNode } from 'react';
import dayjs from 'dayjs';
import { TextField } from '@/components/common/fields';
import { SelectField } from '@/components/common/SelectField';
import { SplitButton } from '@/components/common/SplitButton';
import { Button } from '@/components/ui/button';
import { useTranslation } from '@/lib/i18n/provider';
import { useQueryParams } from '@/lib/navigation';
import { useRestriction } from '@/lib/permissions';
import type { Calendar, ScheduledReport } from '@/lib/types';
import { getPeriodRange, isValidRange } from '@/lib/util/report-period';
import {
  reportsActions,
  useDeviceNames,
  useGroupsStore,
  useReportsStore,
  type ReportPeriod,
  type ReportRange,
} from '@/store';
import { PeriodField } from './PeriodField';

export type ExportFormat = 'xlsx' | 'pdf' | 'csv' | 'gpx' | 'kml' | 'kmz';

export interface ReportQuery {
  deviceIds: number[];
  groupIds: number[];
  /** ISO times. */
  from: string;
  to: string;
}

/** What `onSchedule` gets. The page adds the report's `type` and may add attributes. */
export type ReportSchedule = Pick<ScheduledReport, 'description' | 'calendarId' | 'attributes'>;

type Mode = 'json' | 'schedule';
type Option = Mode | 'print' | ExportFormat;

interface Props {
  /** `none` leaves the device out, for reports about the server. */
  deviceType: 'none' | 'single' | 'multiple';
  /**
   * Loads the report. It runs when the query in the address changes and when this function changes,
   * so wrap it in `useCatchCallback`.
   */
  onShow: (query: ReportQuery) => void;
  onExport?: (query: ReportQuery & { format: ExportFormat }) => void;
  onSchedule?: (deviceIds: number[], groupIds: number[], report: ReportSchedule) => void;
  /** The formats that `onExport` can write. */
  formats?: readonly ExportFormat[];
  loading?: boolean;
  /** More fields, shown before the button. */
  children?: ReactNode;
}

const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name);

const useReportOptions = () => {
  const t = useTranslation();
  const devices = useDeviceNames();
  const groups = useGroupsStore((state) => state.items);
  const deviceList = useMemo<{ id: number | 'all'; name: string }[]>(
    () => [{ id: 'all', name: t('notificationAlways') }, ...Object.values(devices).sort(byName)],
    [devices, t],
  );
  const groupList = useMemo(() => Object.values(groups).sort(byName), [groups]);
  return { deviceList, groupList };
};

/**
 * The controls above a report. The chosen devices and the period are in the address, so a report
 * can be linked to and survives a reload.
 */
export function ReportFilter({
  deviceType,
  onShow,
  onExport,
  onSchedule,
  formats = [],
  loading = false,
  children,
}: Props) {
  const t = useTranslation();
  const readonly = useRestriction('readonly');
  const { deviceList, groupList } = useReportOptions();
  const [params, setParams] = useQueryParams();

  const from = params.get('from');
  const to = params.get('to');
  const deviceKeys = useMemo(
    () => params.getAll('deviceId').map((id) => (id === 'all' ? id : Number(id))),
    [params],
  );
  const groupIds = useMemo(() => params.getAll('groupId').map(Number), [params]);
  // Without device IDs the server reports on every device, which is what "all" stands for.
  const deviceIds = useMemo(
    () => deviceKeys.filter((id): id is number => id !== 'all'),
    [deviceKeys],
  );

  const [{ period, range }, setPeriodState] = useState<{
    period: ReportPeriod;
    range: ReportRange;
  }>(() => {
    const saved = useReportsStore.getState();
    const linked = params.get('period') as ReportPeriod | null;
    const initial = linked ?? (from && to ? 'custom' : saved.period);
    if (from && to) {
      return { period: initial, range: [from, to] };
    }
    return { period: initial, range: (!linked && saved.range) || getPeriodRange(initial) };
  });

  const [mode, setMode] = useState<Mode>('json');
  const [description, setDescription] = useState('');
  const [calendarId, setCalendarId] = useState<number | null>(null);

  useEffect(() => {
    if (from && to) {
      onShow({ deviceIds, groupIds, from, to });
    }
  }, [deviceIds, groupIds, from, to, onShow]);

  /** Changes the devices or groups. The old result no longer fits, so the range goes too. */
  const updateParams = (key: 'deviceId' | 'groupId', values: readonly (string | number)[]) => {
    const next = new URLSearchParams(params);
    [key, 'from', 'to'].forEach((name) => next.delete(name));
    values.forEach((value) => next.append(key, String(value)));
    setParams(next);
  };

  const showReport = () => {
    reportsActions.updatePeriod(period, range);
    const next = new URLSearchParams(params);
    next.set('period', period);
    next.set('from', dayjs(range[0]).toISOString());
    next.set('to', dayjs(range[1]).toISOString());
    setParams(next);
  };

  const nothingChosen =
    (deviceType === 'single' && !deviceKeys.length) ||
    (deviceType === 'multiple' && !deviceKeys.length && !groupIds.length);
  const disabled =
    nothingChosen ||
    loading ||
    (mode === 'schedule' ? !description || !calendarId : !isValidRange(range));

  const options: Partial<Record<Option, string>> = {
    json: t(loading ? 'sharedLoading' : 'reportShow'),
  };
  if (onExport && from && to && !loading) {
    formats.forEach((format) => {
      options[format] = `${t('reportExport')} (${format.toUpperCase()})`;
    });
    options.print = t('reportPrint');
  }
  if (onSchedule && !readonly) {
    options.schedule = t('reportSchedule');
  }

  const onSelect = (option: Option) => {
    if (option === 'json' || option === 'schedule') {
      setMode(option);
    } else if (option === 'print') {
      window.print();
    } else if (from && to) {
      onExport?.({ deviceIds, groupIds, from, to, format: option });
    }
  };

  const onClick = () => {
    if (mode === 'schedule') {
      onSchedule?.(deviceIds, groupIds, {
        description,
        calendarId: calendarId ?? 0,
        attributes: {},
      });
    } else {
      showReport();
    }
  };

  return (
    <div className="sticky start-0 flex shrink-0 flex-wrap items-end gap-3 border-b p-3 *:min-w-0 *:flex-[1_1_10rem] md:px-4 print:hidden">
      {deviceType === 'single' && (
        <SelectField<{ id: number | 'all'; name: string }, number | 'all'>
          label={t('reportDevice')}
          data={deviceList.filter((device) => device.id !== 'all')}
          value={deviceKeys[0]}
          onChange={(id) => updateParams('deviceId', id === null ? [] : [id])}
        />
      )}
      {deviceType === 'multiple' && (
        <>
          <SelectField<{ id: number | 'all'; name: string }, number | 'all'>
            label={t('deviceTitle')}
            data={deviceList}
            value={deviceKeys}
            allValue="all"
            onChange={(ids) => updateParams('deviceId', ids)}
            multiple
            singleLine
          />
          <SelectField
            label={t('settingsGroups')}
            data={groupList}
            value={groupIds}
            onChange={(ids) => updateParams('groupId', ids)}
            multiple
            singleLine
          />
        </>
      )}
      {mode === 'schedule' ? (
        <>
          <TextField label={t('sharedDescription')} value={description} onChange={setDescription} />
          <SelectField<Calendar>
            label={t('sharedCalendar')}
            endpoint="calendars"
            value={calendarId}
            onChange={setCalendarId}
          />
        </>
      ) : (
        <PeriodField
          period={period}
          range={range}
          onChange={(nextPeriod, nextRange) =>
            setPeriodState({ period: nextPeriod, range: nextRange })
          }
          disabled={loading}
        />
      )}
      {children}
      <div>
        {Object.keys(options).length === 1 ? (
          <Button className="w-full" disabled={disabled} onClick={onClick}>
            <span className="truncate">{options.json}</span>
          </Button>
        ) : (
          <SplitButton<Option>
            options={options}
            selected={mode}
            onSelect={onSelect}
            onClick={onClick}
            disabled={disabled}
          />
        )}
      </div>
    </div>
  );
}
