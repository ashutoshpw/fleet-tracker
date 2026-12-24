//! Reads Traccar's objects from their tables.

use fleet_core::date::Date;
use fleet_core::model::{Attributes, Command, Position};
use fleet_processing::model::{
    Attribute, Calendar, Device, Driver, Geofence, Group, Maintenance, Notification, QueuedCommand, Server, User,
};
use sqlx::postgres::PgRow;
use sqlx::types::Json;
use sqlx::{Row, Type, postgres::Postgres};

use super::date;

/// Columns to select for a type, and how to read them.
pub trait FromRow: Sized {
    const TABLE: &'static str;
    const COLUMNS: &'static str;

    fn from_row(row: &PgRow) -> sqlx::Result<Self>;
}

/// An object and the tenant that owns it.
#[derive(Clone, Debug)]
pub struct Tenanted<T> {
    pub tenant: i64,
    pub value: T,
}

/// Selects `T` and its tenant.
pub fn columns<T: FromRow>() -> String {
    format!("SELECT {}, tenantid FROM {}", T::COLUMNS, T::TABLE)
}

impl<T: FromRow> Tenanted<T> {
    pub fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self { tenant: row.try_get("tenantid")?, value: T::from_row(row)? })
    }
}

/// A column whose null means the type's default, such as a reference that is not set.
fn get<'r, T>(row: &'r PgRow, column: &str) -> sqlx::Result<T>
where
    T: Default + Type<Postgres> + sqlx::Decode<'r, Postgres>,
{
    Ok(row.try_get::<Option<T>, _>(column)?.unwrap_or_default())
}

fn get_date(row: &PgRow, column: &str) -> sqlx::Result<Option<Date>> {
    Ok(date(row.try_get(column)?))
}

fn get_attributes(row: &PgRow) -> sqlx::Result<Attributes> {
    Ok(row.try_get::<Json<Attributes>, _>("attributes")?.0)
}

impl FromRow for Device {
    const TABLE: &'static str = "tc_devices";
    const COLUMNS: &'static str = "id, attributes, groupid, calendarid, name, uniqueid, status, lastupdate, positionid, \
        phone, model, contact, category, disabled, expirationtime, motionstreak, motionstate, motionpositionid, \
        motiontime, motiondistance, motionlatitude, motionlongitude, overspeedstate, overspeedtime, overspeedgeofenceid";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            group_id: get(row, "groupid")?,
            calendar_id: get(row, "calendarid")?,
            name: row.try_get("name")?,
            unique_id: row.try_get("uniqueid")?,
            status: row.try_get::<Option<String>, _>("status")?.map(|status| status.trim().to_owned()),
            last_update: get_date(row, "lastupdate")?,
            position_id: get(row, "positionid")?,
            phone: row.try_get("phone")?,
            model: row.try_get("model")?,
            contact: row.try_get("contact")?,
            category: row.try_get("category")?,
            disabled: get(row, "disabled")?,
            expiration_time: get_date(row, "expirationtime")?,
            motion_streak: get(row, "motionstreak")?,
            motion_state: get(row, "motionstate")?,
            motion_position_id: get(row, "motionpositionid")?,
            motion_time: get_date(row, "motiontime")?,
            motion_distance: get(row, "motiondistance")?,
            motion_latitude: get(row, "motionlatitude")?,
            motion_longitude: get(row, "motionlongitude")?,
            overspeed_state: get(row, "overspeedstate")?,
            overspeed_time: get_date(row, "overspeedtime")?,
            overspeed_geofence_id: get(row, "overspeedgeofenceid")?,
        })
    }
}

impl FromRow for Group {
    const TABLE: &'static str = "tc_groups";
    const COLUMNS: &'static str = "id, attributes, groupid, name";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            group_id: get(row, "groupid")?,
            name: row.try_get("name")?,
        })
    }
}

impl FromRow for Geofence {
    const TABLE: &'static str = "tc_geofences";
    const COLUMNS: &'static str = "id, attributes, calendarid, name, description, area";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            calendar_id: get(row, "calendarid")?,
            name: row.try_get("name")?,
            description: row.try_get("description")?,
            area: row.try_get("area")?,
            ..Self::default()
        })
    }
}

impl FromRow for Attribute {
    const TABLE: &'static str = "tc_attributes";
    const COLUMNS: &'static str = "id, description, attribute, expression, type, priority";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            description: row.try_get("description")?,
            attribute: row.try_get("attribute")?,
            expression: row.try_get("expression")?,
            kind: row.try_get("type")?,
            priority: get(row, "priority")?,
        })
    }
}

impl FromRow for Maintenance {
    const TABLE: &'static str = "tc_maintenances";
    const COLUMNS: &'static str = "id, attributes, name, type, start, period";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            name: row.try_get("name")?,
            kind: row.try_get("type")?,
            start: get(row, "start")?,
            period: get(row, "period")?,
        })
    }
}

impl FromRow for Driver {
    const TABLE: &'static str = "tc_drivers";
    const COLUMNS: &'static str = "id, attributes, name, uniqueid";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            name: row.try_get("name")?,
            unique_id: row.try_get("uniqueid")?,
        })
    }
}

impl FromRow for Calendar {
    const TABLE: &'static str = "tc_calendars";
    const COLUMNS: &'static str = "id, attributes, name, data";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            name: row.try_get("name")?,
            data: row.try_get("data")?,
            ..Self::default()
        })
    }
}

impl FromRow for Notification {
    const TABLE: &'static str = "tc_notifications";
    const COLUMNS: &'static str = "id, attributes, description, calendarid, always, type, commandid, notificators";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            description: row.try_get("description")?,
            calendar_id: get(row, "calendarid")?,
            always: get(row, "always")?,
            kind: row.try_get("type")?,
            command_id: get(row, "commandid")?,
            notificators: row.try_get("notificators")?,
        })
    }
}

impl FromRow for Server {
    const TABLE: &'static str = "tc_servers";
    const COLUMNS: &'static str = "id, attributes, registration, readonly, devicereadonly, map, bingkey, mapurl, \
        overlayurl, latitude, longitude, zoom, forcesettings, coordinateformat, limitcommands, disablereports, \
        fixedemail, poilayer, announcement";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            registration: get(row, "registration")?,
            readonly: get(row, "readonly")?,
            device_readonly: get(row, "devicereadonly")?,
            map: row.try_get("map")?,
            bing_key: row.try_get("bingkey")?,
            map_url: row.try_get("mapurl")?,
            overlay_url: row.try_get("overlayurl")?,
            latitude: get(row, "latitude")?,
            longitude: get(row, "longitude")?,
            zoom: get(row, "zoom")?,
            force_settings: get(row, "forcesettings")?,
            coordinate_format: row.try_get("coordinateformat")?,
            limit_commands: get(row, "limitcommands")?,
            disable_reports: get(row, "disablereports")?,
            fixed_email: get(row, "fixedemail")?,
            poi_layer: row.try_get("poilayer")?,
            announcement: row.try_get("announcement")?,
            ..Self::default()
        })
    }
}

impl FromRow for User {
    const TABLE: &'static str = "tc_users";
    /// Without secrets, because this server never checks a password.
    const COLUMNS: &'static str = "id, attributes, name, login, email, phone, readonly, administrator, map, latitude, \
        longitude, zoom, coordinateformat, disabled, expirationtime, devicelimit, userlimit, devicereadonly, \
        limitcommands, disablereports, fixedemail, poilayer, temporary";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            name: row.try_get("name")?,
            login: row.try_get("login")?,
            email: row.try_get("email")?,
            phone: row.try_get("phone")?,
            readonly: get(row, "readonly")?,
            administrator: get(row, "administrator")?,
            map: row.try_get("map")?,
            latitude: get(row, "latitude")?,
            longitude: get(row, "longitude")?,
            zoom: get(row, "zoom")?,
            coordinate_format: row.try_get("coordinateformat")?,
            disabled: get(row, "disabled")?,
            expiration_time: get_date(row, "expirationtime")?,
            device_limit: get(row, "devicelimit")?,
            user_limit: get(row, "userlimit")?,
            device_readonly: get(row, "devicereadonly")?,
            limit_commands: get(row, "limitcommands")?,
            disable_reports: get(row, "disablereports")?,
            fixed_email: get(row, "fixedemail")?,
            poi_layer: row.try_get("poilayer")?,
            temporary: get(row, "temporary")?,
            ..Self::default()
        })
    }
}

impl FromRow for Position {
    const TABLE: &'static str = "tc_positions";
    const COLUMNS: &'static str = "id, attributes, deviceid, protocol, servertime, devicetime, fixtime, valid, latitude, \
        longitude, altitude, speed, course, address, accuracy, network, geofenceids";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            device_id: row.try_get("deviceid")?,
            protocol: row.try_get("protocol")?,
            server_time: get_date(row, "servertime")?,
            device_time: get_date(row, "devicetime")?,
            fix_time: get_date(row, "fixtime")?,
            valid: row.try_get("valid")?,
            latitude: row.try_get("latitude")?,
            longitude: row.try_get("longitude")?,
            altitude: row.try_get("altitude")?,
            speed: row.try_get("speed")?,
            course: row.try_get("course")?,
            address: row.try_get("address")?,
            accuracy: get(row, "accuracy")?,
            network: row.try_get::<Option<Json<_>>, _>("network")?.map(|value| value.0),
            geofence_ids: row.try_get::<Option<Json<_>>, _>("geofenceids")?.map(|value| value.0),
            outdated: false,
        })
    }
}

impl FromRow for Command {
    const TABLE: &'static str = "tc_commands";
    const COLUMNS: &'static str = "id, attributes, type, textchannel, description";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            device_id: 0,
            kind: row.try_get("type")?,
            description: row.try_get("description")?,
            text_channel: get(row, "textchannel")?,
        })
    }
}

impl FromRow for QueuedCommand {
    const TABLE: &'static str = "tc_commands_queue";
    const COLUMNS: &'static str = "id, attributes, deviceid, type, textchannel";

    fn from_row(row: &PgRow) -> sqlx::Result<Self> {
        Ok(Self {
            id: row.try_get("id")?,
            attributes: get_attributes(row)?,
            device_id: row.try_get("deviceid")?,
            kind: row.try_get("type")?,
            text_channel: get(row, "textchannel")?,
        })
    }
}
