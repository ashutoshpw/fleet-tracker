// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import dayjs from 'dayjs';
import type { ReportPeriod, ReportRange } from '@/store/reports';

export const getPeriodRange = (period: ReportPeriod, now = dayjs()): ReportRange =>
  period === 'custom'
    ? [now.subtract(1, 'hour').toISOString(), now.toISOString()]
    : [now.startOf(period).toISOString(), now.endOf(period).toISOString()];

export const isValidRange = ([from, to]: ReportRange): boolean => {
  const start = dayjs(from);
  const end = dayjs(to);
  return start.isValid() && end.isValid() && end.isAfter(start);
};

/** The same period further on (1) or back (-1). A custom range moves by its own length. */
export const shiftRange = (
  period: ReportPeriod,
  [from, to]: ReportRange,
  direction: 1 | -1,
): ReportRange => {
  const start = dayjs(from);
  const end = dayjs(to);
  if (period === 'custom') {
    const offset = end.diff(start) * direction;
    return [
      start.add(offset, 'millisecond').toISOString(),
      end.add(offset, 'millisecond').toISOString(),
    ];
  }
  const shifted = start.add(direction, period).startOf(period);
  return [shifted.toISOString(), shifted.endOf(period).toISOString()];
};

/** The value that an input of type `datetime-local` wants, in local time. */
export const toInputDateTime = (value: string): string => {
  const date = dayjs(value);
  // Some languages have their own digits, which the input does not understand.
  return value && date.isValid() ? date.locale('en').format('YYYY-MM-DDTHH:mm') : '';
};
