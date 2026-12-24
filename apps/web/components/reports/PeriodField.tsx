// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
'use client';

import { useId } from 'react';
import { CheckIcon, ChevronLeftIcon, ChevronRightIcon } from 'lucide-react';
import { Field, TextField } from '@/components/common/fields';
import { IconButton } from '@/components/common/IconButton';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { useTranslation } from '@/lib/i18n/provider';
import { cn } from '@/lib/utils';
import {
  getPeriodRange,
  isValidRange,
  shiftRange,
  toInputDateTime,
} from '@/lib/util/report-period';
import type { ReportPeriod, ReportRange } from '@/store';

interface Props {
  period: ReportPeriod;
  range: ReportRange;
  onChange: (period: ReportPeriod, range: ReportRange) => void;
  disabled?: boolean;
  /** Applied to each field. */
  className?: string;
}

/** Today, this week, this month or any range, with buttons to go back and forth. */
export function PeriodField({ period, range, onChange, disabled, className }: Props) {
  const t = useTranslation();
  const id = useId();
  const valid = isValidRange(range);

  const periods: [ReportPeriod, string][] = [
    ['day', t('reportToday')],
    ['week', t('reportThisWeek')],
    ['month', t('reportThisMonth')],
    ['custom', t('reportCustom')],
  ];

  const describeRange = () => {
    if (period === 'custom' || !valid) {
      return t('reportCustom');
    }
    const format = new Intl.DateTimeFormat(undefined, {
      year: 'numeric',
      month: period === 'month' ? 'long' : 'short',
      day: period === 'month' ? undefined : 'numeric',
    });
    return format.formatRange(new Date(range[0]), new Date(range[1]));
  };

  // Choosing the current entry again goes back to the present, which a select would not report.
  const choose = (next: ReportPeriod) =>
    onChange(next, next === 'custom' ? range : getPeriodRange(next));

  const shift = (direction: 1 | -1) => onChange(period, shiftRange(period, range, direction));

  return (
    <>
      <Field label={t('reportPeriod')} id={id} className={cn('basis-56!', className)}>
        <div className="flex h-9 items-center rounded-md border border-input bg-card px-0.5 pointer-coarse:h-auto">
          <IconButton
            label={t('fleetPreviousPeriod')}
            disabled={disabled || !valid}
            onClick={() => shift(-1)}
          >
            <ChevronLeftIcon className="rtl:rotate-180" />
          </IconButton>
          <DropdownMenu>
            <DropdownMenuTrigger
              id={id}
              className="h-full min-w-0 flex-1 truncate rounded-sm px-1 text-center outline-none focus-visible:ring-[3px] focus-visible:ring-ring/50"
            >
              {describeRange()}
            </DropdownMenuTrigger>
            <DropdownMenuContent align="center">
              {periods.map(([key, title]) => (
                <DropdownMenuItem key={key} onSelect={() => choose(key)}>
                  <CheckIcon className={cn(key !== period && 'invisible')} />
                  {title}
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
          <IconButton
            label={t('fleetNextPeriod')}
            disabled={disabled || !valid}
            onClick={() => shift(1)}
          >
            <ChevronRightIcon className="rtl:rotate-180" />
          </IconButton>
        </div>
      </Field>
      {period === 'custom' && (
        <>
          <TextField
            label={t('reportFrom')}
            type="datetime-local"
            className={className}
            value={toInputDateTime(range[0])}
            onChange={(from) => onChange(period, [from, range[1]])}
          />
          <TextField
            label={t('reportTo')}
            type="datetime-local"
            className={className}
            value={toInputDateTime(range[1])}
            onChange={(to) => onChange(period, [range[0], to])}
            error={!valid}
          />
        </>
      )}
    </>
  );
}
