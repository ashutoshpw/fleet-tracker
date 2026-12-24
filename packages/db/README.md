# @fleet/db

Drizzle schema, SQL migrations and the helpers that keep tenants apart. The API and the Rust server share this database.

```sh
DATABASE_URL=postgres://... bun run --filter @fleet/db migrate
```

The command applies pending migrations in order, creates position partitions, and can run again at any time. Use a direct connection, not a transaction pooler. The database user needs no superuser rights, only ownership of the database.

## Tenants

Every `tc_*` table except `tc_keystore` has `tenantid`, and so have most `fleet_*` tables. Row-level security is forced on them:

- `fleet.tenant_id` limits a transaction to one tenant and fills `tenantid` of new rows.
- `fleet.system = 'on'` lifts the limit. Inserts then need `tenantid`, or `fleet.tenant_id` as well.
- With neither, no rows are visible.

```ts
await withTenant(db, tenantId, (tx) => tx.select().from(schema.devices));
await withSystem(db, (tx) => tx.execute(sql`SELECT fleet_ensure_position_partitions()`));
```

Many managed databases give their owner `BYPASSRLS`, which would switch the policies off. `withTenant` notices and runs the transaction as the role `fleet_app`, which the migration creates. If that role is missing, it fails instead of showing rows of other tenants.

Foreign keys ignore row-level security, so a trigger on each reference (`fleet_check_reference`) refuses rows of another tenant with the error for a missing row.

## Change notifications

`LISTEN fleet_changes` receives one JSON object per changed row:

- `{"table": "tc_devices", "op": "UPDATE", "id": 5, "tenantid": 1}`
- `{"table": "tc_user_device", "op": "INSERT", "ids": {"userid": 2, "deviceid": 5}, "tenantid": 1}` for link tables

`op` is `INSERT`, `UPDATE` or `DELETE`. Updates of `tc_devices` are announced only when a configuration column changes, not for status, position, motion or overspeed columns. `tc_commands_queue` announces inserts only. Positions, events, actions and statistics are not announced.

## Differences from Traccar's schema

- Ids are `bigint`, times are `timestamptz`, `attributes` is `jsonb NOT NULL DEFAULT '{}'`. `tc_positions.network`, `tc_positions.geofenceids` (a list of ids) and `tc_statistics.protocols` are `jsonb` too.
- `tc_devices.status` is `varchar(8)` without padding.
- `tc_devices.uniqueid`, `tc_users.email` and `tc_protocols.protocol` are unique across tenants, `tc_drivers.uniqueid` within a tenant.
- `tc_users.platformadmin` and `tc_devices.positiontime` are new. A trigger fills `positiontime` when a writer sets only `positionid`.
- The primary key of `tc_positions` is `(id, fixtime)`, because it is partitioned by UTC day. Pass `fixtime` along with an id where you can.
- Every tenant can read `tc_protocols`.

`fleet_ensure_position_partitions(days_ahead, days_back)` creates missing partitions and moves waiting rows out of `tc_positions_default`. `fleet_drop_position_partitions(retain_days)` removes days older than that. Run both daily.

`fleet_sessions.idhash` is the SHA-256 of the `JSESSIONID` cookie in hex. `attributes` may hold `origin`, `expiration` (ISO time), `tokenId` (decimal text) and `serviceAccount`. A session is good while `expiresat` is in the future, its `expiration` has not passed, and its token is not in `tc_revoked_tokens`.

`fleet_request_counts` has the API requests per tenant, user and day, for `tc_statistics`.

## Change the schema

Edit `src/schema/`, then run `bun run generate --name what_changed`. A new table with `tenantid` also needs its policy, as in `migrations/0001_tenancy.sql`; a test fails without one.

Tests need a Postgres where they may create databases and roles: `TEST_DATABASE_URL`, by default the development server.
