// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { createSign } from 'node:crypto';
import { type Config, Keys } from '../config/index';
import { Event, Position, writeEntity } from '../model/index';
import { type Delivery, DeliveryException, notConfigured } from './delivery';
import { type HttpAnswer, isTemporary, post } from './http';
import { pushTokens, removePushTokens } from './tokens';

interface ServiceAccount {
  project_id: string;
  client_email: string;
  private_key: string;
  token_uri?: string;
}

const SCOPE = 'https://www.googleapis.com/auth/firebase.messaging';
/** Length of an installation id, which newer apps send in place of a token. */
const INSTALLATION_ID_LENGTH = 22;

function readServiceAccount(config: Config): ServiceAccount {
  try {
    const account = JSON.parse(config.string(Keys.NOTIFICATOR_FIREBASE_SERVICE_ACCOUNT) ?? '') as Partial<ServiceAccount>;
    if (account.project_id && account.client_email && account.private_key) return account as ServiceAccount;
  } catch {
    // Reported below, without the text that was not valid.
  }
  throw notConfigured('Firebase');
}

const accessTokens = new Map<string, { value: string; expires: number }>();

/** Trades a signed statement of the service account for an access token, and keeps it until it runs out. */
async function accessToken(config: Config, account: ServiceAccount): Promise<string> {
  const known = accessTokens.get(account.client_email);
  if (known && known.expires > Date.now()) return known.value;

  const audience = account.token_uri ?? 'https://oauth2.googleapis.com/token';
  const now = Math.floor(Date.now() / 1000);
  const encode = (value: object) => Buffer.from(JSON.stringify(value)).toString('base64url');
  const claims = `${encode({ alg: 'RS256', typ: 'JWT' })}.${encode({
    iss: account.client_email, scope: SCOPE, aud: audience, iat: now, exp: now + 3600,
  })}`;
  let signature: string;
  try {
    signature = createSign('RSA-SHA256').update(claims).sign(account.private_key, 'base64url');
  } catch {
    throw notConfigured('Firebase');
  }
  const { status, text } = await post(config, audience, {
    headers: { 'Content-Type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({
      grant_type: 'urn:ietf:params:oauth:grant-type:jwt-bearer', assertion: `${claims}.${signature}`,
    }).toString(),
  });
  if (status !== 200) {
    throw new DeliveryException(`Google refused the Firebase service account (HTTP ${status})`, isTemporary(status));
  }
  const answer = JSON.parse(text) as { access_token: string; expires_in: number };
  accessTokens.set(account.client_email, {
    value: answer.access_token, expires: Date.now() + (answer.expires_in - 300) * 1000,
  });
  return answer.access_token;
}

/** FCM's own error code, more exact than the HTTP status. */
function errorCode({ text }: HttpAnswer): string | undefined {
  try {
    const { error } = JSON.parse(text) as { error?: { status?: string; details?: { errorCode?: string }[] } };
    return error?.details?.find((detail) => detail.errorCode)?.errorCode ?? error?.status;
  } catch {
    return undefined;
  }
}

function createMessage({ message, event, position, config }: Delivery): object {
  const mode = config.string(Keys.NOTIFICATOR_FIREBASE_MODE);
  const data: Record<string, string> = {};
  if (event) {
    data.eventId = String(event.id);
    if (mode !== 'direct') {
      data.event = writeEntity(Event, event);
      if (position) data.position = writeEntity(Position, position);
    }
  }
  return {
    ...(mode === 'data' ? {} : { notification: { title: message.subject, body: message.digest } }),
    ...(event ? { data } : {}),
    android: { ...(message.priority ? { priority: 'high' } : {}), notification: { sound: 'default' } },
    apns: {
      ...(message.priority ? { headers: { 'apns-priority': '10' } } : {}),
      payload: { aps: { sound: 'default' } },
    },
  };
}

/** Firebase Cloud Messaging, one request for each app. */
export async function sendFirebase(delivery: Delivery): Promise<void> {
  const { config, user } = delivery;
  const tokens = pushTokens(user);
  if (tokens.length === 0) return;
  const account = readServiceAccount(config);
  const authorization = `Bearer ${await accessToken(config, account)}`;
  const message = createMessage(delivery);

  const answers = await Promise.all(tokens.map(async (token) => {
    const target = token.length === INSTALLATION_ID_LENGTH ? { fid: token } : { token };
    const answer = await post(config, `https://fcm.googleapis.com/v1/projects/${account.project_id}/messages:send`, {
      headers: { 'Content-Type': 'application/json', Authorization: authorization },
      body: JSON.stringify({ message: { ...target, ...message } }),
    }).catch((error: unknown) => error as DeliveryException);
    if (answer instanceof Error) return { token, error: answer };
    if (answer.status === 200) return { token, error: null };
    const code = errorCode(answer);
    return {
      token, gone: code === 'INVALID_ARGUMENT' || code === 'UNREGISTERED',
      error: new DeliveryException(`Firebase: ${code ?? `HTTP ${answer.status}`}`, isTemporary(answer.status)),
    };
  }));

  await removePushTokens(delivery, answers.flatMap(({ token, gone }) => (gone ? [token] : [])));
  // Another try would reach the apps that already have the message once more.
  const failures = answers.flatMap(({ error, gone }) => (error && !gone ? [error] : []));
  if (failures.length > 0 && !answers.some(({ error }) => error === null)) {
    throw failures.find(({ temporary }) => temporary) ?? failures[0]!;
  }
}
