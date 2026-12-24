import { readEntity } from '@fleet/api/jobs';
import {
  create, Device, Driver, Event, Geofence, Maintenance, type Model, Position, Server, User,
} from '@fleet/api/models';
import { describe, expect, test } from 'bun:test';
import { type EventDetails, formatEvent, formatMessage, type Recipient } from '../../src/templates/formatter';
import { formatDecimal } from '../../src/templates/tools';
import { render } from '../../src/templates/velocity';

const folder = new URL('.', import.meta.url).pathname;

/** The cases as text, so that the reader sees `60.0` and `42` as different numbers. */
const source = await Bun.file(`${folder}cases.json`).text();
const { cases } = JSON.parse(source) as { cases: { name: string; expiration: string; reportUrl: string; event: { attributes: object } }[] };
type Expected = [caseName: string, language: string, template: string, subject: string, digest: string, body: string];
const expected = JSON.parse(new TextDecoder().decode(
  Bun.gunzipSync(await Bun.file(`${folder}expected.json.gz`).bytes()))) as Expected[];

/** One object of a case, read from the original text. */
function read<M extends Model>(caseName: string, member: string, model: M) {
  const from = source.indexOf(`"name": "${caseName}"`);
  const next = source.indexOf('\n    {', from);
  const text = source.slice(from, next < 0 ? undefined : next);
  const start = new RegExp(`\\n      "${member}": `).exec(text);
  if (!start) return null;
  let depth = 0;
  let end = start.index + start[0].length;
  const first = end;
  do {
    if (text[end] === '{') depth += 1;
    if (text[end] === '}') depth -= 1;
    end += 1;
  } while (depth > 0);
  return readEntity(model as M, text.slice(first, end)) as Record<string, unknown> | null;
}

describe('every template reads like the original', () => {
  for (const { name, expiration, reportUrl } of cases) {
    test(name, () => {
      const parts = expected.filter(([caseName]) => caseName === name);
      expect(parts.length).toBeGreaterThan(300);
      const [server, user] = [read(name, 'server', Server) as Server, read(name, 'user', User) as User];
      const details = {
        notification: null,
        event: read(name, 'event', Event), position: read(name, 'position', Position), device: read(name, 'device', Device),
        geofence: read(name, 'geofence', Geofence), maintenance: read(name, 'maintenance', Maintenance),
        driver: read(name, 'driver', Driver),
      } as EventDetails;
      for (const [, language, template, subject, digest, body] of parts) {
        const recipient: Recipient = {
          server, webUrl: 'https://fleet.example', token: 'TOKEN',
          user: { ...user, attributes: { ...user.attributes, language } },
        };
        const message = /Expiration|scheduledReport/.test(template)
          ? formatMessage(recipient, template, { expiration: new Date(expiration), reportUrl, device: details.device })
          : formatEvent(recipient, { ...details, event: { ...details.event, type: template } });
        expect([language, template, message]).toEqual([language, template, { subject, digest, body, priority: false }]);
      }
    });
  }
});

test('the Russian template that Traccar cannot read', () => {
  const recipient = { server: create(Server), user: create(User, { attributes: { language: 'ru' } }), webUrl: '', token: '' };
  const event = create(Event, { type: 'deviceFuelDrop', eventTime: new Date(0) });
  const { subject } = formatEvent(recipient, {
    notification: null, event, position: null, device: create(Device, { name: 'Car' }), geofence: null, maintenance: null, driver: null,
  });
  expect(subject).toBe('Car: сброс топлива');
});

test('decimals', () => {
  expect([0.25, 0.35, 0.75, 1.25, 0, 100.05, 2.249].map(formatDecimal)).toEqual(['0.2', '0.3', '0.8', '1.2', '0.0', '100.0', '2.2']);
});

test('text that looks like a template is not one', () => {
  expect(render('$name costs $5 #1 $ $unknown.name', { name: '$other #end' })).toBe('$other #end costs $5 #1 $ $unknown.name');
  expect(() => render('#if($a) b', {})).toThrow('missing #end');
});
