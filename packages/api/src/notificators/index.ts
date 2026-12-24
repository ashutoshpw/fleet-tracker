import { create, Event } from '../model/index';
import type { NotificationSender } from '../notifications';
import { type Delivery, DeliveryException } from './delivery';
import { sendFirebase } from './firebase';
import { sendMail } from './mail';
import { sendPushover, sendTelegram, sendWhatsapp } from './messengers';
import { sendSms } from './sms';
import { sendTraccar } from './traccar';

export * from './counts';
export * from './delivery';
export { sendMail, type MailDelivery } from './mail';

/** Shows an event in the open browsers of the user. Without a Fleet server no browser is connected. */
async function sendWeb({ server, user, event, message }: Delivery): Promise<void> {
  if (!server.configured) return;
  const copy = event ?? create(Event, { type: 'test', eventTime: new Date() });
  await server.pushEvent([user.id], { ...copy, attributes: { ...copy.attributes, message: message.digest } });
}

/** Delivers a message over any channel. Rejects with a DeliveryException when that did not work. */
export async function deliver(delivery: Delivery): Promise<void> {
  switch (delivery.notificator) {
    case 'mail': return sendMail(delivery);
    case 'web': return sendWeb(delivery);
    case 'sms': return sendSms(delivery);
    case 'firebase': return sendFirebase(delivery);
    case 'traccar': return sendTraccar(delivery);
    case 'telegram': return sendTelegram(delivery);
    case 'whatsapp': return sendWhatsapp(delivery);
    case 'pushover': return sendPushover(delivery);
    // A saved command belongs to a notification, which the test button and announcements do not have.
    case 'command': throw new DeliveryException('Saved command not provided', false);
  }
}

/** For the endpoints that test a channel or send an announcement. */
export const sendNotification: NotificationSender = ({ test, storage, ...request }) => deliver({
  ...request,
  event: test ? create(Event, { type: 'test', eventTime: new Date() }) : null,
  position: null,
  inTenant: (work) => work(storage),
});
