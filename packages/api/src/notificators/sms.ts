// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { type Config, Keys } from '../config/index';
import { signAws } from './aws';
import { countSent } from './counts';
import { type Delivery, notConfigured } from './delivery';
import { checkAnswer, post } from './http';

const encodeForm = (text: string) => new URLSearchParams([['', text]]).toString().slice(1);
const escapeJson = (text: string) => JSON.stringify(text).slice(1, -1);
const XML_ENTITIES: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&apos;' };
const escapeXml = (text: string) => text.replace(/[&<>"']/g, (char) => XML_ENTITIES[char]!);

/** The type of the template decides how phone and text are written into it. */
function templateType(template: string): { type: string; escape: (text: string) => string } {
  if (template.startsWith('<')) return { type: 'application/xml', escape: escapeXml };
  if (/^[{[]/.test(template)) return { type: 'application/json', escape: escapeJson };
  return { type: 'application/x-www-form-urlencoded', escape: encodeForm };
}

function authorization(config: Config): string | undefined {
  const value = config.string(Keys.SMS_HTTP_AUTHORIZATION);
  if (value) return value;
  const [user, password] = [config.string(Keys.SMS_HTTP_USER), config.string(Keys.SMS_HTTP_PASSWORD)];
  return user && password ? `Basic ${Buffer.from(`${user}:${password}`).toString('base64')}` : undefined;
}

async function sendHttp(config: Config, phone: string, text: string): Promise<void> {
  const template = config.string(Keys.SMS_HTTP_TEMPLATE)?.trim();
  if (!template) throw notConfigured('SMS');
  const { type, escape } = templateType(template);
  const value = authorization(config);
  checkAnswer(await post(config, config.string(Keys.SMS_HTTP_URL)!, {
    headers: {
      'Content-Type': `${type};charset=UTF-8`,
      ...(value ? { [config.string(Keys.SMS_HTTP_AUTHORIZATION_HEADER)]: value } : {}),
    },
    body: template.replaceAll('{phone}', () => escape(phone)).replaceAll('{message}', () => escape(text)),
  }));
}

async function sendSns(config: Config, region: string, phone: string, text: string): Promise<void> {
  const [accessKey, secretKey] = [config.string(Keys.SMS_AWS_ACCESS), config.string(Keys.SMS_AWS_SECRET)];
  if (!accessKey || !secretKey) throw notConfigured('SMS');
  const form = new URLSearchParams({ Action: 'Publish', Version: '2010-03-31', PhoneNumber: phone, Message: text });
  Object.entries({ 'AWS.SNS.SMS.SenderID': 'SNS', 'AWS.SNS.SMS.SMSType': 'Transactional' }).forEach(([name, value], index) => {
    const entry = `MessageAttributes.entry.${index + 1}`;
    form.append(`${entry}.Name`, name);
    form.append(`${entry}.Value.DataType`, 'String');
    form.append(`${entry}.Value.StringValue`, value);
  });
  const body = form.toString();
  const url = `https://sns.${region}.amazonaws.com/`;
  checkAnswer(await post(config, url, {
    body,
    headers: signAws({
      url, body, region, accessKey, secretKey, service: 'sns', date: new Date(),
      headers: { 'Content-Type': 'application/x-www-form-urlencoded; charset=utf-8' },
    }),
  }));
}

export async function sendSms(delivery: Delivery): Promise<void> {
  const { config, user, message } = delivery;
  if (user.phone === null) return;
  const region = config.string(Keys.SMS_AWS_REGION);
  if (!config.string(Keys.SMS_HTTP_URL) && !region) throw notConfigured('SMS');
  await countSent(delivery, 'smsSent');
  await (config.string(Keys.SMS_HTTP_URL)
    ? sendHttp(config, user.phone, message.digest) : sendSns(config, region!, user.phone, message.digest));
}
