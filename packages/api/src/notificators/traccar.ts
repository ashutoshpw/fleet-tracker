// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { Keys } from '../config/index';
import { type Delivery, DeliveryException, notConfigured } from './delivery';
import { postJson } from './http';
import { pushTokens, removePushTokens } from './tokens';

const URL = 'https://www.traccar.org/push/';
const GONE = ['messaging/invalid-argument', 'messaging/registration-token-not-registered'];

interface PushAnswer {
  responses?: { success: boolean; error?: { code?: string; message?: string } }[];
}

/** The push service of traccar.org, for its own apps. */
export async function sendTraccar(delivery: Delivery): Promise<void> {
  const { config, user, message } = delivery;
  const tokens = pushTokens(user);
  if (tokens.length === 0) return;
  const key = config.string(Keys.NOTIFICATOR_TRACCAR_KEY);
  if (!key) throw notConfigured('Traccar push');

  const { text } = await postJson(config, URL, {
    type: 'manager',
    registration_ids: tokens,
    notification: { title: message.subject, body: message.digest, sound: 'default' },
    priority: message.priority,
  }, { headers: { Authorization: `key=${key}` } });

  let answer: PushAnswer;
  try {
    answer = JSON.parse(text) as PushAnswer;
  } catch {
    throw new DeliveryException('The push service gave no valid answer', false);
  }
  const responses = answer.responses ?? [];
  await removePushTokens(delivery, tokens.filter((_, index) => {
    const response = responses[index];
    return response?.success === false && GONE.includes(response.error?.code ?? '');
  }));
}
