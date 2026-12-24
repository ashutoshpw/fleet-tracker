import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { Inngest } from 'inngest';
import { serve } from 'inngest/edge';
import { notificationRequested, reportMailRequested } from '../src/events';
import { createFunctions, inngest } from '../src/index';
import { HOUR, MINUTE, windowOf } from '../src/schedule';
import { startJobs, type TestJobs } from './support';

/** Path of the Inngest CLI. Without it this file is skipped, see README.md. */
const CLI = process.env.INNGEST_CLI;
const PORT = 18_288;
const url = `http://127.0.0.1:${PORT}`;

async function until<T>(what: string, find: () => Promise<T | null | undefined | false> | T | null | undefined | false): Promise<T> {
  for (let attempt = 0; attempt < 150; attempt += 1) {
    const found = await find();
    if (found) return found;
    await Bun.sleep(200);
  }
  throw new Error(`Waited too long for ${what}`);
}

const icalTime = (date: Date) => date.toISOString().replace(/[-:]|\.\d+/g, '');

describe.skipIf(!CLI)('Inngest dev server', () => {
  let jobs: TestJobs;
  let app: ReturnType<typeof Bun.serve>;
  let cli: ReturnType<typeof Bun.spawn>;
  const client = new Inngest({ id: 'test', isDev: true, baseUrl: url, eventKey: 'test' });
  const ids = { ann: 0, ben: 0, device: 0, event: 0, notification: 0 };

  async function graphql<T>(query: string, variables: object = {}): Promise<T> {
    const response = await fetch(`${url}/v0/gql`, {
      method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ query, variables }),
    });
    const { data, errors } = await response.json() as { data: T; errors?: unknown };
    if (errors) throw new Error(JSON.stringify(errors));
    return data;
  }

  const invoke = (id: string) => graphql(
    'mutation ($slug: String!) { invokeFunction(data: {}, functionSlug: $slug) }', { slug: `fleet-${id}` });

  /** Waits for the next mail to an address. */
  const mailTo = (address: string) => until(`mail to ${address}`, () => {
    const index = jobs.mailer.sent.findIndex(({ to }) => to === address);
    return index >= 0 && jobs.mailer.sent.splice(index, 1)[0];
  });

  beforeAll(async () => {
    jobs = await startJobs({ NOTIFICATION_EXPIRATION_USER: 'true', FLEET_HISTORY_DAYS: '30' });
    const user = (name: string, more: object = {}) =>
      jobs.insert('tc_users', { tenantid: 1, name, email: `${name}@example.com`, attributes: {}, ...more });
    const quarter = windowOf(Date.now(), 15 * MINUTE).until.getTime();
    ids.ann = await user('ann');
    ids.ben = await user('ben');
    await user('expired', { expirationtime: new Date(windowOf(Date.now(), HOUR).until.getTime() - MINUTE) });
    ids.device = await jobs.insert('tc_devices', {
      tenantid: 1, name: 'Van', uniqueid: 'van-1', lastupdate: new Date(quarter - 2 * HOUR - 5 * MINUTE),
      attributes: { deviceInactivityStart: 2 * HOUR },
    });
    ids.notification = await jobs.insert('tc_notifications', {
      tenantid: 1, type: 'deviceInactive', always: true, notificators: 'mail', attributes: {},
    });
    ids.event = await jobs.insert('tc_events', {
      tenantid: 1, type: 'deviceOnline', eventtime: new Date(), deviceid: ids.device, attributes: {},
    });
    await jobs.insert('tc_user_device', { userid: ids.ann, deviceid: ids.device });
    await jobs.insert('tc_user_notification', { userid: ids.ann, notificationid: ids.notification });
    const calendar = await jobs.insert('tc_calendars', {
      tenantid: 1, name: 'Once', data: Buffer.from([
        'BEGIN:VCALENDAR', 'BEGIN:VEVENT', `DTSTART:${icalTime(new Date(quarter - 24 * HOUR))}`,
        `DTEND:${icalTime(new Date(quarter - 5 * MINUTE))}`, 'END:VEVENT', 'END:VCALENDAR',
      ].join('\n')),
    });
    const report = await jobs.insert('tc_reports', { tenantid: 1, type: 'trips', description: 'Once', calendarid: calendar });
    await jobs.insert('tc_user_report', { userid: ids.ben, reportid: report });
    await jobs.pool.query("INSERT INTO fleet_request_counts (tenantid, userid, day, requests) VALUES (1, 1, current_date - 2, 9)");

    inngest.setEnvVars({ ...process.env, INNGEST_DEV: url });
    app = Bun.serve({
      port: 0, hostname: '127.0.0.1', idleTimeout: 60, fetch: serve({ client: inngest, functions: createFunctions(() => jobs.services) }),
    });
    cli = Bun.spawn([
      CLI!, 'dev', '--no-discovery', '--port', String(PORT), '--host', '127.0.0.1', '--retry-interval', '1',
      '--connect-gateway-port', '18289', '--connect-gateway-grpc-port', '18290', '--connect-executor-grpc-port', '18291',
      '-u', `http://127.0.0.1:${app.port}/api/inngest`,
    ], { stdout: process.env.DEBUG_TESTS ? 'inherit' : 'ignore', stderr: process.env.DEBUG_TESTS ? 'inherit' : 'ignore' });
    await until('the functions', async () => {
      const list = await graphql<{ functions: { slug: string }[] }>('{ functions { slug } }').catch(() => null);
      return list?.functions.length === createFunctions(() => jobs.services).length;
    });
  }, 60_000);

  afterAll(async () => {
    cli.kill();
    await cli.exited;
    await app.stop(true);
    await jobs.stop();
  });

  test('delivers a notification once, and repeats only the step that failed', async () => {
    jobs.mailer.failures.set('ben@example.com', 503);
    const event = notificationRequested.create({
      tenantId: 1, eventId: ids.event, event: {}, position: null, notificationId: ids.notification,
      userIds: [ids.ann, ids.ben], notificators: ['mail'],
    });
    await client.send(event);
    // The same event under another id, as after an unclear answer.
    await client.send(event);
    expect((await mailTo('ann@example.com')).subject).toBe('Van: online');
    await until('a failure', () => jobs.warnings.length > 0);
    jobs.mailer.failures.clear();
    expect((await mailTo('ben@example.com')).subject).toBe('Van: online');
    await Bun.sleep(2000);
    expect(jobs.mailer.take()).toEqual([]);
  }, 60_000);

  test('mails a report', async () => {
    await client.send(reportMailRequested.create({
      tenantId: 1, type: 'devices', userId: ids.ann, deviceIds: [], groupIds: [], types: [], alarms: [], daily: false, from: null, to: null,
    }));
    expect((await mailTo('ann@example.com')).attachments?.[0]?.filename).toBe('report.xlsx');
  }, 60_000);

  test('goes from a schedule to the messages', async () => {
    await invoke('find-scheduled-reports');
    expect((await mailTo('ben@example.com')).text).toContain('/reports/trips?from=');
    await invoke('find-inactive-devices');
    expect((await mailTo('ann@example.com')).subject).toContain('Van');
    await invoke('find-expirations');
    expect((await mailTo('expired@example.com')).subject).toBe('Account expiration');
  }, 60_000);

  test('looks after the database', async () => {
    await invoke('collect-statistics');
    await invoke('maintain-history');
    await invoke('delete-temporary-users');
    await invoke('delete-expired');
    const [row] = await until('statistics', async () => {
      const { rows } = await jobs.pool.query('SELECT requests, activeusers FROM tc_statistics');
      return rows.length > 0 && rows;
    });
    expect(row).toEqual({ requests: 9, activeusers: 1 });
    await until('the end of all runs', async () => {
      const { runs } = await graphql<{ runs: { edges: { node: { status: string } }[] } }>(`{ runs(
        orderBy: [{ field: QUEUED_AT, direction: DESC }], filter: { from: "2020-01-01T00:00:00Z" }) { edges { node { status } } } }`);
      return runs.edges.length >= 10 && runs.edges.every(({ node }) => node.status === 'COMPLETED');
    });
  }, 60_000);
});
