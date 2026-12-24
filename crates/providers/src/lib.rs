//! Outside services for Fleet: geocoding, geolocation, speed limits, map matching, SMS, forwarding of positions
//! and events, Inngest events and log shipping. The README lists settings and shows how to use it.
//!
//! Every part has a `from_config` that returns `None` when the feature is off or not fully configured, and logs why.
//! Errors never contain request addresses, because those carry API keys.

pub mod axiom;
pub mod forward;
pub mod geocoder;
pub mod geolocation;
mod http;
pub mod inngest;
mod java;
mod lookups;
pub mod map_matcher;
pub mod sms;
pub mod speed_limit;
#[cfg(test)]
mod testing;
mod tls;

pub use lookups::Providers;
