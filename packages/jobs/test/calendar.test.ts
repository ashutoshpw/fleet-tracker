import { expect, test } from 'bun:test';
import { Schedule } from '../src/calendar/schedule';

// What Traccar's own Calendar class answered. The Rust server is tested with the same file.
const vectors = new URL('../../../crates/processing/tests/vectors/calendars.jsonl', import.meta.url);

type Check = [moment: number, periods: [number, number][] | null];

test('schedules equal those of Traccar', async () => {
  const cases = (await Bun.file(vectors).text()).trim().split('\n').map((line) => JSON.parse(line) as { text: string; checks: Check[] | null });
  let checks = 0;
  for (const { text, checks: expected } of cases) {
    if (expected === null || expected === undefined) {
      expect(() => new Schedule(text), text).toThrow();
      continue;
    }
    let schedule: Schedule | undefined;
    for (const [moment, periods] of expected) {
      checks += 1;
      let actual: number[][] | null = null;
      try {
        schedule ??= new Schedule(text);
        actual = schedule.findPeriods(new Date(moment * 1000)).map(({ start, end }) => [start.getTime() / 1000, end.getTime() / 1000]);
      } catch {}
      if (!Bun.deepEquals(actual, periods)) expect({ text, moment, periods: actual }).toEqual({ text, moment, periods });
    }
  }
  expect(checks).toBeGreaterThan(5000);
});

test('a rule with very many dates is refused, so that one tenant cannot stop the others', () => {
  const list = (end: number) => Array.from({ length: end }, (_, index) => index).join();
  const event = (end: string, rules: string) => new Schedule([
    'BEGIN:VCALENDAR', 'BEGIN:VEVENT', 'DTSTART:20250101T000000', `DTEND:${end}`, rules, 'END:VEVENT', 'END:VCALENDAR',
  ].join('\n'));
  const everySecond = `BYHOUR=${list(24)};BYMINUTE=${list(60)};BYSECOND=${list(60)}`;
  const start = performance.now();
  for (const schedule of [
    event('20250101T000001', `RRULE:FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;${everySecond}`),
    event('20250101T000001', 'RRULE:FREQ=SECONDLY;COUNT=2000000000\n'.repeat(200).trimEnd()),
  ]) {
    expect(() => schedule.findPeriods(new Date('2025-08-09T10:30:00Z'))).toThrow('too many repetitions');
  }
  expect(performance.now() - start).toBeLessThan(5000);
});
