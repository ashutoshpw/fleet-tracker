// Ported from Traccar (https://github.com/traccar/traccar-web), Copyright Anton Tananaev and contributors, Apache License 2.0. Modified: rewritten in TypeScript.
import dayjs from 'dayjs';

/**
 * A simple calendar is an iCalendar file with one event, which is written and read line by line.
 * Traccar's own web app does the same and knows such a file by the PRODID line, so both that line
 * and the order of the lines have to stay as they are.
 */
const productId = '-//Traccar//NONSGML Traccar//EN';
const startLine = 5;
const endLine = 6;
const ruleLine = 7;

export const frequencies = ['ONCE', 'DAILY', 'WEEKLY', 'MONTHLY'] as const;
export type Frequency = (typeof frequencies)[number];

export interface SimpleCalendar {
  /** Local time in the calendar's zone, as `YYYY-MM-DDTHH:mm`. */
  start: string;
  end: string;
  startZone: string | undefined;
  endZone: string | undefined;
  frequency: Frequency;
  /** Weekdays such as `MO`, or days of the month. */
  days: string[];
}

export const localTimeZone = (): string => Intl.DateTimeFormat().resolvedOptions().timeZone;

const formatTime = (time: dayjs.ConfigType, zone = localTimeZone()) =>
  `TZID=${zone}:${dayjs(time).locale('en').format('YYYYMMDDTHHmmss')}`;

const parseTime = (line: string) => dayjs(line.slice(-15)).locale('en').format('YYYY-MM-DDTHH:mm');

const parseZone = (line: string) => /TZID=([^:;]+)/.exec(line)?.[1];

const formatRule = (frequency: Frequency, days: readonly string[] = []) => {
  const by = days.join(',');
  switch (frequency) {
    case 'DAILY':
      return 'RRULE:FREQ=DAILY';
    case 'WEEKLY':
      return `RRULE:FREQ=WEEKLY;BYDAY=${by || 'SU'}`;
    case 'MONTHLY':
      return `RRULE:FREQ=MONTHLY;BYMONTHDAY=${by || 1}`;
    default:
      return 'RRULE:FREQ=DAILY;COUNT=1';
  }
};

const parseRule = (rule: string): Pick<SimpleCalendar, 'frequency' | 'days'> => {
  if (rule.endsWith('COUNT=1')) {
    return { frequency: 'ONCE', days: [] };
  }
  const [first = '', second = ''] = rule.split(';');
  return {
    frequency: first.slice('RRULE:FREQ='.length) as Frequency,
    days: second.split('=')[1]?.split(',') ?? [],
  };
};

const decode = (data: string | null | undefined): string[] | null => {
  const text = data ? window.atob(data) : '';
  const lines = text.split('\n');
  return text.includes('//Traccar//') && lines.length > ruleLine ? lines : null;
};

/** Reads a stored calendar. Null when it is a file that somebody uploaded. */
export const parseSimpleCalendar = (data: string | null | undefined): SimpleCalendar | null => {
  const lines = decode(data);
  if (!lines) {
    return null;
  }
  const start = lines[startLine] ?? '';
  const end = lines[endLine] ?? '';
  return {
    start: parseTime(start),
    end: parseTime(end),
    startZone: parseZone(start),
    endZone: parseZone(end),
    ...parseRule(lines[ruleLine] ?? ''),
  };
};

/** Changes parts of a simple calendar and leaves the other lines alone. */
export const updateSimpleCalendar = (
  data: string,
  changes: Partial<Pick<SimpleCalendar, 'start' | 'end' | 'frequency' | 'days'>>,
): string => {
  const lines = decode(data);
  const current = parseSimpleCalendar(data);
  if (!lines || !current) {
    return data;
  }
  const { start, end, frequency, days } = changes;
  if (start) {
    lines[startLine] = `DTSTART;${formatTime(start, current.startZone)}`;
  }
  if (end) {
    lines[endLine] = `DTEND;${formatTime(end, current.endZone)}`;
  }
  if (frequency) {
    lines[ruleLine] = formatRule(frequency);
  } else if (days) {
    lines[ruleLine] = formatRule(current.frequency, days);
  }
  return window.btoa(lines.join('\n'));
};

/** An hour from now, every day. */
export const createSimpleCalendar = (): string =>
  window.btoa(
    [
      'BEGIN:VCALENDAR',
      'VERSION:2.0',
      `PRODID:${productId}`,
      'BEGIN:VEVENT',
      'UID:00000000-0000-0000-0000-000000000000',
      `DTSTART;${formatTime(dayjs())}`,
      `DTEND;${formatTime(dayjs().add(1, 'hour'))}`,
      'RRULE:FREQ=DAILY',
      'SUMMARY:Event',
      'END:VEVENT',
      'END:VCALENDAR',
    ].join('\n'),
  );
