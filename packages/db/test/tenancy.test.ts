import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { eq, sql } from 'drizzle-orm';
import { Client } from 'pg';
import { closeDb, createDb, type Database, schema, withSystem, withTenant } from '../src/index';
import { createTestDatabase, type TestDatabase, testDatabaseAvailable } from '../src/testing';

const available = await testDatabaseAvailable();

/** Postgres error of a failed query; drizzle wraps it as the cause. */
async function failure(promise: Promise<unknown>): Promise<{ code?: string; message: string; detail?: string }> {
  try {
    await promise;
  } catch (error) {
    return ((error as Error).cause ?? error) as { code?: string; message: string };
  }
  throw new Error('Expected the query to fail');
}

describe.skipIf(!available)('tenant isolation', () => {
  let database: TestDatabase;
  let db: Database;
  let a = 0;
  let b = 0;

  beforeAll(async () => {
    database = await createTestDatabase('fleet_db_test');
    db = createDb(database.url);
    a = 1;
    b = await withSystem(db, async (tx) => {
      const [tenant] = await tx.insert(schema.tenants).values({ name: 'B' }).returning();
      return tenant!.id;
    });
  });

  afterAll(async () => {
    if (db) await closeDb(db);
    await database?.drop();
  });

  test('the test role is an ordinary one', async () => {
    const { rows } = await db.$client.query(
      'SELECT rolsuper, rolbypassrls FROM pg_roles WHERE rolname = current_user');
    expect(rows).toEqual([{ rolsuper: false, rolbypassrls: false }]);
  });

  test('every tenant table has forced row-level security and a policy', async () => {
    const { rows } = await db.$client.query(`
      SELECT c.relname FROM pg_class c JOIN pg_attribute t ON t.attrelid = c.oid AND t.attname = 'tenantid'
      WHERE c.relkind IN ('r', 'p') AND c.relnamespace = 'public'::regnamespace
        AND NOT (c.relrowsecurity AND c.relforcerowsecurity
          AND EXISTS (SELECT 1 FROM pg_policy p WHERE p.polrelid = c.oid))`);
    expect(rows).toEqual([]);
    const missing = await db.$client.query(`
      SELECT relname FROM pg_class c WHERE relkind IN ('r', 'p') AND relname LIKE 'tc\\_%'
        AND NOT EXISTS (SELECT 1 FROM pg_attribute t WHERE t.attrelid = c.oid AND t.attname = 'tenantid')`);
    expect(missing.rows).toEqual([{ relname: 'tc_keystore' }]);
  });

  test('a tenant cannot read, change or delete rows of another tenant', async () => {
    const device = await withTenant(db, b, async (tx) => {
      const [row] = await tx.insert(schema.devices).values({ name: 'of B', uniqueId: 'b-1' }).returning();
      return row!;
    });
    expect(device.tenantId).toBe(b);

    await withTenant(db, a, async (tx) => {
      expect(await tx.select().from(schema.devices)).toEqual([]);
      expect(await tx.update(schema.devices).set({ name: 'stolen' }).returning()).toEqual([]);
      expect(await tx.delete(schema.devices).returning()).toEqual([]);
      expect((await tx.select().from(schema.tenants)).map((tenant) => tenant.id)).toEqual([a]);
    });

    const [kept] = await withTenant(db, b, (tx) => tx.select().from(schema.devices));
    expect(kept?.name).toBe('of B');
  });

  test('a tenant cannot insert for, or move a row to, another tenant', async () => {
    const inserted = await failure(withTenant(db, a, (tx) =>
      tx.insert(schema.devices).values({ name: 'x', uniqueId: 'a-x', tenantId: b })));
    expect(inserted.code).toBe('42501');

    const moved = await failure(withTenant(db, a, async (tx) => {
      await tx.insert(schema.devices).values({ name: 'x', uniqueId: 'a-y' });
      await tx.update(schema.devices).set({ tenantId: b });
    }));
    expect(moved.code).toBe('42501');
  });

  test('nothing is visible or writable without a tenant', async () => {
    expect((await db.select().from(schema.devices)).length).toBe(0);
    const error = await failure(db.insert(schema.devices).values({ name: 'x', uniqueId: 'none' }) as Promise<unknown>);
    expect(['23502', '42501']).toContain(error.code!);
  });

  test('settings do not outlive the transaction', async () => {
    const single = createDb(database.url, { max: 1 });
    await withSystem(single, async (tx) => {
      expect((await tx.select().from(schema.devices)).length).toBeGreaterThan(0);
    });
    expect(await single.select().from(schema.devices)).toEqual([]);
    await closeDb(single);
  });

  test('a row cannot reference a row of another tenant, and the error looks like a missing row', async () => {
    const group = await withTenant(db, b, async (tx) => {
      const [row] = await tx.insert(schema.groups).values({ name: 'of B' }).returning();
      return row!;
    });
    const link = await failure(withTenant(db, a, (tx) =>
      tx.insert(schema.devices).values({ name: 'x', uniqueId: 'a-z', groupId: group.id })));
    expect(link.code).toBe('23503');
    expect(link.message).toBe(
      'insert or update on table "tc_devices" violates foreign key constraint "fk_devices_groupid"');
    expect(link.detail).toBe(`Key (groupid)=(${group.id}) is not present in table "tc_groups".`);

    const permission = await failure(withTenant(db, a, async (tx) => {
      const [user] = await tx.insert(schema.users).values({ name: 'u', email: 'link@a.test' }).returning();
      await tx.insert(schema.userGroup).values({ userId: user!.id, groupId: group.id });
    }));
    expect(permission.code).toBe('23503');
  });

  test('emails and device identifiers are unique across tenants, driver identifiers per tenant', async () => {
    const duplicate = await failure(withTenant(db, a, (tx) =>
      tx.insert(schema.devices).values({ name: 'x', uniqueId: 'b-1' })));
    expect(duplicate.code).toBe('23505');
    for (const tenant of [a, b]) {
      await withTenant(db, tenant, (tx) => tx.insert(schema.drivers).values({ name: 'd', uniqueId: 'same' }));
    }
  });

  test('the role switch also isolates a connection that bypasses row-level security', async () => {
    const admin = new Client({ connectionString: database.adminUrl });
    await admin.connect();
    await admin.query(`DO $$ BEGIN
      IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'fleet_app') THEN CREATE ROLE fleet_app NOLOGIN; END IF;
    END $$`);
    await admin.query('GRANT USAGE ON SCHEMA public TO fleet_app');
    await admin.query('GRANT SELECT ON ALL TABLES IN SCHEMA public TO fleet_app');
    await admin.end();

    const bypassing = createDb(database.adminUrl);
    await withTenant(bypassing, a, async (tx) => {
      const rows = await tx.select({ tenantId: schema.devices.tenantId }).from(schema.devices);
      expect(rows.filter((row) => row.tenantId !== a)).toEqual([]);
    });
    await withSystem(bypassing, async (tx) => {
      expect((await tx.select().from(schema.devices)).length).toBeGreaterThan(0);
    });
    await closeDb(bypassing);
  });

  test('deleting a tenant removes everything it owns', async () => {
    await withSystem(db, async (tx) => {
      const [tenant] = await tx.insert(schema.tenants).values({ name: 'gone' }).returning();
      const tenantId = tenant!.id;
      const [device] = await tx.insert(schema.devices).values({ tenantId, name: 'g', uniqueId: 'gone' }).returning();
      const now = new Date();
      await tx.insert(schema.positions).values({
        tenantId, deviceId: device!.id, deviceTime: now, fixTime: now, valid: true, latitude: 0, longitude: 0,
        altitude: 0, speed: 0, course: 0,
      });
      await tx.execute(sql`SELECT fleet_delete_tenant(${tenantId})`);
      expect(await tx.select().from(schema.devices).where(eq(schema.devices.tenantId, tenantId))).toEqual([]);
      expect(await tx.select().from(schema.positions).where(eq(schema.positions.tenantId, tenantId))).toEqual([]);
    });
  });
});

describe.skipIf(!available)('positions and notifications', () => {
  let database: TestDatabase;
  let db: Database;

  beforeAll(async () => {
    database = await createTestDatabase('fleet_db_test');
    db = createDb(database.url);
  });

  afterAll(async () => {
    if (db) await closeDb(db);
    await database?.drop();
  });

  const at = (days: number) => new Date(Date.now() + days * 86_400_000);
  const position = (deviceId: number, fixTime: Date) => ({
    deviceId, fixTime, deviceTime: fixTime, valid: true, latitude: 1, longitude: 2, altitude: 0, speed: 0, course: 0,
  });
  const partitionOf = async (id: number) => {
    const { rows } = await withSystem(db, (tx) =>
      tx.execute<{ part: string }>(sql`SELECT tableoid::regclass::text AS part FROM tc_positions WHERE id = ${id}`));
    return rows[0]?.part;
  };

  test('partitions take rows by day, are created over waiting rows, and are dropped by age', async () => {
    const [recent, future, old] = await withTenant(db, 1, async (tx) => {
      const [device] = await tx.insert(schema.devices).values({ name: 'p', uniqueId: 'p' }).returning();
      return tx.insert(schema.positions)
        .values([position(device!.id, at(0)), position(device!.id, at(10)), position(device!.id, at(-400))])
        .returning();
    });
    const day = (date: Date) => `tc_positions_${date.toISOString().slice(0, 10).replaceAll('-', '')}`;
    expect(await partitionOf(recent!.id)).toBe(day(recent!.fixTime));
    expect(await partitionOf(future!.id)).toBe('tc_positions_default');

    const created = await db.execute<{ n: number }>(sql`SELECT fleet_ensure_position_partitions(10) AS n`);
    expect(created.rows[0]?.n).toBe(3);
    expect(await partitionOf(future!.id)).toBe(day(future!.fixTime));

    const dropped = await db.execute<{ n: number }>(sql`SELECT fleet_drop_position_partitions(5) AS n`);
    expect(dropped.rows[0]?.n).toBe(26);
    expect(await partitionOf(old!.id)).toBeUndefined();
    expect(await partitionOf(recent!.id)).toBe(day(recent!.fixTime));
  });

  test('positiontime follows positionid', async () => {
    await withTenant(db, 1, async (tx) => {
      const [device] = await tx.insert(schema.devices).values({ name: 't', uniqueId: 't' }).returning();
      const [first] = await tx.insert(schema.positions).values(position(device!.id, at(0))).returning();
      const [updated] = await tx.update(schema.devices).set({ positionId: first!.id })
        .where(eq(schema.devices.id, device!.id)).returning();
      expect(updated!.positionTime).toEqual(first!.fixTime);
      const [cleared] = await tx.update(schema.devices).set({ positionId: null })
        .where(eq(schema.devices.id, device!.id)).returning();
      expect(cleared!.positionTime).toBeNull();
    });
  });

  test('configuration changes are announced, live device columns are not', async () => {
    const listener = new Client({ connectionString: database.url });
    await listener.connect();
    const received: unknown[] = [];
    listener.on('notification', (message) => received.push(JSON.parse(message.payload!)));
    await listener.query('LISTEN fleet_changes');

    const [deviceId, userId] = await withTenant(db, 1, async (tx) => {
      const [device] = await tx.insert(schema.devices).values({ name: 'n', uniqueId: 'n' }).returning();
      const [user] = await tx.insert(schema.users).values({ name: 'n', email: 'n@a.test' }).returning();
      await tx.insert(schema.userDevice).values({ userId: user!.id, deviceId: device!.id });
      return [device!.id, user!.id];
    });
    await withTenant(db, 1, (tx) =>
      tx.update(schema.devices).set({ status: 'online', lastUpdate: new Date() })
        .where(eq(schema.devices.id, deviceId!)));
    await withTenant(db, 1, (tx) =>
      tx.update(schema.devices).set({ name: 'renamed' }).where(eq(schema.devices.id, deviceId!)));
    await withTenant(db, 1, (tx) => tx.delete(schema.devices).where(eq(schema.devices.id, deviceId!)));

    const ids = { userid: userId, deviceid: deviceId };
    const deadline = Date.now() + 5_000;
    while (received.length < 6 && Date.now() < deadline) await Bun.sleep(20);
    await listener.end();
    expect(received).toHaveLength(6);
    expect(received).toContainEqual({ table: 'tc_devices', op: 'INSERT', id: deviceId, tenantid: 1 });
    expect(received).toContainEqual({ table: 'tc_users', op: 'INSERT', id: userId, tenantid: 1 });
    expect(received).toContainEqual({ table: 'tc_user_device', op: 'INSERT', ids, tenantid: 1 });
    expect(received.filter((message) => (message as { op: string }).op === 'UPDATE'))
      .toEqual([{ table: 'tc_devices', op: 'UPDATE', id: deviceId, tenantid: 1 }]);
    expect(received).toContainEqual({ table: 'tc_user_device', op: 'DELETE', ids, tenantid: 1 });
    expect(received).toContainEqual({ table: 'tc_devices', op: 'DELETE', id: deviceId, tenantid: 1 });
  });
});
