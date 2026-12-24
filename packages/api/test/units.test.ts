import { describe, expect, test } from 'bun:test';
import { createHash, validatePassword } from '../src/auth/hashing';
import { readCookie } from '../src/auth/sessions';
import { createTotpKey, totpCode, verifyTotp } from '../src/auth/totp';
import { Config, environmentName, Keys } from '../src/config/index';
import { lookupAttribute, type LookupSource } from '../src/config/lookup';
import { BodyException } from '../src/errors';
import { positionsCsv } from '../src/export/csv';
import { geofenceGeometry, positionFilter } from '../src/geofence/geometry';
import { parseJson } from '../src/json/parser';
import { parseBodyDate, readEntity } from '../src/json/reader';
import { formatDouble, writeValue } from '../src/json/writer';
import { passwordResetMail } from '../src/mail/index';
import { checkCalendar } from '../src/model/ical';
import { create, Device, Geofence, Position, writeEntity } from '../src/model/index';

describe('JSON', () => {
  test('numbers keep their type and all digits', () => {
    for (const text of ['{"a":1.0,"b":1,"c":[2.0,3]}', '12345678901234567890', '-0.0', '1.0E-4', '1.2345678E7', '{"a":{"b":null}}']) {
      expect(writeValue(parseJson(text), /^-?\d+\./.test(text))).toBe(text);
    }
    expect([0, 1, 0.1, 1e7, 1234567.5, 1e-3, 1e-4, -2.5e21].map(formatDouble))
      .toEqual(['0.0', '1.0', '0.1', '1.0E7', '1234567.5', '0.001', '1.0E-4', '-2.5E21']);
  });

  test('a member called __proto__ is only a member', () => {
    const device = readEntity(Device, '{"name":"n","attributes":{"__proto__":{"admin":true}}}')!;
    expect((device.attributes as { admin?: boolean }).admin).toBeUndefined();
    expect(({} as { admin?: boolean }).admin).toBeUndefined();
    expect(writeEntity(Device, device)).toContain('"attributes":{"__proto__":{"admin":true}}');
  });

  test('deep nesting is refused without a crash', () => {
    expect(() => parseJson('['.repeat(200_000))).toThrow(BodyException);
  });

  test('dates of request bodies', () => {
    const iso = (text: string) => parseBodyDate(text)?.toISOString() ?? null;
    expect(iso('2024-02-29')).toBe('2024-02-29T00:00:00.000Z');
    expect(iso('2024-01-01T10:00:00+0530')).toBe('2024-01-01T04:30:00.000Z');
    expect(iso('2024-01-01T10:00')).toBe('2024-01-01T10:00:00.000Z');
    expect(iso('1700000000000')).toBe('2023-11-14T22:13:20.000Z');
    expect([iso('tomorrow'), iso('2024-13-01'), iso('01/02/2024')]).toEqual([null, null, null]);
  });
});

describe('configuration', () => {
  test('variables follow the names of Traccar', () => {
    expect(environmentName('geocoder.onRequest')).toBe('GEOCODER_ON_REQUEST');
    expect(environmentName('web.url')).toBe('WEB_URL');
    const config = new Config({ WEB_URL: 'https://x.example/', GEOCODER_ENABLE: 'TRUE', USERS_DEFAULT_DEVICE_LIMIT: '5' });
    expect([config.webUrl, config.boolean(Keys.GEOCODER_ENABLE), config.number(Keys.USERS_DEFAULT_DEVICE_LIMIT), config.mode])
      .toEqual(['https://x.example', true, 5, 'saas']);
  });

  test('settings are looked up on the device, its groups, the server and the configuration', async () => {
    const limit = Keys.EVENT_OVERSPEED_LIMIT;
    const groups = new Map([[1, { groupId: 2, attributes: {} }], [2, { groupId: 1, attributes: { [limit.key]: '40' } }]]);
    const source = (device: LookupSource['device'], server = {}): LookupSource => ({
      device, group: async (id) => groups.get(id) ?? null, server: async () => ({ attributes: server }), config: new Config({}),
    });
    expect(await lookupAttribute(source({ groupId: 1, attributes: { [limit.key]: 30 } }), limit)).toBe(30);
    expect(await lookupAttribute(source({ groupId: 1, attributes: {} }), limit)).toBe(40);
    expect(await lookupAttribute(source({ groupId: 0, attributes: {} }, { [limit.key]: 50 }), limit)).toBe(50);
    expect(await lookupAttribute(source({ groupId: 0, attributes: {} }), limit)).toBe(limit.defaultValue as number);
  });
});

describe('credentials', () => {
  const salt = '00'.repeat(24);

  test('password hashes, old and new', async () => {
    // Computed with Python's hashlib.
    expect(await validatePassword('admin', 'd33dca55abd4cc5bc76f2bc0b4e603fe2c6f61f4c1ef2d47', salt)).toBe(true);
    const modern = 'PBKDF2WithHmacSHA256$200000$875ab35a3131a6f3984a354d71bc6cf7ab1f0110a1e745c3';
    expect(await validatePassword('admin', modern, salt)).toBe(true);
    expect(await validatePassword('admin', modern, salt)).toBe(true);
    expect(await validatePassword('Admin', modern, salt)).toBe(false);
    const { hash, salt: fresh } = await createHash('pässword');
    expect(await validatePassword('pässword', hash, fresh)).toBe(true);
  });

  test('one-time codes', () => {
    // RFC 6238, SHA-1, cut to six digits.
    const key = 'GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ';
    expect(totpCode(key, 59_000)).toBe('287082');
    expect(totpCode(key, 1_111_111_109_000)).toBe('081804');
    expect(verifyTotp(key, 81_804, 1_111_111_109_000)).toBe(true);
    expect(verifyTotp(key, 81_804, 1_111_111_109_000 + 300_000)).toBe(false);
    expect(createTotpKey()).toMatch(/^[A-Z2-7]{32}$/);
  });

  test('cookies', () => {
    expect(readCookie('a=1; JSESSIONID=x=y ; b', 'JSESSIONID')).toBe('x=y');
    expect(readCookie('XJSESSIONID=1', 'JSESSIONID')).toBeNull();
    expect(readCookie(null, 'JSESSIONID')).toBeNull();
  });
});

describe('geofences', () => {
  const contains = (area: string, latitude: number, longitude: number, attributes = {}) =>
    geofenceGeometry(create(Geofence, { area, attributes })).containsPoint(latitude, longitude);
  const crosses = (area: string, ...points: [number, number, number, number]) =>
    geofenceGeometry(create(Geofence, { area, attributes: { polylineDistance: 0 } })).intersectsSegment(...points);

  test('circles', () => {
    const area = 'CIRCLE (55.75414 37.6204, 100)';
    expect([contains(area, 55.75477, 37.62025), contains(area, 55.75545, 37.61921)]).toEqual([true, false]);
    expect([crosses(area, 55.75214, 37.6204, 55.75614, 37.6204), crosses(area, 55.76414, 37.6204, 55.77414, 37.6204)])
      .toEqual([true, false]);
  });

  test('polygons', () => {
    const area = 'POLYGON ((55.75474 37.61823, 55.75513 37.61888, 55.7535 37.6222, 55.75315 37.62165))';
    expect([contains(area, 55.75476, 37.61915), contains(area, 55.75545, 37.61921)]).toEqual([true, false]);
    expect([crosses(area, 55.752, 37.61915, 55.756, 37.61915), crosses(area, 55.76, 37.61915, 55.77, 37.61915)]).toEqual([true, false]);
    const dateLine = 'POLYGON ((66.9494 179.838, 66.9508 -179.8496, 66.8406 -180.0014))';
    expect([contains(dateLine, 66.9015, -180.0096), contains(dateLine, 66.9015, 179.991), contains(dateLine, 66.8368, -179.8792)])
      .toEqual([true, true, false]);
    const zero = 'POLYGON ((51.1966 -0.6207, 51.1897 0.4147, 50.9377 0.5136, 50.8675 -0.6082))';
    expect([contains(zero, 51.0466, -0.0165), contains(zero, 51.0466, 0.018), contains(zero, 50.9477, 0.5836)]).toEqual([true, true, false]);
  });

  test('lines', () => {
    const area = 'LINESTRING (56.83777 60.59833, 56.83766 60.5968)';
    expect(contains(area, 56.83801, 60.59748, { polylineDistance: 35 })).toBe(true);
    expect(contains(area, 56.83801, 60.59748, { polylineDistance: 15 })).toBe(false);
    expect([crosses(area, 56.837, 60.597565, 56.8384, 60.597565), crosses(area, 56.8, 60.5, 56.81, 60.51)]).toEqual([true, false]);
    const dateLine = 'LINESTRING (66.9494 179.838, 66.9508 -179.8496)';
    expect([contains(dateLine, 66.95, 180), contains(dateLine, 66.96, 180), contains(dateLine, 66.9509, -179.83)]).toEqual([true, false, false]);
  });

  test('floor and ceiling', () => {
    const inside = positionFilter(create(Geofence, { area: 'CIRCLE (1 1, 100)', attributes: { floor: 10, ceiling: 20 } }));
    expect([5, 15, 25].map((altitude) => inside({ latitude: 1, longitude: 1, altitude }))).toEqual([false, true, false]);
  });
});

test('calendars need a complete outline', () => {
  const check = (text: string) => () => checkCalendar(new TextEncoder().encode(text));
  expect(check('BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:a\r\n b\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n')).not.toThrow();
  expect(check('BEGIN:VCALENDAR\nBEGIN:VEVENT\nEND:VCALENDAR')).toThrow('Expected [VEVENT]');
  expect(check('BEGIN:VCALENDAR\n')).toThrow('Unexpected end of file');
  expect(check('hello')).toThrow('Expected [BEGIN]');
});

test('formulas do not reach spreadsheets', () => {
  const position = create(Position, {
    id: 1, address: '=HYPERLINK("x")', attributes: { note: '@cmd', ok: 'a,b' },
    serverTime: new Date(0), deviceTime: new Date(0), fixTime: new Date(0),
  });
  const [, row] = positionsCsv([position], 'Asia/Kolkata').split('\n');
  expect(row).toBe('1,0,,1970-01-01 05:30:00,1970-01-01 05:30:00,1970-01-01 05:30:00,false,0.0,0.0,0.0,0.0,0.0,,0.0,,"a,b"');
});

test('the password mail speaks the language of the user', () => {
  const mail = passwordResetMail({ to: 'a@x.example', language: 'pt_BR', webUrl: 'https://x.example', token: 't' });
  expect(mail.subject).toBe('Redefinição de senha');
  expect(mail.html).toContain('reset-password?token=t');
  expect(passwordResetMail({ to: '', language: 'xx', webUrl: '', token: '' }).subject).toBe('Password reset');
});
