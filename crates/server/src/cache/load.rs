//! Fills the cache from the database, completely or for single objects.

use std::sync::Arc;

use anyhow::Result;
use fleet_processing::model::Device;
use sqlx::postgres::PgConnection;
use sqlx::{PgPool, Row};

use super::links::{TABLES, Table};
use super::{Cache, Data, Objects};
use crate::db::{self, FromRow};

async fn objects<T: FromRow + HasId>(connection: &mut PgConnection) -> sqlx::Result<Objects<T>> {
    let rows = db::read_objects::<T>(connection, None).await?;
    Ok(rows.into_iter().map(|row| (row.value.id(), Arc::new(row.value))).collect())
}

/// Objects that are found by their ID.
pub(super) trait HasId {
    fn id(&self) -> i64;
}

macro_rules! has_id {
    ($($name:ident),*) => {$(
        impl HasId for fleet_processing::model::$name {
            fn id(&self) -> i64 {
                self.id
            }
        }
    )*};
}

has_id!(Group, Geofence, Attribute, Driver, Maintenance, Notification, Calendar, Server, User, Device);

/// Reads everything in one snapshot, so that no link points to an object that is missing.
pub(super) async fn everything(pool: &PgPool) -> Result<Data> {
    let mut transaction = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY").execute(&mut *transaction).await?;
    let connection = &mut *transaction;

    let mut data = Data {
        groups: objects(connection).await?,
        geofences: objects(connection).await?,
        attributes: objects(connection).await?,
        drivers: objects(connection).await?,
        maintenances: objects(connection).await?,
        notifications: objects(connection).await?,
        calendars: objects(connection).await?,
        ..Data::default()
    };
    for user in db::read_objects::<fleet_processing::model::User>(connection, None).await? {
        let id = user.value.id;
        data.users.insert(id, db::Tenanted { tenant: user.tenant, value: Arc::new(user.value) });
    }
    for server in db::read_objects::<fleet_processing::model::Server>(connection, None).await? {
        data.servers.insert(server.tenant, Arc::new(server.value));
    }
    read_devices(connection, None, &mut data).await?;
    for (table, ..) in TABLES {
        read_links(connection, *table, &mut data).await?;
    }
    read_tenants(connection, &mut data).await?;
    let waiting = sqlx::query_scalar("SELECT DISTINCT deviceid FROM tc_commands_queue");
    data.queued_commands = waiting.fetch_all(&mut *connection).await?.into_iter().collect();
    transaction.commit().await?;
    Ok(data)
}

pub(super) async fn read_tenants(connection: &mut PgConnection, data: &mut Data) -> sqlx::Result<()> {
    let rows = sqlx::query("SELECT id, disabled FROM fleet_tenants ORDER BY id").fetch_all(connection).await?;
    data.disabled_tenants.clear();
    for row in &rows {
        if row.try_get("disabled")? {
            data.disabled_tenants.insert(row.try_get("id")?);
        }
    }
    data.first_tenant = rows.first().map_or(Ok(0), |row| row.try_get("id"))?;
    Ok(())
}

async fn read_links(connection: &mut PgConnection, table: Table, data: &mut Data) -> sqlx::Result<()> {
    let Some((_, name, owner, property)) = TABLES.iter().find(|(item, ..)| *item == table) else { return Ok(()) };
    let rows: Vec<(i64, i64)> =
        sqlx::query_as(&format!("SELECT {owner}, {property} FROM {name}")).fetch_all(connection).await?;
    for (owner, property) in rows {
        data.links.add(table, owner, property);
    }
    Ok(())
}

/// Reads devices with the time of their latest position, which `Device` has no field for.
async fn read_device_rows(
    connection: &mut PgConnection,
    ids: Option<&[i64]>,
) -> sqlx::Result<Vec<(i64, Device, Option<fleet_core::date::Date>)>> {
    let rows = sqlx::query(&format!(
        "SELECT {}, tenantid, positiontime FROM tc_devices WHERE $1::bigint[] IS NULL OR id = ANY($1)",
        <Device as FromRow>::COLUMNS
    ))
    .bind(ids)
    .fetch_all(connection)
    .await?;
    rows.iter()
        .map(|row| Ok((row.try_get("tenantid")?, Device::from_row(row)?, db::date(row.try_get("positiontime")?))))
        .collect()
}

async fn read_devices(connection: &mut PgConnection, ids: Option<&[i64]>, data: &mut Data) -> sqlx::Result<()> {
    for (tenant, device, position_time) in read_device_rows(connection, ids).await? {
        data.put_device(tenant, device, position_time);
    }
    Ok(())
}

/// Reads devices again, and drops the ones that are gone.
pub(super) async fn devices(cache: &Cache, pool: &PgPool, ids: &[i64]) -> Result<()> {
    let rows = read_device_rows(&mut *pool.acquire().await?, Some(ids)).await?;
    let mut data = cache.write();
    for id in ids {
        if !rows.iter().any(|(_, device, _)| device.id == *id) {
            data.remove_device(*id);
        }
    }
    for (tenant, device, position_time) in rows {
        data.put_device(tenant, device, position_time);
    }
    Ok(())
}

/// Reads objects of one kind again, and drops the ones that are gone.
pub(super) async fn refresh<T: FromRow + HasId>(
    cache: &Cache,
    ids: &[i64],
    select: impl FnOnce(&mut Data) -> &mut Objects<T>,
) -> Result<()> {
    let rows = db::read_objects::<T>(&mut *cache.pool.acquire().await?, Some(ids)).await?;
    let mut data = cache.write();
    let objects = select(&mut data);
    for id in ids {
        objects.remove(id);
    }
    objects.extend(rows.into_iter().map(|row| (row.value.id(), Arc::new(row.value))));
    Ok(())
}
