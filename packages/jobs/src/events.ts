import { REPORT_MAIL_EVENT, type ReportMailEvent } from '@fleet/api/jobs';
import { eventType, staticSchema } from 'inngest';

// Types and not interfaces, because Inngest wants data with string keys.

/** An event of a device that some users want to hear about. The Rust server sends it through `fleet_outbox`. */
export type NotificationRequested = {
  tenantId: number;
  eventId: number;
  /** As in the API. */
  event: Record<string, unknown>;
  position: Record<string, unknown> | null;
  notificationId: number;
  userIds: number[];
  notificators: string[];
};

/** A saved report whose calendar event has ended. */
export type ReportDue = {
  tenantId: number;
  reportId: number;
  from: string;
  to: string;
};

/** Time to look for inactive devices in a tenant. */
export type InactivityCheck = {
  tenantId: number;
  time: string;
};

/** An account or a device that has expired, or soon will. */
export type Expiration = {
  tenantId: number;
  kind: 'user' | 'device';
  id: number;
  reminder: boolean;
};

export const notificationRequested = eventType('fleet/notification.requested', { schema: staticSchema<NotificationRequested>() });
export const reportMailRequested = eventType(REPORT_MAIL_EVENT, { schema: staticSchema<ReportMailEvent>() });
export const reportDue = eventType('fleet/report.due', { schema: staticSchema<ReportDue>() });
export const inactivityCheck = eventType('fleet/inactivity.check', { schema: staticSchema<InactivityCheck>() });
export const expirationReached = eventType('fleet/expiration.reached', { schema: staticSchema<Expiration>() });
