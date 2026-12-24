//! Statements on positions, events, devices and the queues, for many rows at a time.

use anyhow::Result;
use chrono::{DateTime, Utc};
use fleet_core::date::Date;
use fleet_core::model::{Attributes, Command, Position};
use fleet_processing::model::{Device, Event, QueuedCommand};
use serde_json::Value as Json;
use sqlx::postgres::PgConnection;
use sqlx::{PgPool, Row};

use super::{FromRow, Tenanted, column_text, columns, date, json_text, reference, timestamp};

const ADDRESS_LENGTH: usize = 512;
const NAME_LENGTH: usize = 128;

type Time = Option<DateTime<Utc>>;

/// A decoded position that waits for its turn.
#[derive(Clone, Debug)]
pub struct InboxRow {
    pub id: i64,
    pub tenant: i64,
    pub position: Position,
}

/// A message for Inngest.
#[derive(Clone, Debug, PartialEq)]
pub struct OutboxRow {
    pub tenant: i64,
    pub name: &'static str,
    pub payload: Json,
}

/// `Position` in JSON leaves out this mark, but a restart must not forget it.
const OUTDATED: &str = "outdated";

fn inbox_payload(position: &Position) -> String {
    let mut value = serde_json::to_value(position).unwrap_or_default();
    if let (true, Json::Object(fields)) = (position.outdated, &mut value) {
        fields.insert(OUTDATED.to_owned(), Json::Bool(true));
    }
    json_text(&value)
}

fn read_inbox_payload(mut value: Json) -> serde_json::Result<Position> {
    let mut outdated = false;
    let mut not_numbers = Vec::new();
    if let Json::Object(fields) = &mut value {
        outdated = fields.remove(OUTDATED).is_some();
        // JSON has no word for "not a number", so it was written as null.
        for name in ["latitude", "longitude", "altitude", "speed", "course", "accuracy"] {
            if fields.get(name).is_some_and(Json::is_null) {
                fields.insert(name.to_owned(), Json::from(0.0));
                not_numbers.push(name);
            }
        }
    }
    let mut position: Position = serde_json::from_value(value)?;
    position.outdated = outdated;
    for name in not_numbers {
        match name {
            "latitude" => position.latitude = f64::NAN,
            "longitude" => position.longitude = f64::NAN,
            "altitude" => position.altitude = f64::NAN,
            "speed" => position.speed = f64::NAN,
            "course" => position.course = f64::NAN,
            _ => position.accuracy = f64::NAN,
        }
    }
    Ok(position)
}

/// Stores decoded positions under IDs taken from the table's sequence.
pub async fn insert_inbox(pool: &PgPool, rows: &[InboxRow]) -> sqlx::Result<()> {
    let ids: Vec<i64> = rows.iter().map(|row| row.id).collect();
    let tenants: Vec<i64> = rows.iter().map(|row| row.tenant).collect();
    let devices: Vec<i64> = rows.iter().map(|row| row.position.device_id).collect();
    let protocols: Vec<Option<String>> = rows.iter().map(|row| protocol(&row.position)).collect();
    let payloads: Vec<String> = rows.iter().map(|row| inbox_payload(&row.position)).collect();
    sqlx::query(
        "INSERT INTO fleet_position_inbox (id, tenantid, deviceid, protocol, payload) \
         SELECT id, tenant, device, protocol, payload::jsonb \
         FROM unnest($1::bigint[], $2::bigint[], $3::bigint[], $4::text[], $5::text[]) \
         AS t (id, tenant, device, protocol, payload)",
    )
    .bind(ids)
    .bind(tenants)
    .bind(devices)
    .bind(protocols)
    .bind(payloads)
    .execute(pool)
    .await?;
    Ok(())
}

/// Positions that a previous run left behind, oldest first. Unreadable ones are removed.
pub async fn read_inbox(pool: &PgPool, after: i64, limit: i64) -> Result<Vec<InboxRow>> {
    let rows = sqlx::query("SELECT id, tenantid, payload FROM fleet_position_inbox WHERE id > $1 ORDER BY id LIMIT $2")
        .bind(after)
        .bind(limit)
        .fetch_all(pool)
        .await?;
    let mut result = Vec::with_capacity(rows.len());
    for row in &rows {
        let id: i64 = row.try_get("id")?;
        match read_inbox_payload(row.try_get("payload")?) {
            Ok(position) => result.push(InboxRow { id, tenant: row.try_get("tenantid")?, position }),
            Err(error) => {
                tracing::error!(id, %error, "dropping an unreadable position from the inbox");
                delete_inbox(&mut *pool.acquire().await?, &[id]).await?;
            }
        }
    }
    Ok(result)
}

/// Removes rows and returns the ones that were still there.
pub async fn delete_inbox(connection: &mut PgConnection, ids: &[i64]) -> sqlx::Result<Vec<i64>> {
    sqlx::query_scalar("DELETE FROM fleet_position_inbox WHERE id = ANY($1) RETURNING id")
        .bind(ids)
        .fetch_all(connection)
        .await
}

fn protocol(position: &Position) -> Option<String> {
    position.protocol.as_deref().map(|name| column_text(name, NAME_LENGTH))
}

pub async fn insert_positions(connection: &mut PgConnection, rows: &[(i64, &Position)]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    fn column<T>(rows: &[(i64, &Position)], read: impl Fn(&Position) -> T) -> Vec<T> {
        rows.iter().map(|(_, position)| read(position)).collect()
    }
    sqlx::query(
        "INSERT INTO tc_positions (id, tenantid, protocol, deviceid, servertime, devicetime, fixtime, valid, latitude, \
         longitude, altitude, speed, course, address, attributes, accuracy, network, geofenceids) \
         SELECT id, tenant, protocol, device, servertime, devicetime, fixtime, valid, latitude, longitude, altitude, \
         speed, course, address, attributes::jsonb, accuracy, network::jsonb, geofences::jsonb \
         FROM unnest($1::bigint[], $2::bigint[], $3::text[], $4::bigint[], $5::timestamptz[], $6::timestamptz[], \
         $7::timestamptz[], $8::bool[], $9::float8[], $10::float8[], $11::float8[], $12::float8[], $13::float8[], \
         $14::text[], $15::text[], $16::float8[], $17::text[], $18::text[]) AS t (id, tenant, protocol, device, \
         servertime, devicetime, fixtime, valid, latitude, longitude, altitude, speed, course, address, attributes, \
         accuracy, network, geofences)",
    )
    .bind(column(rows, |p| p.id))
    .bind(rows.iter().map(|(tenant, _)| *tenant).collect::<Vec<_>>())
    .bind(column(rows, protocol))
    .bind(column(rows, |p| p.device_id))
    .bind(column(rows, |p| p.server_time.unwrap_or_else(Date::now).to_utc()))
    .bind(column::<Time>(rows, |p| timestamp(p.device_time)))
    .bind(column::<Time>(rows, |p| timestamp(p.fix_time)))
    .bind(column(rows, |p| p.valid))
    .bind(column(rows, |p| p.latitude))
    .bind(column(rows, |p| p.longitude))
    .bind(column(rows, |p| p.altitude))
    .bind(column(rows, |p| p.speed))
    .bind(column(rows, |p| p.course))
    .bind(column(rows, |p| p.address.as_deref().map(|address| column_text(address, ADDRESS_LENGTH))))
    .bind(column(rows, |p| json_text(&p.attributes)))
    .bind(column(rows, |p| p.accuracy))
    .bind(column(rows, |p| p.network.as_ref().map(json_text)))
    .bind(column(rows, |p| p.geofence_ids.as_ref().map(json_text)))
    .execute(connection)
    .await?;
    Ok(())
}

/// Columns of `tc_devices` that follow from positions, as they are after one of them.
#[derive(Clone, Debug)]
pub struct DeviceState {
    pub id: i64,
    pub position_id: i64,
    pub position_time: Option<Date>,
    pub motion_streak: bool,
    pub motion_state: bool,
    pub motion_position_id: i64,
    pub motion_time: Option<Date>,
    pub motion_distance: f64,
    pub motion_latitude: f64,
    pub motion_longitude: f64,
    pub overspeed_state: bool,
    pub overspeed_time: Option<Date>,
    pub overspeed_geofence_id: i64,
    /// Set only when the attributes themselves changed.
    pub attributes: Option<Attributes>,
}

impl DeviceState {
    pub fn new(device: &Device, position_time: Option<Date>) -> Self {
        Self {
            id: device.id,
            position_id: device.position_id,
            position_time,
            motion_streak: device.motion_streak,
            motion_state: device.motion_state,
            motion_position_id: device.motion_position_id,
            motion_time: device.motion_time,
            motion_distance: device.motion_distance,
            motion_latitude: device.motion_latitude,
            motion_longitude: device.motion_longitude,
            overspeed_state: device.overspeed_state,
            overspeed_time: device.overspeed_time,
            overspeed_geofence_id: device.overspeed_geofence_id,
            attributes: None,
        }
    }
}

/// Writes device states, at most one per device.
pub async fn update_devices(connection: &mut PgConnection, rows: &[&DeviceState]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    fn column<T>(rows: &[&DeviceState], read: impl Fn(&DeviceState) -> T) -> Vec<T> {
        rows.iter().map(|row| read(row)).collect()
    }
    sqlx::query(
        "UPDATE tc_devices AS d SET positionid = t.positionid, positiontime = t.positiontime, \
         motionstreak = t.motionstreak, motionstate = t.motionstate, motionpositionid = t.motionpositionid, \
         motiontime = t.motiontime, motiondistance = t.motiondistance, motionlatitude = t.motionlatitude, \
         motionlongitude = t.motionlongitude, overspeedstate = t.overspeedstate, overspeedtime = t.overspeedtime, \
         overspeedgeofenceid = t.overspeedgeofenceid, attributes = coalesce(t.attributes::jsonb, d.attributes) \
         FROM unnest($1::bigint[], $2::bigint[], $3::timestamptz[], $4::bool[], $5::bool[], $6::bigint[], \
         $7::timestamptz[], $8::float8[], $9::float8[], $10::float8[], $11::bool[], $12::timestamptz[], \
         $13::bigint[], $14::text[]) AS t (id, positionid, positiontime, motionstreak, motionstate, \
         motionpositionid, motiontime, motiondistance, motionlatitude, motionlongitude, overspeedstate, \
         overspeedtime, overspeedgeofenceid, attributes) WHERE d.id = t.id",
    )
    .bind(column(rows, |d| d.id))
    .bind(column(rows, |d| reference(d.position_id)))
    .bind(column::<Time>(rows, |d| timestamp(d.position_time)))
    .bind(column(rows, |d| d.motion_streak))
    .bind(column(rows, |d| d.motion_state))
    .bind(column(rows, |d| reference(d.motion_position_id)))
    .bind(column::<Time>(rows, |d| timestamp(d.motion_time)))
    .bind(column(rows, |d| d.motion_distance))
    .bind(column(rows, |d| d.motion_latitude))
    .bind(column(rows, |d| d.motion_longitude))
    .bind(column(rows, |d| d.overspeed_state))
    .bind(column::<Time>(rows, |d| timestamp(d.overspeed_time)))
    .bind(column(rows, |d| reference(d.overspeed_geofence_id)))
    .bind(column(rows, |d| d.attributes.as_ref().map(json_text)))
    .execute(connection)
    .await?;
    Ok(())
}

/// Status and time of the last message of a device.
#[derive(Clone, Debug, PartialEq)]
pub struct StatusRow {
    pub device_id: i64,
    pub status: String,
    pub last_update: Option<Date>,
}

pub async fn update_statuses(connection: &mut PgConnection, rows: &[StatusRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "UPDATE tc_devices AS d SET status = t.status, lastupdate = t.lastupdate \
         FROM unnest($1::bigint[], $2::text[], $3::timestamptz[]) AS t (id, status, lastupdate) WHERE d.id = t.id",
    )
    .bind(rows.iter().map(|row| row.device_id).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.status.clone()).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| timestamp(row.last_update)).collect::<Vec<Time>>())
    .execute(connection)
    .await?;
    Ok(())
}

/// Java `DeviceUtil.resetStatus`: nothing is connected when the server starts.
pub async fn reset_statuses(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query("UPDATE tc_devices SET status = NULL WHERE status IS NOT NULL").execute(pool).await?;
    Ok(())
}

pub async fn insert_events(connection: &mut PgConnection, rows: &[(i64, &Event)]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    fn column<T>(rows: &[(i64, &Event)], read: impl Fn(&Event) -> T) -> Vec<T> {
        rows.iter().map(|(_, event)| read(event)).collect()
    }
    sqlx::query(
        "INSERT INTO tc_events (id, tenantid, type, eventtime, deviceid, positionid, geofenceid, attributes, \
         maintenanceid) SELECT id, tenant, type, time, device, position, geofence, attributes::jsonb, maintenance \
         FROM unnest($1::bigint[], $2::bigint[], $3::text[], $4::timestamptz[], $5::bigint[], $6::bigint[], \
         $7::bigint[], $8::text[], $9::bigint[]) \
         AS t (id, tenant, type, time, device, position, geofence, attributes, maintenance)",
    )
    .bind(column(rows, |e| e.id))
    .bind(rows.iter().map(|(tenant, _)| *tenant).collect::<Vec<_>>())
    .bind(column(rows, |e| column_text(&e.kind, NAME_LENGTH)))
    .bind(column(rows, |e| e.event_time.unwrap_or_else(Date::now).to_utc()))
    .bind(column(rows, |e| reference(e.device_id)))
    .bind(column(rows, |e| reference(e.position_id)))
    .bind(column(rows, |e| reference(e.geofence_id)))
    .bind(column(rows, |e| json_text(&e.attributes)))
    .bind(column(rows, |e| reference(e.maintenance_id)))
    .execute(connection)
    .await?;
    Ok(())
}

pub async fn insert_outbox(connection: &mut PgConnection, rows: &[&OutboxRow]) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO fleet_outbox (tenantid, name, payload) \
         SELECT tenant, name, payload::jsonb FROM unnest($1::bigint[], $2::text[], $3::text[]) WITH ORDINALITY \
         AS t (tenant, name, payload, number) ORDER BY number",
    )
    .bind(rows.iter().map(|row| row.tenant).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| row.name.to_owned()).collect::<Vec<_>>())
    .bind(rows.iter().map(|row| json_text(&row.payload)).collect::<Vec<_>>())
    .execute(connection)
    .await?;
    Ok(())
}

fn position_columns() -> &'static str {
    <Position as FromRow>::COLUMNS
}

/// A device's position. The time tells Postgres which partition to read.
pub async fn read_position(
    pool: &PgPool,
    device_id: i64,
    id: i64,
    fix_time: Option<Date>,
) -> sqlx::Result<Option<Position>> {
    let row = sqlx::query(&format!(
        "SELECT {} FROM tc_positions WHERE id = $1 AND deviceid = $2 AND ($3::timestamptz IS NULL OR fixtime = $3)",
        position_columns()
    ))
    .bind(id)
    .bind(device_id)
    .bind(timestamp(fix_time))
    .fetch_optional(pool)
    .await?;
    row.as_ref().map(Position::from_row).transpose()
}

/// Java `getPositionsStreamWithExtra`: the positions of a period and the one just before it, oldest first.
pub async fn read_track(
    pool: &PgPool,
    device_id: i64,
    mut from: Date,
    to: Date,
    minimum: Option<Date>,
) -> sqlx::Result<Vec<Position>> {
    if let Some(minimum) = minimum.filter(|minimum| from < *minimum) {
        from = minimum;
    }
    let extra: Option<DateTime<Utc>> = sqlx::query_scalar(
        "SELECT fixtime FROM tc_positions WHERE deviceid = $1 AND fixtime < $2 \
         AND ($3::timestamptz IS NULL OR fixtime > $3) ORDER BY fixtime DESC LIMIT 1",
    )
    .bind(device_id)
    .bind(from.to_utc())
    .bind(timestamp(minimum))
    .fetch_optional(pool)
    .await?;
    let rows = sqlx::query(&format!(
        "SELECT {} FROM tc_positions WHERE deviceid = $1 AND fixtime BETWEEN $2 AND $3 ORDER BY fixtime, id",
        position_columns()
    ))
    .bind(device_id)
    .bind(date(extra).unwrap_or(from).to_utc())
    .bind(to.to_utc())
    .fetch_all(pool)
    .await?;
    rows.iter().map(Position::from_row).collect()
}

/// The groups that a permission on a group reaches: itself, its children and their children.
const ALL_GROUPS: &str = "(SELECT id AS parentid, id AS groupid FROM tc_groups \
     UNION SELECT groupid AS parentid, id AS groupid FROM tc_groups WHERE groupid IS NOT NULL \
     UNION SELECT g2.groupid AS parentid, g1.id AS groupid FROM tc_groups AS g2 \
     INNER JOIN tc_groups AS g1 ON g2.id = g1.groupid WHERE g2.groupid IS NOT NULL)";

/// Java `PositionUtil.getLatestPositions`: the latest position of every device that a user can see.
pub async fn read_latest_positions(pool: &PgPool, user_id: i64) -> sqlx::Result<Vec<Position>> {
    let rows = sqlx::query(&format!(
        "SELECT latest.* FROM tc_devices AS device CROSS JOIN LATERAL ( \
         SELECT {} FROM tc_positions \
         WHERE id = device.positionid AND deviceid = device.id AND fixtime = device.positiontime OFFSET 0) AS latest \
         WHERE device.id IN (SELECT deviceid FROM tc_user_device WHERE userid = $1 \
         UNION SELECT devices.id FROM tc_user_group INNER JOIN {ALL_GROUPS} AS all_groups \
         ON tc_user_group.groupid = all_groups.parentid \
         INNER JOIN tc_devices AS devices ON devices.groupid = all_groups.groupid WHERE userid = $1)",
        position_columns()
    ))
    .bind(user_id)
    .fetch_all(pool)
    .await?;
    rows.iter().map(Position::from_row).collect()
}

/// Takes waiting commands of a device out of the queue, oldest first.
pub async fn take_commands(pool: &PgPool, device_id: i64, count: i64) -> sqlx::Result<Vec<Tenanted<QueuedCommand>>> {
    let rows = sqlx::query(&format!(
        "WITH taken AS (DELETE FROM tc_commands_queue WHERE id IN ( \
         SELECT id FROM tc_commands_queue WHERE deviceid = $1 ORDER BY id LIMIT $2 FOR UPDATE SKIP LOCKED) \
         RETURNING {}, tenantid) SELECT * FROM taken ORDER BY id",
        <QueuedCommand as FromRow>::COLUMNS
    ))
    .bind(device_id)
    .bind(count)
    .fetch_all(pool)
    .await?;
    rows.iter().map(Tenanted::from_row).collect()
}

pub async fn queue_command(pool: &PgPool, tenant: i64, command: &QueuedCommand) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "INSERT INTO tc_commands_queue (tenantid, deviceid, type, textchannel, attributes) \
         VALUES ($1, $2, $3, $4, $5::jsonb) RETURNING id",
    )
    .bind(tenant)
    .bind(command.device_id)
    .bind(&command.kind)
    .bind(command.text_channel)
    .bind(json_text(&command.attributes))
    .fetch_one(pool)
    .await
}

/// A saved command, if it belongs to this tenant.
pub async fn read_command(pool: &PgPool, tenant: i64, id: i64) -> sqlx::Result<Option<Command>> {
    let row = sqlx::query(&format!("{} WHERE id = $1 AND tenantid = $2", columns::<Command>()))
        .bind(id)
        .bind(tenant)
        .fetch_optional(pool)
        .await?;
    row.as_ref().map(Command::from_row).transpose()
}

/// Every object of a type, or only the ones with these IDs.
pub async fn read_objects<T: FromRow>(
    connection: &mut PgConnection,
    ids: Option<&[i64]>,
) -> sqlx::Result<Vec<Tenanted<T>>> {
    let text = columns::<T>();
    let rows = match ids {
        Some(ids) => sqlx::query(&format!("{text} WHERE id = ANY($1)")).bind(ids).fetch_all(connection).await?,
        None => sqlx::query(&text).fetch_all(connection).await?,
    };
    rows.iter().map(Tenanted::from_row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inbox_keeps_every_part_of_a_position() {
        let mut position = Position::new("test");
        position.device_id = 5;
        position.set_time(Date::new(1_700_000_000_123));
        position.server_time = Some(Date::new(1_700_000_001_000));
        position.latitude = 1.0;
        position.speed = 12.5;
        position.outdated = true;
        position.set("whole", 1.0);
        position.set("count", 3);
        position.set("long", 5_000_000_000_i64);
        let restored = read_inbox_payload(serde_json::from_str(&inbox_payload(&position)).unwrap()).unwrap();
        assert_eq!(restored, position);

        position.outdated = false;
        position.altitude = f64::NAN;
        let restored = read_inbox_payload(serde_json::from_str(&inbox_payload(&position)).unwrap()).unwrap();
        assert!(restored.altitude.is_nan());
        assert!(!restored.outdated);
    }
}
