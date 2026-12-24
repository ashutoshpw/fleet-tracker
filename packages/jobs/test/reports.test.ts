import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { reportDue, reportMailRequested } from '../src/events';
import { findReports, mailReport, sendScheduledReport } from '../src/functions/reports';
import { databaseAvailable, startJobs, type TestJobs } from './support';

/** Every day in New York, from midnight to midnight. */
const DAILY = [
  'BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:-//Traccar//NONSGML Traccar//EN', 'BEGIN:VEVENT', 'UID:1',
  'DTSTART;TZID=America/New_York:20260101T000000', 'DTEND;TZID=America/New_York:20260102T000000', 'RRULE:FREQ=DAILY',
  'SUMMARY:Event', 'END:VEVENT', 'END:VCALENDAR',
].join('\r\n');

let jobs: TestJobs;
const ids = { ann: 0, ben: 0, device: 0, group: 0, report: 0 };

describe.skipIf(!databaseAvailable)('reports', () => {
  beforeAll(async () => {
    jobs = await startJobs();
    ids.ann = await jobs.insert('tc_users', { tenantid: 1, name: 'Ann', email: 'ann@example.com', attributes: {} });
    ids.ben = await jobs.insert('tc_users', { tenantid: 1, name: 'Ben', email: 'ben@example.com', attributes: {} });
    ids.device = await jobs.insert('tc_devices', { tenantid: 1, name: 'Van', uniqueid: 'van-1' });
    ids.group = await jobs.insert('tc_groups', { tenantid: 1, name: 'Vans' });
    const calendar = await jobs.insert('tc_calendars', { tenantid: 1, name: 'Daily', data: Buffer.from(DAILY) });
    const broken = await jobs.insert('tc_calendars', { tenantid: 1, name: 'Broken', data: Buffer.from('nothing') });
    await jobs.insert('tc_reports', { tenantid: 1, type: 'trips', description: 'Broken', calendarid: broken });
    ids.report = await jobs.insert('tc_reports', {
      tenantid: 1, type: 'summary', description: 'Daily', calendarid: calendar, attributes: { daily: true },
    });
    const { rows } = await jobs.pool.query<{ id: string }>(
      "INSERT INTO fleet_tenants (name, disabled) VALUES ('Closed', true) RETURNING id");
    const closed = await jobs.insert('tc_calendars', { tenantid: Number(rows[0]!.id), name: 'Daily', data: Buffer.from(DAILY) });
    await jobs.insert('tc_reports', { tenantid: Number(rows[0]!.id), type: 'trips', description: 'Closed', calendarid: closed });
    await jobs.insert('tc_user_device', { userid: ids.ann, deviceid: ids.device });
    await jobs.insert('tc_user_report', { userid: ids.ann, reportid: ids.report });
    await jobs.insert('tc_user_report', { userid: ids.ben, reportid: ids.report });
    await jobs.insert('tc_device_report', { deviceid: ids.device, reportid: ids.report });
    await jobs.insert('tc_group_report', { groupid: ids.group, reportid: ids.report });
  });

  afterAll(() => jobs.stop());

  test('are due once, in the quarter of an hour in which their calendar event ends', async () => {
    const from = '2026-07-01T04:00:00.000Z';
    const to = '2026-07-02T04:00:00.000Z';
    expect((await jobs.run(findReports, '2026-07-02T03:45:01Z')).sent).toEqual([]);
    const { sent, result } = await jobs.run(findReports, '2026-07-02T04:00:02Z');
    expect(result).toEqual({ reports: 1 });
    expect(sent).toMatchObject([
      { id: `report-${ids.report}-${from}-${to}`, name: 'fleet/report.due', data: { tenantId: 1, reportId: ids.report, from, to } },
    ]);
    expect((await jobs.run(findReports, '2026-07-02T04:15:00Z')).sent).toEqual([]);
    expect(jobs.warnings[0]?.message).toBe('Scheduled reports error');
  });

  test('go to their users as a link', async () => {
    const due = reportDue.create({
      tenantId: 1, reportId: ids.report, from: '2026-07-01T04:00:00.000Z', to: '2026-07-02T04:00:00.000Z',
    });
    expect((await jobs.run(sendScheduledReport, due)).result).toEqual({ sent: 2, failed: 0 });
    const mails = jobs.mailer.take();
    expect(mails.map(({ to }) => to)).toEqual(['ann@example.com', 'ben@example.com']);
    expect(mails[0]!.subject).toBe('Report');
    expect(mails[0]!.text).toBe(`Scheduled report is ready: https://fleet.example/reports/summary?deviceId=${ids.device
    }&groupId=${ids.group}&daily=true&from=2026-07-01T04%3A00%3A00Z&to=2026-07-02T04%3A00%3A00Z`);

    const { rows } = await jobs.pool.query('SELECT userid, attributes FROM tc_actions ORDER BY userid');
    expect(rows).toEqual([ids.ann, ids.ben].map((id) => ({
      userid: String(id),
      attributes: {
        scheduled: true, type: 'summary', from: '2026-07-01 04:00', to: '2026-07-02 04:00',
        devices: `[${ids.device}]`, groups: `[${ids.group}]`,
      },
    })));
  });

  test('that no longer exist are left out', async () => {
    const due = reportDue.create({ tenantId: 1, reportId: 999, from: '2026-07-01T04:00:00.000Z', to: '2026-07-02T04:00:00.000Z' });
    expect((await jobs.run(sendScheduledReport, due)).result).toEqual({ sent: 0, failed: 0 });
  });

  const wanted = {
    tenantId: 1, type: 'trips' as const, deviceIds: [], groupIds: [], types: [], alarms: [], daily: false,
    from: '2026-07-01T00:00:00.000Z', to: '2026-07-02T00:00:00.000Z',
  };

  test('asked for by mail arrive as a workbook', async () => {
    await jobs.run(mailReport, reportMailRequested.create({ ...wanted, userId: ids.ann, deviceIds: [ids.device] }));
    const [mail] = jobs.mailer.take();
    expect(mail).toMatchObject({ to: 'ann@example.com', subject: 'Report', html: 'The report is in the attachment.' });
    expect(mail!.attachments).toHaveLength(1);
    expect(mail!.attachments![0]!.filename).toBe('report.xlsx');
    expect(Buffer.from(mail!.attachments![0]!.content.subarray(0, 2)).toString()).toBe('PK');
  });

  test('that cannot be made are logged and not tried again', async () => {
    jobs.warnings.length = 0;
    const { attempts } = await jobs.run(mailReport, reportMailRequested.create({ ...wanted, userId: ids.ann, from: null }));
    expect(attempts).toEqual({ mail: 1 });
    expect(jobs.warnings.map(({ message, fields }) => [message, fields?.permanent])).toEqual([['Email report failed', true]]);
    expect(jobs.mailer.take()).toEqual([]);
  });
});
