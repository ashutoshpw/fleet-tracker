// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { Keys } from '../config/index';
import type { MailAttachment } from '../mail/index';
import { countSent } from './counts';
import { type Delivery, DeliveryException } from './delivery';

export type MailDelivery = Pick<Delivery, 'user' | 'message' | 'config' | 'mailer' | 'inTenant'>;

/**
 * Mails a message. `mail.smtp.systemOnly` leaves only system messages, such as expirations. Mail
 * servers in the attributes of a user are not used: all mail goes through zsend.
 */
export async function sendMail(
  delivery: MailDelivery, { system = false, attachments }: { system?: boolean; attachments?: MailAttachment[] } = {},
): Promise<void> {
  const { user, message, config, mailer } = delivery;
  if (!system && config.boolean(Keys.MAIL_SMTP_SYSTEM_ONLY)) {
    throw new DeliveryException('No SMTP configuration found', false, 'jakarta.mail.MessagingException');
  }
  if (!user.email) return;
  if (mailer.enabled) await countSent(delivery, 'mailSent');
  await mailer.send({
    to: user.email, subject: message.subject, html: message.body, text: message.digest, attachments,
  });
}
