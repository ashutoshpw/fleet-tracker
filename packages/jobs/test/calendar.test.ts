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
