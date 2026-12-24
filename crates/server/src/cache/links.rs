//! Links between objects, such as the rows of `tc_user_device`.

use std::collections::{BTreeSet, HashMap};

use serde_json::Value as Json;

/// Link tables that this server needs, with their two columns.
pub const TABLES: &[(Table, &str, &str, &str)] = &[
    (Table::DeviceAttribute, "tc_device_attribute", "deviceid", "attributeid"),
    (Table::DeviceDevice, "tc_device_device", "deviceid", "linkeddeviceid"),
    (Table::DeviceDriver, "tc_device_driver", "deviceid", "driverid"),
    (Table::DeviceGeofence, "tc_device_geofence", "deviceid", "geofenceid"),
    (Table::DeviceMaintenance, "tc_device_maintenance", "deviceid", "maintenanceid"),
    (Table::DeviceNotification, "tc_device_notification", "deviceid", "notificationid"),
    (Table::GroupAttribute, "tc_group_attribute", "groupid", "attributeid"),
    (Table::GroupDriver, "tc_group_driver", "groupid", "driverid"),
    (Table::GroupGeofence, "tc_group_geofence", "groupid", "geofenceid"),
    (Table::GroupMaintenance, "tc_group_maintenance", "groupid", "maintenanceid"),
    (Table::GroupNotification, "tc_group_notification", "groupid", "notificationid"),
    (Table::UserDevice, "tc_user_device", "userid", "deviceid"),
    (Table::UserGroup, "tc_user_group", "userid", "groupid"),
    (Table::UserNotification, "tc_user_notification", "userid", "notificationid"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Table {
    DeviceAttribute,
    DeviceDevice,
    DeviceDriver,
    DeviceGeofence,
    DeviceMaintenance,
    DeviceNotification,
    GroupAttribute,
    GroupDriver,
    GroupGeofence,
    GroupMaintenance,
    GroupNotification,
    UserDevice,
    UserGroup,
    UserNotification,
}

/// A row of a link table, from the change notification of the database.
pub fn parse(name: &str, ids: &Json) -> Option<(Table, i64, i64)> {
    let (table, _, owner, property) = TABLES.iter().find(|(_, table, _, _)| *table == name)?;
    Some((*table, ids.get(owner)?.as_i64()?, ids.get(property)?.as_i64()?))
}

type Index = HashMap<i64, BTreeSet<i64>>;

/// All links of the installation, readable from both sides.
#[derive(Default)]
pub struct Links {
    forward: HashMap<Table, Index>,
    backward: HashMap<Table, Index>,
}

impl Links {
    pub fn add(&mut self, table: Table, owner: i64, property: i64) {
        self.forward.entry(table).or_default().entry(owner).or_default().insert(property);
        self.backward.entry(table).or_default().entry(property).or_default().insert(owner);
    }

    pub fn remove(&mut self, table: Table, owner: i64, property: i64) {
        for (index, key, value) in [(&mut self.forward, owner, property), (&mut self.backward, property, owner)] {
            if let Some(index) = index.get_mut(&table)
                && let Some(ids) = index.get_mut(&key)
            {
                ids.remove(&value);
                if ids.is_empty() {
                    index.remove(&key);
                }
            }
        }
    }

    /// Objects that an owner is linked to.
    pub fn of(&self, table: Table, owner: i64) -> impl Iterator<Item = i64> + '_ {
        self.forward.get(&table).and_then(|index| index.get(&owner)).into_iter().flatten().copied()
    }

    /// Owners that are linked to an object.
    pub fn owners(&self, table: Table, property: i64) -> impl Iterator<Item = i64> + '_ {
        self.backward.get(&table).and_then(|index| index.get(&property)).into_iter().flatten().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_read_from_both_sides() {
        let (table, owner, property) =
            parse("tc_user_device", &serde_json::json!({"userid": 2, "deviceid": 5})).unwrap();
        let mut links = Links::default();
        links.add(table, owner, property);
        links.add(table, 3, 5);
        assert_eq!(links.owners(table, 5).collect::<Vec<_>>(), [2, 3]);
        links.remove(table, 2, 5);
        assert_eq!(links.owners(table, 5).collect::<Vec<_>>(), [3]);
        assert_eq!(links.of(table, 2).count(), 0);
        assert!(parse("tc_user_order", &serde_json::json!({"userid": 2, "orderid": 5})).is_none());
    }
}
