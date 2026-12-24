import { Inngest } from 'inngest';

/**
 * Works with Inngest Cloud (INNGEST_EVENT_KEY, INNGEST_SIGNING_KEY), a server of one's own (also INNGEST_BASE_URL) and
 * the dev server (INNGEST_DEV). The SDK reads these variables itself.
 */
export const inngest = new Inngest({ id: 'fleet' });
