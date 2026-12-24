import { describe, expect, test } from 'bun:test';
import {
  createSimpleCalendar,
  localTimeZone,
  parseSimpleCalendar,
  updateSimpleCalendar,
} from '@/lib/util/simple-calendar';

/** As traccar-web writes it. */
const stored = (rule: string, zone = 'Europe/Berlin') =>
  btoa(
    [
      'BEGIN:VCALENDAR',
      'VERSION:2.0',
      'PRODID:-//Traccar//NONSGML Traccar//EN',
      'BEGIN:VEVENT',
      'UID:00000000-0000-0000-0000-000000000000',
      `DTSTART;TZID=${zone}:20260102T080000`,
      `DTEND;TZID=${zone}:20260102T173000`,
      rule,
      'SUMMARY:Event',
      'END:VEVENT',
      'END:VCALENDAR',
    ].join('\n'),
  );

describe('simple calendars', () => {
  test('reads what the original web app has written', () => {
    expect(parseSimpleCalendar(stored('RRULE:FREQ=WEEKLY;BYDAY=MO,FR'))).toEqual({
      start: '2026-01-02T08:00',
      end: '2026-01-02T17:30',
      startZone: 'Europe/Berlin',
      endZone: 'Europe/Berlin',
      frequency: 'WEEKLY',
      days: ['MO', 'FR'],
    });
    expect(parseSimpleCalendar(stored('RRULE:FREQ=DAILY;COUNT=1'))?.frequency).toBe('ONCE');
    expect(parseSimpleCalendar(stored('RRULE:FREQ=DAILY'))?.days).toEqual([]);
  });

  test('knows an uploaded file from a simple calendar', () => {
    expect(parseSimpleCalendar(btoa('BEGIN:VCALENDAR\nPRODID:-//Other//EN'))).toBeNull();
    expect(parseSimpleCalendar(undefined)).toBeNull();
  });

  test('changes one line and keeps the time zone', () => {
    const before = stored('RRULE:FREQ=DAILY');
    const lines = (data: string) => atob(data).split('\n');
    const changed = lines(updateSimpleCalendar(before, { start: '2026-03-04T09:15' }));
    expect(changed[5]).toBe('DTSTART;TZID=Europe/Berlin:20260304T091500');
    expect(changed.toSpliced(5, 1)).toEqual(lines(before).toSpliced(5, 1));

    const rule = (changes: Parameters<typeof updateSimpleCalendar>[1], from = before) =>
      lines(updateSimpleCalendar(from, changes))[7];
    expect(rule({ frequency: 'ONCE' })).toBe('RRULE:FREQ=DAILY;COUNT=1');
    expect(rule({ frequency: 'WEEKLY' })).toBe('RRULE:FREQ=WEEKLY;BYDAY=SU');
    expect(rule({ frequency: 'MONTHLY' })).toBe('RRULE:FREQ=MONTHLY;BYMONTHDAY=1');
    const monthly = updateSimpleCalendar(before, { frequency: 'MONTHLY' });
    expect(rule({ days: ['1', '15'] }, monthly)).toBe('RRULE:FREQ=MONTHLY;BYMONTHDAY=1,15');
    // An emptied time field leaves the time as it was.
    expect(updateSimpleCalendar(before, { start: '' })).toBe(before);
  });

  test('a new one lasts an hour, every day, in the local time zone', () => {
    const calendar = parseSimpleCalendar(createSimpleCalendar())!;
    expect(calendar.frequency).toBe('DAILY');
    expect(calendar.startZone).toBe(localTimeZone());
    expect(Date.parse(calendar.end) - Date.parse(calendar.start)).toBe(3_600_000);
  });
});
