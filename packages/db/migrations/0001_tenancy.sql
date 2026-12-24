-- Tenant isolation, change notifications, position partitions and the first tenant.
-- Written by hand; needs no superuser rights.

SELECT set_config('fleet.system', 'on', true);
--> statement-breakpoint

-- Row-level security. The settings are read in subqueries so that they are evaluated once per statement.
DO $$
DECLARE
  item record;
BEGIN
  FOR item IN
    SELECT table_name, CASE table_name WHEN 'fleet_tenants' THEN 'id' ELSE 'tenantid' END AS tenant_column
    FROM information_schema.columns
    WHERE table_schema = 'public'
      AND (table_name LIKE 'tc\_%' OR table_name LIKE 'fleet\_%')
      AND (column_name = 'tenantid' OR (table_name = 'fleet_tenants' AND column_name = 'id'))
  LOOP
    EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', item.table_name);
    EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', item.table_name);
    EXECUTE format(
      'CREATE POLICY fleet_tenant ON %I USING ('
      || '%I = (SELECT nullif(current_setting(''fleet.tenant_id'', true), '''')::bigint)'
      || ' OR (SELECT current_setting(''fleet.system'', true)) = ''on'')',
      item.table_name, item.tenant_column);
  END LOOP;
END $$;
--> statement-breakpoint

-- Protocol ports belong to the installation, so every tenant can read them.
CREATE POLICY fleet_shared_read ON tc_protocols FOR SELECT USING (true);
--> statement-breakpoint

-- Foreign keys ignore row-level security, so without this check a row could point at another
-- tenant's row. The error is the one Postgres gives for a missing row, so it reveals nothing.
CREATE FUNCTION fleet_check_reference() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
  constraint_name text := TG_ARGV[0];
  column_name text := TG_ARGV[1];
  parent_table text := TG_ARGV[2];
  reference bigint;
  found_id bigint;
BEGIN
  EXECUTE format('SELECT ($1).%I::bigint', column_name) INTO reference USING NEW;
  IF reference IS NULL THEN
    RETURN NEW;
  END IF;
  EXECUTE format('SELECT id FROM %I WHERE id = $1 AND tenantid = $2', parent_table)
    INTO found_id USING reference, NEW.tenantid;
  IF found_id IS NULL THEN
    RAISE EXCEPTION USING
      ERRCODE = 'foreign_key_violation',
      MESSAGE = format('insert or update on table "%s" violates foreign key constraint "%s"',
        TG_TABLE_NAME, constraint_name),
      DETAIL = format('Key (%s)=(%s) is not present in table "%s".', column_name, reference, parent_table),
      TABLE = TG_TABLE_NAME,
      CONSTRAINT = constraint_name;
  END IF;
  RETURN NEW;
END $$;
--> statement-breakpoint

DO $$
DECLARE
  item record;
BEGIN
  FOR item IN
    SELECT c.conname, child.relname AS child, parent.relname AS parent, a.attname
    FROM pg_constraint c
    JOIN pg_class child ON child.oid = c.conrelid
    JOIN pg_class parent ON parent.oid = c.confrelid
    JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = c.conkey[1]
    WHERE c.contype = 'f' AND child.relname LIKE 'tc\_%' AND parent.relname LIKE 'tc\_%'
      AND child.relnamespace = 'public'::regnamespace
  LOOP
    EXECUTE format(
      'CREATE TRIGGER %I BEFORE INSERT OR UPDATE OF %I, tenantid ON %I'
      || ' FOR EACH ROW EXECUTE FUNCTION fleet_check_reference(%L, %L, %L)',
      'fleet_' || item.conname, item.attname, item.child, item.conname, item.attname, item.parent);
  END LOOP;
END $$;
--> statement-breakpoint

-- Keeps tc_devices.positiontime right for writers that only know positionid.
CREATE FUNCTION fleet_set_position_time() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.positionid IS NULL THEN
    NEW.positiontime := NULL;
  ELSIF (TG_OP = 'INSERT' AND NEW.positiontime IS NULL)
      OR (TG_OP = 'UPDATE'
        AND NEW.positionid IS DISTINCT FROM OLD.positionid
        AND NEW.positiontime IS NOT DISTINCT FROM OLD.positiontime) THEN
    SELECT fixtime INTO NEW.positiontime FROM tc_positions WHERE id = NEW.positionid AND deviceid = NEW.id;
  END IF;
  RETURN NEW;
END $$;
--> statement-breakpoint
CREATE TRIGGER fleet_position_time BEFORE INSERT OR UPDATE OF positionid ON tc_devices
  FOR EACH ROW EXECUTE FUNCTION fleet_set_position_time();
--> statement-breakpoint

-- Change notifications for the Rust server.
CREATE FUNCTION fleet_notify_change() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
  changed record;
BEGIN
  IF TG_OP = 'DELETE' THEN changed := OLD; ELSE changed := NEW; END IF;
  PERFORM pg_notify('fleet_changes', json_build_object(
    'table', TG_TABLE_NAME, 'op', TG_OP, 'id', changed.id, 'tenantid', changed.tenantid)::text);
  RETURN NULL;
END $$;
--> statement-breakpoint
CREATE FUNCTION fleet_notify_link_change() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
  changed jsonb;
BEGIN
  IF TG_OP = 'DELETE' THEN changed := to_jsonb(OLD); ELSE changed := to_jsonb(NEW); END IF;
  PERFORM pg_notify('fleet_changes', jsonb_build_object(
    'table', TG_TABLE_NAME, 'op', TG_OP, 'ids', changed - 'tenantid', 'tenantid', changed -> 'tenantid')::text);
  RETURN NULL;
END $$;
--> statement-breakpoint

DO $$
DECLARE
  item text;
BEGIN
  FOREACH item IN ARRAY ARRAY[
    'tc_servers', 'tc_users', 'tc_groups', 'tc_calendars', 'tc_geofences', 'tc_drivers', 'tc_maintenances',
    'tc_commands', 'tc_attributes', 'tc_notifications', 'tc_orders', 'tc_points', 'tc_reports', 'tc_protocols',
    'tc_revoked_tokens'
  ] LOOP
    EXECUTE format(
      'CREATE TRIGGER fleet_notify AFTER INSERT OR UPDATE OR DELETE ON %I'
      || ' FOR EACH ROW EXECUTE FUNCTION fleet_notify_change()', item);
  END LOOP;

  FOR item IN
    SELECT c.relname FROM pg_class c
    WHERE c.relnamespace = 'public'::regnamespace AND c.relkind = 'r'
      AND (c.relname LIKE 'tc\_user\_%' OR c.relname LIKE 'tc\_group\_%' OR c.relname LIKE 'tc\_device\_%')
  LOOP
    EXECUTE format(
      'CREATE TRIGGER fleet_notify AFTER INSERT OR UPDATE OR DELETE ON %I'
      || ' FOR EACH ROW EXECUTE FUNCTION fleet_notify_link_change()', item);
  END LOOP;
END $$;
--> statement-breakpoint

-- The server writes status, position and motion columns with every message; only configuration
-- changes are announced.
CREATE TRIGGER fleet_notify AFTER INSERT OR DELETE ON tc_devices
  FOR EACH ROW EXECUTE FUNCTION fleet_notify_change();
--> statement-breakpoint
CREATE TRIGGER fleet_notify_update AFTER UPDATE ON tc_devices FOR EACH ROW
  WHEN ((OLD.tenantid, OLD.name, OLD.uniqueid, OLD.groupid, OLD.attributes, OLD.phone, OLD.model, OLD.contact,
      OLD.category, OLD.disabled, OLD.expirationtime, OLD.calendarid)
    IS DISTINCT FROM (NEW.tenantid, NEW.name, NEW.uniqueid, NEW.groupid, NEW.attributes, NEW.phone, NEW.model,
      NEW.contact, NEW.category, NEW.disabled, NEW.expirationtime, NEW.calendarid))
  EXECUTE FUNCTION fleet_notify_change();
--> statement-breakpoint
CREATE TRIGGER fleet_notify AFTER INSERT ON tc_commands_queue
  FOR EACH ROW EXECUTE FUNCTION fleet_notify_change();
--> statement-breakpoint

-- Position partitions, one per UTC day. The default partition takes fixes with an odd date.
CREATE TABLE tc_positions_default PARTITION OF tc_positions DEFAULT;
--> statement-breakpoint
CREATE FUNCTION fleet_protect_partition(partition_name text) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
  -- Queries through tc_positions use its policy; this closes direct access to the partition.
  EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', partition_name);
  EXECUTE format('ALTER TABLE %I FORCE ROW LEVEL SECURITY', partition_name);
  EXECUTE format(
    'CREATE POLICY fleet_system_only ON %I USING ((SELECT current_setting(''fleet.system'', true)) = ''on'')',
    partition_name);
END $$;
--> statement-breakpoint
SELECT fleet_protect_partition('tc_positions_default');
--> statement-breakpoint
CREATE FUNCTION fleet_ensure_position_partitions(days_ahead integer DEFAULT 7, days_back integer DEFAULT 0)
RETURNS integer LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
  previous_system text := coalesce(current_setting('fleet.system', true), '');
  today date := (now() AT TIME ZONE 'UTC')::date;
  day date;
  partition_name text;
  range_start timestamptz;
  range_end timestamptz;
  created integer := 0;
BEGIN
  PERFORM pg_advisory_xact_lock(hashtext('fleet_position_partitions'));
  PERFORM set_config('fleet.system', 'on', true);
  FOR offset_days IN -days_back..days_ahead LOOP
    day := today + offset_days;
    partition_name := 'tc_positions_' || to_char(day, 'YYYYMMDD');
    CONTINUE WHEN to_regclass(partition_name) IS NOT NULL;
    range_start := day::timestamp AT TIME ZONE 'UTC';
    range_end := (day + 1)::timestamp AT TIME ZONE 'UTC';
    -- Creating the table first and attaching it later locks tc_positions less than PARTITION OF.
    EXECUTE format('CREATE TABLE %I (LIKE tc_positions INCLUDING DEFAULTS INCLUDING CONSTRAINTS)', partition_name);
    EXECUTE format(
      'WITH moved AS (DELETE FROM tc_positions_default WHERE fixtime >= $1 AND fixtime < $2 RETURNING *)'
      || ' INSERT INTO %I SELECT * FROM moved', partition_name)
      USING range_start, range_end;
    EXECUTE format('ALTER TABLE tc_positions ATTACH PARTITION %I FOR VALUES FROM (%L) TO (%L)',
      partition_name, range_start, range_end);
    PERFORM fleet_protect_partition(partition_name);
    created := created + 1;
  END LOOP;
  PERFORM set_config('fleet.system', previous_system, true);
  RETURN created;
END $$;
--> statement-breakpoint
CREATE FUNCTION fleet_drop_position_partitions(retain_days integer)
RETURNS integer LANGUAGE plpgsql SECURITY DEFINER SET search_path = public, pg_temp AS $$
DECLARE
  previous_system text := coalesce(current_setting('fleet.system', true), '');
  cutoff date := (now() AT TIME ZONE 'UTC')::date - retain_days;
  partition_name text;
  dropped integer := 0;
BEGIN
  IF retain_days IS NULL OR retain_days < 1 THEN
    RAISE EXCEPTION 'retain_days must be at least 1';
  END IF;
  PERFORM pg_advisory_xact_lock(hashtext('fleet_position_partitions'));
  FOR partition_name IN
    SELECT c.relname FROM pg_inherits i JOIN pg_class c ON c.oid = i.inhrelid
    WHERE i.inhparent = 'tc_positions'::regclass AND c.relname ~ '^tc_positions_[0-9]{8}$'
      AND to_date(right(c.relname, 8), 'YYYYMMDD') < cutoff
    ORDER BY c.relname
  LOOP
    EXECUTE format('DROP TABLE %I', partition_name);
    dropped := dropped + 1;
  END LOOP;
  PERFORM set_config('fleet.system', 'on', true);
  DELETE FROM tc_positions_default WHERE fixtime < cutoff::timestamp AT TIME ZONE 'UTC';
  PERFORM set_config('fleet.system', previous_system, true);
  RETURN dropped;
END $$;
--> statement-breakpoint

-- Removes a tenant and everything it owns. Only works while fleet.system is on.
CREATE FUNCTION fleet_delete_tenant(tenant bigint) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
  DELETE FROM tc_positions WHERE tenantid = tenant;
  DELETE FROM tc_events WHERE tenantid = tenant;
  DELETE FROM fleet_position_inbox WHERE tenantid = tenant;
  DELETE FROM fleet_outbox WHERE tenantid = tenant;
  DELETE FROM fleet_tenants WHERE id = tenant;
END $$;
--> statement-breakpoint

-- Many managed databases give their owner BYPASSRLS, which switches off the policies above. The API
-- then runs tenant work as this role. Without the right to create roles the step is skipped, and
-- createDb() refuses to serve tenants from a connection that bypasses row-level security.
DO $$
BEGIN
  IF NOT EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'fleet_app') THEN
    CREATE ROLE fleet_app NOLOGIN;
  END IF;
  EXECUTE format('GRANT fleet_app TO %I', current_user);
EXCEPTION WHEN insufficient_privilege THEN
  RAISE NOTICE 'Role fleet_app is not available to %', current_user;
END $$;
--> statement-breakpoint
DO $$
BEGIN
  IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'fleet_app') THEN
    GRANT USAGE ON SCHEMA public TO fleet_app;
    GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO fleet_app;
    REVOKE ALL ON tc_keystore FROM fleet_app;
    GRANT USAGE, SELECT ON ALL SEQUENCES IN SCHEMA public TO fleet_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO fleet_app;
    ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT USAGE, SELECT ON SEQUENCES TO fleet_app;
  END IF;
END $$;
--> statement-breakpoint

INSERT INTO fleet_tenants (name) VALUES ('Default');
--> statement-breakpoint
INSERT INTO tc_servers (tenantid) SELECT id FROM fleet_tenants;
