// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { Keys } from '../config/index';
import { getBoolean, getString } from '../json/attributes';
import type { Position } from '../model/index';
import { type Delivery, notConfigured } from './delivery';
import { postJson } from './http';

const locationMessage = (chatId: string, position: Position) => ({
  chat_id: chatId,
  latitude: position.latitude,
  longitude: position.longitude,
  horizontal_accuracy: position.accuracy,
  bearing: Math.ceil(position.course),
});

export async function sendTelegram({ config, user, message, position }: Delivery): Promise<void> {
  const key = config.string(Keys.NOTIFICATOR_TELEGRAM_KEY);
  const chatId = getString(user.attributes, 'telegramChatId') ?? config.string(Keys.NOTIFICATOR_TELEGRAM_CHAT_ID);
  if (!key || !chatId) throw notConfigured('Telegram');
  const url = `${config.string(Keys.NOTIFICATOR_TELEGRAM_BASE_URL) ?? 'https://api.telegram.org/bot'}${key}`;
  const options = { proxy: config.string(Keys.NOTIFICATOR_TELEGRAM_PROXY_URL) };

  await postJson(config, `${url}/sendMessage`, { chat_id: chatId, text: message.digest }, options);

  const setting = Keys.NOTIFICATOR_TELEGRAM_SEND_LOCATION;
  const withLocation = setting.key in user.attributes ? getBoolean(user.attributes, setting.key) : config.boolean(setting);
  if (withLocation && position) {
    // The text has arrived, and another try would send it again.
    await postJson(config, `${url}/sendLocation`, locationMessage(chatId, position), options).catch(() => {});
  }
}

export async function sendWhatsapp({ config, user, message }: Delivery): Promise<void> {
  if (!user.phone?.trim()) return;
  const token = config.string(Keys.NOTIFICATOR_WHATSAPP_TOKEN);
  const phoneNumberId = config.string(Keys.NOTIFICATOR_WHATSAPP_PHONE_NUMBER_ID);
  const name = config.string(Keys.NOTIFICATOR_WHATSAPP_TEMPLATE_NAME);
  if (!token || !phoneNumberId || !name) throw notConfigured('WhatsApp');
  await postJson(config, `https://graph.facebook.com/v22.0/${phoneNumberId}/messages`, {
    messaging_product: 'whatsapp',
    to: user.phone,
    type: 'template',
    template: {
      name,
      language: { code: config.string(Keys.NOTIFICATOR_WHATSAPP_TEMPLATE_LANGUAGE) },
      components: [{ type: 'body', parameters: [{ type: 'text', text: message.digest }] }],
    },
  }, { headers: { Authorization: `Bearer ${token}` } });
}

export async function sendPushover({ config, user, message }: Delivery): Promise<void> {
  const token = config.string(Keys.NOTIFICATOR_PUSHOVER_TOKEN);
  const recipient = getString(user.attributes, 'pushoverUserKey') ?? config.string(Keys.NOTIFICATOR_PUSHOVER_USER);
  if (!token || !recipient) throw notConfigured('Pushover');
  await postJson(config, 'https://api.pushover.net/1/messages.json', {
    token,
    user: recipient,
    device: getString(user.attributes, 'pushoverDeviceNames')?.replace(/ *, */g, ',') ?? null,
    title: message.subject,
    message: message.digest,
  });
}
