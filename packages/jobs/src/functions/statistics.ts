// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in TypeScript; the numbers are kept for each tenant.
import { firstTenantId, type SentKind, takeSentCounts } from '@fleet/api/jobs';
import { withSystem } from '@fleet/db';
import { Storage } from '@fleet/api/storage';
import { sql } from 'drizzle-orm';
import { cron } from 'inngest';
import { inngest } from '../client';
import { DAY, windowOf } from '../schedule';
import type { Services } from '../services';

const COUNTERS = [
  'activeUsers', 'activeDevices', 'requests', 'messagesReceived', 'messagesStored', 'mailSent', 'smsSent',
  'geocoderRequests', 'geolocationRequests',
] as const;
type Counts = Record<(typeof COUNTERS)[number], number> & { protocols: Record<string, number> };

/** The answer of `GET /internal/statistics`. Tenant 0 stands for what belongs to nobody. */
type ServerCounts = { tenants?: (Partial<Counts> & { tenantId: number })[] };

const noCounts = (): Counts => ({
  ...(Object.fromEntries(COUNTERS.map((name) => [name, 0])) as Record<(typeof COUNTERS)[number], number>), protocols: {},
});

function add(target: Counts, counts: Partial<Counts>): void {
  for (const name of COUNTERS) target[name] += counts[name] ?? 0;
  for (const [protocol, count] of Object.entries(counts.protocols ?? {})) {
    target.protocols[protocol] = (target.protocols[protocol] ?? 0) + count;
  }
}

/** Collects the finished days into one row of `tc_statistics` for each tenant with any activity. */
async function storeStatistics({ db }: Services, time: string, server: ServerCounts): Promise<Counts> {
  const today = time.slice(0, 10);
  return withSystem(db, async (tx) => {
    const storage = new Storage(tx);
    const total = noCounts();
    // An earlier try got this far, but its answer was lost.
    const done = await storage.execute(sql`SELECT 1 FROM tc_statistics WHERE capturetime = ${time} LIMIT 1`);
    if (done.length > 0) return total;

    const known = new Set((await storage.execute<{ id: string }>(sql`SELECT id FROM fleet_tenants`)).map(({ id }) => Number(id)));
    const first = await firstTenantId(tx);
    const tenants = new Map<number, Counts>();
    const addTo = (tenantId: number, counts: Partial<Counts>) => {
      const id = known.has(tenantId) ? tenantId : first;
      const entry = tenants.get(id) ?? noCounts();
      add(entry, counts);
      tenants.set(id, entry);
      add(total, counts);
    };

    const requests = await storage.execute<{ tenantid: string; requests: string; users: string }>(sql`
      WITH finished AS (DELETE FROM fleet_request_counts WHERE day < ${today}::date RETURNING tenantid, userid, requests)
      SELECT tenantid, sum(requests) AS requests, count(DISTINCT userid) FILTER (WHERE userid <> 0) AS users
      FROM finished GROUP BY tenantid`);
    for (const row of requests) addTo(Number(row.tenantid), { requests: Number(row.requests), activeUsers: Number(row.users) });
    for (const { tenantId, kind, count } of await takeSentCounts(storage, today)) {
      addTo(tenantId, { [kind]: count } satisfies Partial<Record<SentKind, number>>);
    }
    // The server and the API see the same people, so those of the server only count where the API saw nobody.
    for (const { tenantId, ...counts } of server.tenants ?? []) {
      const { activeUsers = 0 } = tenants.get(tenantId) ?? {};
      addTo(tenantId, { ...counts, activeUsers: activeUsers > 0 ? 0 : counts.activeUsers });
    }

    for (const [tenantId, counts] of tenants) {
      if (COUNTERS.every((name) => counts[name] === 0)) continue;
      const protocols = Object.keys(counts.protocols).length > 0 ? JSON.stringify(counts.protocols) : null;
      await storage.execute(sql`INSERT INTO tc_statistics (tenantid, capturetime, ${
        sql.join(COUNTERS.map((name) => sql.identifier(name.toLowerCase())), sql`, `)}, protocols, attributes)
        VALUES (${tenantId}, ${time}, ${sql.join(COUNTERS.map((name) => sql`${counts[name]}`), sql`, `)}, ${protocols}::jsonb, '{}')`);
    }
    return total;
  });
}

/** Traccar reports its numbers to traccar.org by default. Fleet sends them only to an address that someone has set. */
async function upload(url: string, time: string, counts: Counts): Promise<void> {
  const form = new URLSearchParams({ version: 'fleet', captureTime: time });
  for (const name of COUNTERS) form.append(name, String(counts[name]));
  if (Object.keys(counts.protocols).length > 0) form.append('protocols', JSON.stringify(counts.protocols));
  const response = await fetch(url, { method: 'POST', body: form, signal: AbortSignal.timeout(15_000) });
  if (!response.ok) throw new Error(`Statistics server answered ${response.status}`);
}

export const collectStatistics = (services: () => Services) => inngest.createFunction({
  id: 'collect-statistics',
  name: 'Collect daily statistics',
  triggers: [cron('0 0 * * *')],
  concurrency: 1,
  retries: 5,
}, async ({ event, step }) => {
  const time = windowOf(event.ts, DAY).until.toISOString();
  // Asking resets the counters of the server, so the answer gets a step of its own.
  const counts = await step.run('ask-server', async (): Promise<ServerCounts> => {
    const { server } = services();
    return server.configured ? await server.statistics() as ServerCounts : {};
  }).catch((): ServerCounts => {
    services().logger.warn('Statistics without the numbers of the server, which did not answer');
    return {};
  });
  const total = await step.run('store', () => storeStatistics(services(), time, counts));
  const url = services().config.env('SERVER_STATISTICS');
  if (url) await step.run('upload', () => upload(url, time, total));
});
