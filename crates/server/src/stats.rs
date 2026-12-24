// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2024 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust; counts for each tenant, and a job collects the numbers.

//! Counters for `tc_statistics` and for the daily limit filters.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard};

use fleet_core::date::Date;
use serde::Serialize;

/// What happened since the numbers were last collected, with the column names of `tc_statistics`.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub active_users: usize,
    pub active_devices: usize,
    pub requests: u64,
    pub messages_received: u64,
    pub messages_stored: u64,
    pub sms_sent: u64,
    pub geocoder_requests: u64,
    pub geolocation_requests: u64,
    /// Active devices by protocol.
    pub protocols: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TenantCounts {
    pub tenant_id: i64,
    #[serde(flatten)]
    pub counts: Counts,
}

/// Totals of the installation, and the part of each tenant.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report {
    #[serde(flatten)]
    pub total: Counts,
    pub tenants: Vec<TenantCounts>,
}

#[derive(Default)]
struct Collected {
    counts: Counts,
    users: HashSet<i64>,
    device_protocols: HashMap<i64, String>,
}

impl Collected {
    fn finish(mut self) -> Counts {
        self.counts.active_users = self.users.len();
        self.counts.active_devices = self.device_protocols.len();
        for protocol in self.device_protocols.into_values() {
            *self.counts.protocols.entry(protocol).or_default() += 1;
        }
        self.counts
    }
}

#[derive(Default)]
struct State {
    /// By tenant. Zero collects what belongs to no tenant, such as messages from unknown devices.
    collected: BTreeMap<i64, Collected>,
    day: i64,
    stored_today: i64,
    device_stored_today: HashMap<i64, i64>,
}

#[derive(Default)]
pub struct Statistics {
    state: Mutex<State>,
}

impl Statistics {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn count(&self, tenant: i64, change: impl FnOnce(&mut Collected)) {
        change(self.lock().collected.entry(tenant).or_default());
    }

    pub fn message_received(&self, tenant: i64) {
        self.count(tenant, |collected| collected.counts.messages_received += 1);
    }

    pub fn message_stored(&self, tenant: i64, device_id: i64, protocol: &str) {
        let mut state = self.lock();
        state.start_day();
        state.stored_today += 1;
        *state.device_stored_today.entry(device_id).or_default() += 1;
        let collected = state.collected.entry(tenant).or_default();
        collected.counts.messages_stored += 1;
        collected.device_protocols.insert(device_id, protocol.to_owned());
    }

    pub fn request(&self, tenant: i64, user_id: i64) {
        self.count(tenant, |collected| {
            collected.counts.requests += 1;
            collected.users.insert(user_id);
        });
    }

    pub fn sms_sent(&self, tenant: i64) {
        self.count(tenant, |collected| collected.counts.sms_sent += 1);
    }

    pub fn geocoder_request(&self) {
        self.count(0, |collected| collected.counts.geocoder_requests += 1);
    }

    pub fn geolocation_request(&self) {
        self.count(0, |collected| collected.counts.geolocation_requests += 1);
    }

    /// Positions stored since midnight UTC, or since the start if that was later.
    pub fn stored_today(&self, device_id: Option<i64>) -> i64 {
        let mut state = self.lock();
        state.start_day();
        match device_id {
            Some(id) => state.device_stored_today.get(&id).copied().unwrap_or_default(),
            None => state.stored_today,
        }
    }

    /// Returns the counters and starts again from zero.
    pub fn collect(&self) -> Report {
        let collected = std::mem::take(&mut self.lock().collected);
        let mut total = Counts::default();
        let mut tenants = Vec::new();
        for (tenant_id, collected) in collected {
            let counts = collected.finish();
            total.active_users += counts.active_users;
            total.active_devices += counts.active_devices;
            total.requests += counts.requests;
            total.messages_received += counts.messages_received;
            total.messages_stored += counts.messages_stored;
            total.sms_sent += counts.sms_sent;
            total.geocoder_requests += counts.geocoder_requests;
            total.geolocation_requests += counts.geolocation_requests;
            for (protocol, devices) in &counts.protocols {
                *total.protocols.entry(protocol.clone()).or_default() += devices;
            }
            if tenant_id != 0 {
                tenants.push(TenantCounts { tenant_id, counts });
            }
        }
        Report { total, tenants }
    }
}

impl State {
    fn start_day(&mut self) {
        let day = Date::now().millis().div_euclid(86_400_000);
        if self.day != day {
            self.day = day;
            self.stored_today = 0;
            self.device_stored_today.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_by_tenant_and_starts_again() {
        let statistics = Statistics::default();
        statistics.message_received(0);
        statistics.message_received(1);
        statistics.message_stored(1, 10, "osmand");
        statistics.message_stored(1, 10, "osmand");
        statistics.message_stored(2, 20, "gt06");
        assert_eq!(statistics.stored_today(Some(10)), 2);
        assert_eq!(statistics.stored_today(None), 3);

        let report = statistics.collect();
        assert_eq!(report.total.messages_received, 2);
        assert_eq!(report.total.active_devices, 2);
        assert_eq!(report.tenants.len(), 2);
        assert_eq!(report.tenants[0].counts.messages_stored, 2);
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["tenants"][1]["protocols"]["gt06"], 1);
        assert_eq!(json["messagesStored"], 3);

        assert_eq!(statistics.collect().total, Counts::default());
        assert_eq!(statistics.stored_today(None), 3);
    }
}
