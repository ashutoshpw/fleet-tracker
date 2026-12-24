import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { createServer, type Server, type Socket } from 'node:net';
import type { AddressInfo } from 'node:net';
import { escapeFilter } from '../src/auth/ldap';
import { databaseAvailable, startApi, type TestApi } from './support';

/** Just enough LDAP for a bind and a search with one equality filter. */
const encode = (tag: number, ...parts: Uint8Array[]): Buffer => {
  const content = Buffer.concat(parts);
  const length = content.length < 128 ? [content.length] : [0x82, content.length >> 8, content.length & 255];
  return Buffer.concat([Buffer.from([tag, ...length]), content]);
};
const text = (value: string) => encode(4, Buffer.from(value));

interface Part { tag: number; content: Buffer; size: number }

function decode(data: Buffer): Part | null {
  if (data.length < 2) return null;
  let length = data[1]!;
  let offset = 2;
  if (length > 128) {
    const count = length - 128;
    if (data.length < 2 + count) return null;
    length = data.readUIntBE(2, count);
    offset += count;
  }
  return data.length < offset + length ? null
    : { tag: data[0]!, content: data.subarray(offset, offset + length), size: offset + length };
}

function parts(data: Buffer): Part[] {
  const result: Part[] = [];
  for (let rest = data; ;) {
    const part = decode(rest);
    if (!part) return result;
    result.push(part);
    rest = rest.subarray(part.size);
  }
}

const PEOPLE = [
  { dn: 'uid=anna,dc=x', password: 'anna-pw', uid: 'anna', cn: 'Anna', mail: 'Anna@x.example', admin: true },
  { dn: 'uid=ben,dc=x', password: 'ben-pw', uid: 'ben', cn: 'Ben', mail: 'ben@x.example', admin: false },
];

function answer(socket: Socket, message: Buffer): void {
  const [id, operation] = parts(message) as [Part, Part];
  const reply = (...content: Uint8Array[]) => socket.write(encode(0x30, encode(2, id.content), ...content));
  const result = (tag: number, code: number) =>
    reply(encode(tag, encode(10, Buffer.from([code])), text(''), text('')));
  if (operation.tag === 0x60) {
    const [, dn, password] = parts(operation.content) as [Part, Part, Part];
    const person = PEOPLE.find((candidate) => candidate.dn === dn.content.toString());
    result(0x61, dn.content.toString() === 'cn=reader' || person?.password === password.content.toString() ? 0 : 49);
  } else if (operation.tag === 0x63) {
    const filter = parts(operation.content)[6]!.content.toString('latin1');
    for (const { dn, uid, cn, mail, admin } of PEOPLE) {
      if (!filter.includes(uid) || (filter.includes('admins') && !admin)) continue;
      const attributes = Object.entries({ uid, cn, mail }).map(([name, value]) => encode(0x30, text(name), encode(0x31, text(value))));
      reply(encode(0x64, text(dn), encode(0x30, ...attributes)));
    }
    result(0x65, 0);
  }
}

describe.skipIf(!databaseAvailable)('LDAP', () => {
  let api: TestApi;
  let server: Server;

  beforeAll(async () => {
    server = createServer((socket) => {
      let data = Buffer.alloc(0);
      socket.on('error', () => {});
      socket.on('data', (chunk: Buffer) => {
        data = Buffer.concat([data, chunk]);
        for (let message = decode(data); message; message = decode(data)) {
          answer(socket, message.content);
          data = data.subarray(message.size);
        }
      });
    });
    await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
    api = await startApi({
      FLEET_MODE: 'single', LDAP_URL: `ldap://127.0.0.1:${(server.address() as AddressInfo).port}`, LDAP_USER: 'cn=reader',
      LDAP_PASSWORD: 'r', LDAP_BASE: 'dc=x', LDAP_ID_ATTRIBUTE: 'uid', LDAP_ADMIN_GROUP: 'cn=admins',
    });
    await api.json('POST', '/users', { json: { name: 'Local', email: 'local@x.example', password: 'local' } });
  });
  afterAll(async () => {
    server?.close();
    await api?.stop();
  });

  test('people of the directory get an account at their first sign-in', async () => {
    const signIn = (email: string, password: string) => api.request('POST', '/session', { form: { email, password } });
    expect(await (await signIn('anna', 'anna-pw')).json()).toMatchObject({ login: 'anna', name: 'Anna', email: 'anna@x.example', administrator: true });
    expect(await (await signIn('ben', 'ben-pw')).json()).toMatchObject({ login: 'ben', administrator: false });
    expect((await signIn('ben', 'ben-pw')).status).toBe(200);
    expect((await signIn('anna@x.example', 'anna-pw')).status).toBe(200);
    expect(await api.json<object[]>('GET', '/users', { as: 'local@x.example:local' })).toHaveLength(3);
  });

  test('refusals', async () => {
    const status = async (email: string, password: string) =>
      (await api.request('POST', '/session', { form: { email, password } })).status;
    expect(await status('ben', 'anna-pw')).toBe(401);
    expect(await status('nobody', 'x')).toBe(401);
    expect(await status('carl', '')).toBe(401);
  });

  test('names cannot change the filter', () => {
    expect(escapeFilter('*)(uid=*')).toBe('\\2a\\29\\28uid\\3d\\2a');
  });
});
