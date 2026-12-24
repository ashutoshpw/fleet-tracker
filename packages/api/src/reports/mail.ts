import { sql } from 'drizzle-orm';
import type { Storage } from '../storage/index';
import type { WorkbookRequest } from './report';

/** The job in packages/jobs that answers it creates the workbook and mails it to the user. */
export const REPORT_MAIL_EVENT = 'fleet/report.mail.requested';

/** Dates are ISO 8601 text here. */
export type ReportMailEvent = Omit<WorkbookRequest, 'from' | 'to'> & {
  tenantId: number;
  from: string | null;
  to: string | null;
};

/** Leaves the event in the outbox, from where it goes to Inngest once the request is committed. */
export async function requestReportMail(storage: Storage, tenantId: number, request: WorkbookRequest): Promise<void> {
  const event: ReportMailEvent = {
    ...request, tenantId, from: request.from?.toISOString() ?? null, to: request.to?.toISOString() ?? null,
  };
  await storage.execute(
    sql`INSERT INTO fleet_outbox (name, payload) VALUES (${REPORT_MAIL_EVENT}, ${JSON.stringify(event)}::jsonb)`);
}
