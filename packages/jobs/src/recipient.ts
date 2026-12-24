import type { Server, User } from '@fleet/api/models';
import type { Services } from './services';
import type { Recipient } from './templates/formatter';

/** The reader of a message, with a token for the link that ends notifications. */
export async function recipientOf({ config, tokens }: Services, server: Server, user: User): Promise<Recipient> {
  return { server, user, webUrl: config.webUrl, token: await tokens.generate(user.id, null, 'notifications') };
}
