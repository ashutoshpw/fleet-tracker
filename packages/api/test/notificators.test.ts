import { afterEach, beforeEach, describe, expect, test } from 'bun:test';
import { generateKeyPairSync, verify } from 'node:crypto';
import { Config } from '../src/config/index';
import { create, Event, Position, User } from '../src/model/index';
import { signAws } from '../src/notificators/aws';
import { deliver, type Delivery, DeliveryException, sendMail } from '../src/notificators/index';
import type { MailMessage } from '../src/mail/index';
import type { Notificator } from '../src/notifications';
import { ServerClient } from '../src/server-client';
import type { Storage } from '../src/storage/index';
import { stubServer } from './support';

interface Call {
  url: string;
  headers: Headers;
  body: string;
}

const realFetch = globalThis.fetch;
let calls: Call[];
let answer: (call: Call) => Response;
let mails: MailMessage[];
let saved: User | null;
let statements: number;

beforeEach(() => {
  [calls, mails, saved, statements] = [[], [], null, 0];
  answer = () => Response.json({});
  globalThis.fetch = (async (url: string, init: RequestInit) => {
    const call = { url, headers: new Headers(init.headers), body: String(init.body) };
    calls.push(call);
    return answer(call);
  }) as typeof fetch;
});
afterEach(() => {
  globalThis.fetch = realFetch;
});

const MESSAGE = { subject: 'Car: alarm!', digest: 'Car alarm: "SOS" & <more>', body: '<p>SOS</p>', priority: false };

function delivery(notificator: Notificator, environment: Record<string, string>, more: Partial<Delivery> = {}): Delivery {
  const user = more.user ?? create(User, { id: 7, tenantId: 1, email: 'anna@example.com', phone: '+91 98' });
  const storage = {
    execute: async () => {
      statements += 1;
      return [];
    },
    getById: async () => structuredClone(user),
    updateObject: async (_: unknown, value: User) => {
      saved = value;
    },
  } as unknown as Storage;
  return {
    notificator, user, message: MESSAGE, event: create(Event, { id: 42, type: 'alarm', deviceId: 5 }), position: null,
    config: new Config(environment), server: new ServerClient(null, null),
    mailer: { enabled: true, send: async (mail) => void mails.push(mail) },
    inTenant: (work) => work(storage), ...more,
  };
}

const withAttributes = (attributes: Record<string, unknown>) => create(User, { id: 7, tenantId: 1, attributes });
const failure = (promise: Promise<unknown>) => promise.then(() => null, (error: DeliveryException) => error);
const json = (call: Call | undefined) => JSON.parse(call!.body) as unknown;

test('mail', async () => {
  await deliver(delivery('mail', {}));
  expect(mails).toEqual([{
    to: 'anna@example.com', subject: 'Car: alarm!', html: '<p>SOS</p>', text: MESSAGE.digest, attachments: undefined,
  }]);
  expect(statements).toBe(1);
  const systemOnly = delivery('mail', { MAIL_SMTP_SYSTEM_ONLY: 'true' });
  expect(await failure(deliver(systemOnly))).toMatchObject({ message: 'No SMTP configuration found', temporary: false });
  await sendMail(systemOnly, { system: true });
  expect(mails).toHaveLength(2);
});

describe('sms', () => {
  const send = async (template: string, more: Record<string, string> = {}) => {
    await deliver(delivery('sms', { SMS_HTTP_URL: 'https://sms.example/send', SMS_HTTP_TEMPLATE: template, ...more }));
    return calls.at(-1)!;
  };

  test('over HTTP, as a form, JSON or XML', async () => {
    const form = await send('to={phone}&text={message}&from={phone}', { SMS_HTTP_USER: 'me', SMS_HTTP_PASSWORD: 'secret' });
    expect(form.body).toBe('to=%2B91+98&text=Car+alarm%3A+%22SOS%22+%26+%3Cmore%3E&from=%2B91+98');
    expect(form.headers.get('Content-Type')).toBe('application/x-www-form-urlencoded;charset=UTF-8');
    expect(form.headers.get('Authorization')).toBe(`Basic ${btoa('me:secret')}`);
    const body = await send(' {"to": "{phone}", "text": "{message}"}', { SMS_HTTP_AUTHORIZATION: 'k', SMS_HTTP_AUTHORIZATION_HEADER: 'X-Key' });
    expect(json(body)).toEqual({ to: '+91 98', text: MESSAGE.digest });
    expect(body.headers.get('X-Key')).toBe('k');
    expect((await send('<sms>{message}</sms>')).body).toBe('<sms>Car alarm: &quot;SOS&quot; &amp; &lt;more&gt;</sms>');
    expect(statements).toBe(3);
  });

  test('a refusal carries the text of the service', async () => {
    answer = () => new Response('no credit', { status: 402 });
    expect(await failure(send('x'))).toMatchObject({ message: 'no credit', temporary: false });
    answer = () => new Response('', { status: 503 });
    expect(await failure(send('x'))).toMatchObject({ message: 'HTTP 503', temporary: true });
    answer = () => {
      throw new TypeError('https://sms.example/send?key=secret');
    };
    expect(await failure(send('x'))).toMatchObject({ message: 'Could not connect to sms.example', temporary: true });
  });

  test('over AWS SNS', async () => {
    await deliver(delivery('sms', { SMS_AWS_REGION: 'eu-west-1', SMS_AWS_ACCESS: 'AK', SMS_AWS_SECRET: 'SK' }));
    expect(calls[0]!.url).toBe('https://sns.eu-west-1.amazonaws.com/');
    expect(Object.fromEntries(new URLSearchParams(calls[0]!.body))).toMatchObject({
      Action: 'Publish', PhoneNumber: '+91 98', Message: MESSAGE.digest,
      'MessageAttributes.entry.2.Name': 'AWS.SNS.SMS.SMSType', 'MessageAttributes.entry.2.Value.StringValue': 'Transactional',
    });
    expect(calls[0]!.headers.get('Authorization')).toStartWith('AWS4-HMAC-SHA256 Credential=AK/');
  });

  test('nothing without a phone, an error without a service', async () => {
    await deliver(delivery('sms', {}, { user: withAttributes({}) }));
    expect(await failure(deliver(delivery('sms', {})))).toMatchObject({ temporary: false });
    expect(calls).toHaveLength(0);
  });
});

test('AWS signatures match the examples of AWS', () => {
  const example = {
    url: 'https://example.amazonaws.com/', region: 'us-east-1', service: 'service', accessKey: 'AKIDEXAMPLE',
    secretKey: 'wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY', date: new Date('2015-08-30T12:36:00Z'),
  };
  expect(signAws({ ...example, headers: {}, body: '' }).Authorization)
    .toEndWith('SignedHeaders=host;x-amz-date, Signature=5da7c1a2acd57cee7505fc6676e4e544621c30862966e37dddb68e92efbe5d6b');
  expect(signAws({ ...example, headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: 'Param1=value1' }).Authorization)
    .toEndWith('Signature=ff11897932ad3f4e8b18135d722051e5ac45fc38421b1da7b9d196a0fe09473a');
});

describe('firebase', () => {
  const { privateKey, publicKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
  let project = 0;
  /** Another account each time, since access tokens are kept. */
  const environment = () => {
    project += 1;
    return {
      NOTIFICATOR_FIREBASE_SERVICE_ACCOUNT: JSON.stringify({
        project_id: `p${project}`, client_email: `sender@p${project}.example`, token_uri: 'https://oauth2.googleapis.com/token',
        private_key: privateKey.export({ type: 'pkcs8', format: 'pem' }),
      }),
    };
  };
  const answers = (results: Record<string, [number, object]>) => (call: Call) => {
    if (call.url.includes('oauth2')) return Response.json({ access_token: 'AT', expires_in: 3600 });
    const { message } = JSON.parse(call.body) as { message: { token?: string; fid?: string } };
    const [status, body] = results[message.token ?? message.fid!] ?? [200, {}];
    return Response.json(body, { status });
  };
  const error = (code: string) => ({ error: { status: 'X', details: [{ errorCode: code }] } });

  test('signs in with the service account and writes to each app', async () => {
    answer = answers({});
    const user = withAttributes({ notificationTokens: 'one,abcdefghijklmnopqrstuv' });
    await deliver(delivery('firebase', environment(), { user, message: { ...MESSAGE, priority: true } }));
    const assertion = new URLSearchParams(calls[0]!.body).get('assertion')!;
    const [header, claims, signature] = assertion.split('.');
    expect(verify('RSA-SHA256', Buffer.from(`${header}.${claims}`), publicKey, Buffer.from(signature!, 'base64url'))).toBe(true);
    expect(JSON.parse(atob(claims!))).toMatchObject({
      iss: 'sender@p1.example', scope: 'https://www.googleapis.com/auth/firebase.messaging', aud: 'https://oauth2.googleapis.com/token',
    });
    expect(calls[1]!.url).toBe('https://fcm.googleapis.com/v1/projects/p1/messages:send');
    expect(calls[1]!.headers.get('Authorization')).toBe('Bearer AT');
    const common = {
      notification: { title: MESSAGE.subject, body: MESSAGE.digest }, data: { eventId: '42' },
      android: { priority: 'high', notification: { sound: 'default' } },
      apns: { headers: { 'apns-priority': '10' }, payload: { aps: { sound: 'default' } } },
    };
    expect(calls.slice(1).map(json)).toEqual([
      { message: { token: 'one', ...common } }, { message: { fid: 'abcdefghijklmnopqrstuv', ...common } },
    ]);
  });

  test('data mode sends the event and the position', async () => {
    answer = answers({});
    await deliver(delivery('firebase', { ...environment(), NOTIFICATOR_FIREBASE_MODE: 'data' }, {
      user: withAttributes({ notificationTokens: 'one' }), position: create(Position, { id: 9, latitude: 5 }),
    }));
    const { message } = json(calls[1]) as { message: { notification?: object; data: Record<string, string> } };
    expect(message.notification).toBeUndefined();
    expect(JSON.parse(message.data.event!)).toMatchObject({ id: 42, type: 'alarm' });
    expect(message.data.position).toContain('"latitude":5.0');
  });

  test('forgets apps that are gone, and tries again only when nobody was reached', async () => {
    answer = answers({ gone: [404, error('UNREGISTERED')], busy: [503, error('UNAVAILABLE')] });
    const send = (tokens: string) => failure(deliver(delivery('firebase', environment(), {
      user: withAttributes({ notificationTokens: tokens }),
    })));
    expect(await send('gone busy,ok')).toBeNull();
    expect(saved!.attributes).toEqual({ notificationTokens: 'busy,ok' });
    expect(await send('gone')).toBeNull();
    expect(saved!.attributes).toEqual({});
    expect(await send('gone,busy')).toMatchObject({ message: 'Firebase: UNAVAILABLE', temporary: true });
  });

  test('a broken service account is no reason to try again, and does not show', async () => {
    for (const text of ['', '{"private_key":"secret"', '{"project_id":"p","client_email":"broken@p","private_key":"secret"}']) {
      const error = await failure(deliver(delivery('firebase', { NOTIFICATOR_FIREBASE_SERVICE_ACCOUNT: text }, {
        user: withAttributes({ notificationTokens: 'one' }),
      })));
      expect(error).toMatchObject({ message: 'Missing Firebase configuration', temporary: false });
    }
  });
});

test('push service of Traccar', async () => {
  answer = () => Response.json({ responses: [
    { success: false, error: { code: 'messaging/registration-token-not-registered', message: 'x' } }, { success: true },
  ] });
  await deliver(delivery('traccar', { NOTIFICATOR_TRACCAR_KEY: 'K' }, { user: withAttributes({ notificationTokens: 'a,b' }) }));
  expect(calls[0]!.url).toBe('https://www.traccar.org/push/');
  expect(calls[0]!.headers.get('Authorization')).toBe('key=K');
  expect(json(calls[0])).toEqual({
    type: 'manager', registration_ids: ['a', 'b'], priority: false,
    notification: { title: MESSAGE.subject, body: MESSAGE.digest, sound: 'default' },
  });
  expect(saved!.attributes).toEqual({ notificationTokens: 'b' });
});

test('telegram, with the settings of the user first', async () => {
  const position = create(Position, { latitude: 1, longitude: 2, accuracy: 3, course: 4.2 });
  const environment = { NOTIFICATOR_TELEGRAM_KEY: 'BOT', NOTIFICATOR_TELEGRAM_CHAT_ID: 'all' };
  await deliver(delivery('telegram', environment, { position }));
  await deliver(delivery('telegram', environment, {
    position, user: withAttributes({ telegramChatId: 55, 'notificator.telegram.sendLocation': true }),
  }));
  expect(calls.map(({ url }) => url.replace('https://api.telegram.org/botBOT/', ''))).toEqual(['sendMessage', 'sendMessage', 'sendLocation']);
  expect(calls.map(json)).toEqual([
    { chat_id: 'all', text: MESSAGE.digest }, { chat_id: '55', text: MESSAGE.digest },
    { chat_id: '55', latitude: 1, longitude: 2, horizontal_accuracy: 3, bearing: 5 },
  ]);
  answer = () => Response.json({ description: 'Unauthorized' }, { status: 401 });
  expect(await failure(deliver(delivery('telegram', environment)))).toMatchObject({ temporary: false });
});

test('telegram through a proxy', async () => {
  globalThis.fetch = realFetch;
  const proxy = stubServer(() => Response.json({ ok: true }));
  try {
    await deliver(delivery('telegram', {
      NOTIFICATOR_TELEGRAM_KEY: 'BOT', NOTIFICATOR_TELEGRAM_CHAT_ID: 'all', NOTIFICATOR_TELEGRAM_BASE_URL: 'http://telegram.example/bot',
      NOTIFICATOR_TELEGRAM_PROXY_URL: proxy.url.replace('//', '//user:pass@'),
    }));
    expect(proxy.calls).toHaveLength(1);
    expect(proxy.calls[0]!.headers.get('Proxy-Authorization')).toBe(`Basic ${btoa('user:pass')}`);
  } finally {
    proxy.stop();
  }
});

test('whatsapp and pushover', async () => {
  await deliver(delivery('whatsapp', {
    NOTIFICATOR_WHATSAPP_TOKEN: 'T', NOTIFICATOR_WHATSAPP_PHONE_NUMBER_ID: '99', NOTIFICATOR_WHATSAPP_TEMPLATE_NAME: 'fleet',
  }));
  expect(calls[0]!.url).toBe('https://graph.facebook.com/v22.0/99/messages');
  expect(json(calls[0])).toEqual({
    messaging_product: 'whatsapp', to: '+91 98', type: 'template', template: {
      name: 'fleet', language: { code: 'en_US' }, components: [{ type: 'body', parameters: [{ type: 'text', text: MESSAGE.digest }] }],
    },
  });
  await deliver(delivery('pushover', { NOTIFICATOR_PUSHOVER_TOKEN: 'T', NOTIFICATOR_PUSHOVER_USER: 'U' }, {
    user: withAttributes({ pushoverDeviceNames: 'phone , tablet' }),
  }));
  expect(json(calls[1])).toEqual({ token: 'T', user: 'U', device: 'phone,tablet', title: MESSAGE.subject, message: MESSAGE.digest });
  expect(await failure(deliver(delivery('whatsapp', {})))).toMatchObject({ message: 'Missing WhatsApp configuration' });
  expect(await failure(deliver(delivery('command', {})))).toMatchObject({ message: 'Saved command not provided' });
});
