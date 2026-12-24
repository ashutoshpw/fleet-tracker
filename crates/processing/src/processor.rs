// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Runs a position through Traccar's handlers and finds its events.

use std::sync::Arc;

use fleet_core::config::Config;
use fleet_core::date::Date;
use fleet_core::model::{Attributes, Position};

use crate::computed::ComputedAttributes;
use crate::directory::{Directory, Lookups};
use crate::events::{self, EventRules};
use crate::handlers::{self, HandlerRules};
use crate::model::{Device, Event};
use crate::state::motion::MotionState;
use crate::state::overspeed::OverspeedState;
use crate::state::track::TrackState;

/// Columns of `tc_devices` to store. `None` leaves a group of columns as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceChanges {
    /// `positionid`, for the latest position only.
    pub position_id: Option<i64>,
    pub overspeed: Option<OverspeedColumns>,
    pub motion: Option<MotionColumns>,
}

/// `overspeedstate`, `overspeedtime`, `overspeedgeofenceid`.
#[derive(Clone, Debug, PartialEq)]
pub struct OverspeedColumns {
    pub state: bool,
    pub time: Option<Date>,
    pub geofence_id: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MotionColumns {
    /// `motionstreak`, `motiontime`, `motionlatitude`, `motionlongitude`, with `report.trip.newLogic` on.
    Track {
        streak: bool,
        time: Date,
        latitude: f64,
        longitude: f64,
        /// New `attributes`, only when values that an older Traccar kept there have moved to the columns above.
        attributes: Option<Attributes>,
    },
    /// `motionstreak`, `motionstate`, `motionpositionid`, `motiontime`, `motiondistance`, with it off.
    Flag { streak: bool, state: bool, position_id: i64, time: Option<Date>, distance: f64 },
}

impl DeviceChanges {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Updates a cached device. Do this before the device's next position.
    pub fn apply(&self, device: &mut Device) {
        if let Some(id) = self.position_id {
            device.position_id = id;
        }
        if let Some(overspeed) = &self.overspeed {
            device.overspeed_state = overspeed.state;
            device.overspeed_time = overspeed.time;
            device.overspeed_geofence_id = overspeed.geofence_id;
        }
        match &self.motion {
            Some(MotionColumns::Track { streak, time, latitude, longitude, attributes }) => {
                device.motion_streak = *streak;
                device.motion_time = Some(*time);
                device.motion_latitude = *latitude;
                device.motion_longitude = *longitude;
                if let Some(attributes) = attributes {
                    device.attributes = attributes.clone();
                }
            }
            Some(MotionColumns::Flag { streak, state, position_id, time, distance }) => {
                device.motion_streak = *streak;
                device.motion_state = *state;
                device.motion_position_id = *position_id;
                device.motion_time = *time;
                device.motion_distance = *distance;
            }
            None => {}
        }
    }
}

impl From<OverspeedState> for OverspeedColumns {
    fn from(state: OverspeedState) -> Self {
        Self { state: state.state, time: state.time, geofence_id: state.geofence_id }
    }
}

impl From<MotionState> for MotionColumns {
    fn from(state: MotionState) -> Self {
        Self::Flag {
            streak: state.streak,
            state: state.state,
            position_id: state.position_id,
            time: state.time,
            distance: state.distance,
        }
    }
}

impl MotionColumns {
    pub(crate) fn from_track(state: &TrackState, attributes: Option<Attributes>) -> Self {
        Self::Track {
            streak: state.streak,
            time: state.event_time,
            latitude: state.event_latitude,
            longitude: state.event_longitude,
            attributes,
        }
    }
}

/// Result of the position handlers.
#[derive(Clone, Debug)]
pub struct Handled {
    pub position: Position,
    /// A filtered position is dropped: not stored, not forwarded, no events, not the latest.
    pub filtered: bool,
}

/// Result of the event handlers.
#[derive(Clone, Debug, Default)]
pub struct Analysis {
    /// Whether this is now the device's latest position.
    pub latest: bool,
    pub changes: DeviceChanges,
    /// In Traccar's order. Every one of them is reported together with the new position, even when its
    /// `position_id` names an earlier one.
    pub events: Vec<Event>,
}

/// Everything about one position.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub position: Position,
    pub filtered: bool,
    pub latest: bool,
    pub changes: DeviceChanges,
    pub events: Vec<Event>,
}

/// Runs Traccar's `ProcessingHandler` chain. Share one between all devices.
///
/// The caller hands over the positions of a device one at a time, in order, and applies each result to its cache
/// before the next one.
pub struct Processor {
    directory: Arc<dyn Directory>,
    lookups: Arc<dyn Lookups>,
    computed: Arc<ComputedAttributes>,
    handler_rules: HandlerRules,
    event_rules: EventRules,
}

impl Processor {
    pub fn new(directory: Arc<dyn Directory>, lookups: Arc<dyn Lookups>) -> Self {
        let config: &Config = directory.config();
        let computed = Arc::new(ComputedAttributes::new(config));
        let handler_rules = HandlerRules::new(config);
        let event_rules = EventRules::new(config);
        Self { directory, lookups, computed, handler_rules, event_rules }
    }

    /// The same expression engine, for `/internal/attributes/test`.
    pub fn computed_attributes(&self) -> &Arc<ComputedAttributes> {
        &self.computed
    }

    /// `handle`, then `analyze` when the position was not filtered. Use this when `position.id` is already set.
    pub async fn process(&self, position: Position) -> Outcome {
        let Handled { position, filtered } = self.handle(position).await;
        let Analysis { latest, changes, events } = if filtered { Analysis::default() } else { self.analyze(&position) };
        Outcome { position, filtered, latest, changes, events }
    }

    /// The position handlers, from the early computed attributes to engine hours. Traccar forwards and stores the
    /// position next.
    pub async fn handle(&self, position: Position) -> Handled {
        let chain = handlers::Chain {
            directory: &*self.directory,
            lookups: &*self.lookups,
            computed: &self.computed,
            rules: &self.handler_rules,
        };
        chain.run(position).await
    }

    /// The event handlers. `position.id` must be the stored row's ID, because events and trip state refer to it.
    pub fn analyze(&self, position: &Position) -> Analysis {
        events::analyze(&*self.directory, &self.event_rules, position)
    }
}

const _: () = {
    const fn assert_send<T: Send>() {}
    const fn assert_shared<T: Send + Sync>() {}
    assert_shared::<Processor>();
    assert_send::<Outcome>();
};
