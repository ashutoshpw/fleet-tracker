// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2020 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript.
import { AuditLog, createWorkbook, errorText, getBoolean, PermissionsService } from '@fleet/api/jobs';
import { Device, Group, type Model, Report, User } from '@fleet/api/models';
import { sendMail } from '@fleet/api/notificators';
import { ownersOf, type Storage } from '@fleet/api/storage';
import { sql } from 'drizzle-orm';
import { cron } from 'inngest';
import { type Period, Schedule } from '../calendar/schedule';
import { inngest } from '../client';
import { type ReportDue, reportDue, reportMailRequested } from '../events';
import { attempt } from '../failure';
import { recipientOf } from '../recipient';
import { chunk, MINUTE, type Window, windowOf } from '../schedule';
import { inSystem, inTenant, type Services, tenantServer } from '../services';
import { formatMessage } from '../templates/formatter';

const FAILURE = 'Email report failed';
const CHECK_PERIOD = 15 * MINUTE;

/** Creates the workbook that a user asked for by mail, and mails it. */
export const mailReport = (services: () => Services) => inngest.createFunction({
  id: 'mail-report',
  name: 'Mail a report',
  triggers: [reportMailRequested],
  concurrency: { key: 'string(event.data.tenantId)', limit: 2 },
  retries: 3,
}, async ({ event: { data }, step }) => {
  const { tenantId, from, to, ...request } = data;
  // One step, because a workbook can be larger than what Inngest keeps between steps.
  await step.run('mail', () => {
    const { config, logger, mailer, server } = services();
    return attempt(logger, FAILURE, { tenantId, userId: request.userId, type: request.type }, async () => {
      const report = await inTenant(services(), tenantId, async (storage) => {
        const permissions = new PermissionsService(storage);
        const user = await permissions.getUser(request.userId);
        const source = { storage, permissions, config, server, audit: new AuditLog(storage, null) };
        const content = user && await createWorkbook(source, { ...request, from: from ? new Date(from) : null, to: to ? new Date(to) : null });
        return content && { user, content };
      });
      if (!report) return;
      const text = 'The report is in the attachment.';
      await sendMail({
        user: report.user, message: { subject: 'Report', body: text, digest: text, priority: false }, config, mailer,
        inTenant: (work) => inTenant(services(), tenantId, work),
      }, { attachments: [{ filename: 'report.xlsx', content: report.content }] });
    });
  });
});

/** Calendar events that were running at the start of the window and are not at its end. */
function finishedPeriods(schedule: Schedule, { after, until }: Window): Period[] {
  const isSame = (a: Period, b: Period) => a.start.getTime() === b.start.getTime() && a.end.getTime() === b.end.getTime();
  const current = schedule.findPeriods(until);
  return schedule.findPeriods(after).filter((period) => !current.some((other) => isSame(period, other)));
}

/** Time to read the calendars of one tenant, in milliseconds. The others wait for them. */
const TENANT_TIME = 5000;

async function findDueReports(services: Services, window: Window): Promise<ReportDue[]> {
  const rows = await inSystem(services, (storage) => storage.execute<{ id: string; tenantid: string; data: Uint8Array }>(sql`
    SELECT r.id, r.tenantid, c.data FROM tc_reports r
    INNER JOIN tc_calendars c ON c.id = r.calendarid
    INNER JOIN fleet_tenants t ON t.id = r.tenantid
    WHERE NOT t.disabled ORDER BY r.id`));
  const spent = new Map<number, number>();
  return rows.flatMap((row) => {
    const report = { tenantId: Number(row.tenantid), reportId: Number(row.id) };
    const before = spent.get(report.tenantId) ?? 0;
    const started = performance.now();
    try {
      if (before > TENANT_TIME) throw new Error('The calendars of the tenant take too long');
      return finishedPeriods(new Schedule(row.data), window)
        .map(({ start, end }) => ({ ...report, from: start.toISOString(), to: end.toISOString() }));
    } catch (error) {
      // Traccar stops here and sends none of the reports that follow.
      services.logger.warn('Scheduled reports error', { ...report, error: errorText(error) });
      return [];
    } finally {
      spent.set(report.tenantId, before + performance.now() - started);
    }
  });
}

export const findReports = (services: () => Services) => inngest.createFunction({
  id: 'find-scheduled-reports',
  name: 'Find scheduled reports',
  triggers: [cron('*/15 * * * *')],
  retries: 3,
}, async ({ event, step }) => {
  const due = await step.run('find', () => findDueReports(services(), windowOf(event.ts, CHECK_PERIOD)));
  for (const [index, reports] of chunk(due).entries()) {
    await step.sendEvent(`send-${index}`, reports.map((report) =>
      reportDue.create(report, { id: `report-${report.reportId}-${report.from}-${report.to}` })));
  }
  return { reports: due.length };
});

interface ReportMail {
  type: string;
  deviceIds: number[];
  groupIds: number[];
  userIds: number[];
  /** Page of the web app that shows the report. */
  url: string;
}

/** Java ISO_OFFSET_DATE_TIME, which leaves out a fraction of zero. */
const isoDate = (text: string): string => text.replace(/\.000Z$/, 'Z');

async function readReport(storage: Storage, { reportId, from, to }: ReportDue): Promise<ReportMail | null> {
  const report = await storage.getById(Report, reportId);
  if (!report) return null;
  const linked = async (model: Model) => {
    const objects = await storage.getObjects(model, { columns: { include: ['id'] }, condition: ownersOf(model, Report, reportId) });
    return objects.map((object) => Number(object.id));
  };
  const [deviceIds, groupIds, userIds] = [await linked(Device), await linked(Group), await linked(User)];
  const query = [
    ...deviceIds.map((id) => `deviceId=${id}`),
    ...groupIds.map((id) => `groupId=${id}`),
    ...('daily' in report.attributes ? [`daily=${getBoolean(report.attributes, 'daily')}`] : []),
    `from=${encodeURIComponent(isoDate(from))}`,
    `to=${encodeURIComponent(isoDate(to))}`,
  ];
  return { type: report.type ?? 'null', deviceIds, groupIds, userIds, url: `/reports/${report.type}?${query.join('&')}` };
}

async function mailReportLink(services: Services, tenantId: number, userId: number, url: string): Promise<void> {
  const { config, mailer } = services;
  const { server, user } = await inTenant(services, tenantId, async (storage) =>
    ({ server: await tenantServer(storage), user: await storage.getById(User, userId) }));
  if (!user) return;
  const message = formatMessage(await recipientOf(services, server, user), 'scheduledReport', { reportUrl: url });
  await sendMail({ user, message, config, mailer, inTenant: (work) => inTenant(services, tenantId, work) });
}

/** Mails a link to a report to every user that the report belongs to. */
export const sendScheduledReport = (services: () => Services) => inngest.createFunction({
  id: 'send-scheduled-report',
  name: 'Send a scheduled report',
  triggers: [reportDue],
  retries: 5,
}, async ({ event: { data }, step }) => {
  const { tenantId, reportId } = data;
  const report = await step.run('log', () => inTenant(services(), tenantId, async (storage) => {
    const mail = await readReport(storage, data);
    const audit = new AuditLog(storage, null);
    for (const userId of mail?.userIds ?? []) {
      await audit.report(userId, true, mail!.type, new Date(data.from), new Date(data.to), mail!.deviceIds, mail!.groupIds);
    }
    return mail;
  }));
  if (!report) return { sent: 0, failed: 0 };
  const results = await Promise.allSettled(report.userIds.map((userId) => step.run(`mail-to-${userId}`, () =>
    attempt(services().logger, FAILURE, { tenantId, reportId, userId }, () => mailReportLink(services(), tenantId, userId, report.url)))));
  const failed = results.filter(({ status }) => status === 'rejected').length;
  return { sent: results.length - failed, failed };
});
