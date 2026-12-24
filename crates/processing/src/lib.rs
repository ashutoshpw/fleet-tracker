//! Position processing and event detection for Fleet, ported from Traccar. The README shows how to use it.

pub mod buffering;
pub mod calendar;
pub mod computed;
pub mod directory;
mod events;
pub mod geofence;
mod handlers;
pub mod helper;
pub mod history;
mod java_order;
pub mod model;
pub mod notifications;
mod processor;
pub mod settings;
pub mod state;

pub use computed::ComputedAttributes;
pub use directory::{Available, Directory, Location, Lookups, NoLookups};
pub use handlers::{GPS_EPOCH, adjust_rollover};
pub use processor::{Analysis, DeviceChanges, Handled, MotionColumns, Outcome, OverspeedColumns, Processor};
