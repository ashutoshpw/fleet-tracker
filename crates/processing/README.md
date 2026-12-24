# fleet-processing

Traccar's position handlers, event handlers and notification rules, without a database or a network connection. The server implements two traits and gets a finished position, its events and the device columns to store.

## Status

The public API below is stable. Build against it.

## Use

```rust
let processor = Processor::new(directory, lookups); // Arc<dyn Directory>, Arc<dyn Lookups>

let handled = processor.handle(position).await;
if handled.filtered {
    return; // drop it, but still acknowledge it
}
let mut position = handled.position;
position.id = next_position_id();          // from the tc_positions sequence
let analysis = processor.analyze(&position);
// 1. Store the position, analysis.changes and analysis.events in one transaction.
// 2. Apply analysis.changes to the cached device. If analysis.latest, update the cached last position.
// 3. For each event: recipients(...), then deliver.
```

- Traccar forwards and stores a position between `handle` and `analyze`. Events and trip state refer to the position by ID, so set `position.id` first. Reserving IDs after `handle` wastes none on filtered positions.
- `Processor::process` does both steps at once, for positions that already have an ID.
- Hand over the positions of one device one at a time, in order. Finish step 2 before the next one.
- `Processor` is `Send + Sync`. Share one.

## Directory

`trait Directory` is synchronous read access to the cache: configuration, tenant server row, devices, groups, geofences, calendars, last positions, and the objects linked to a device. `src/directory.rs` says which `CacheManager` method each one stands for.

- `device(id)` must include every earlier `DeviceChanges`. `DeviceChanges::apply` does that.
- `recent_positions(id)` comes from `history::PositionHistory`. Keep one per device. `history::track_duration` says how much track to load at start.
- `stored_today` serves `filter.dailyLimit`. Return 0 if nothing counts.

## Lookups

`trait Lookups` is async: `address`, `locate`, `speed_limit`, `match_point`. Return in `available()` which ones the configuration turns on; the others are never called. `NoLookups` has none. A failed lookup is logged and the position goes on.

## Results

| Type | Meaning |
| --- | --- |
| `Handled` | position and whether a filter dropped it |
| `Analysis` | `latest`, `changes`, `events` in Traccar's order |
| `DeviceChanges` | exactly the `tc_devices` columns that Traccar updates: `position_id`, overspeed columns, motion columns |
| `Outcome` | all of the above, from `process` |

Every event is forwarded and shown together with the new position, even when `event.position_id` names an earlier one (trip starts and stops do).

## Notifications

`notifications::recipients(&event, Some(&position), directory)` returns a `Delivery { notification, users, notificators }` per matching notification. Call it for every stored event, also those that do not come from a position (device status, sent commands). Event forwarding happens before it and does not depend on it.

When the result is not empty, call `notifications::resolve_address` before sending, and before the position goes to browsers and into the cache. This is `geocoder.onRequest`.

## Buffering

`buffering::Buffering` holds positions for `server.buffering.threshold` milliseconds and releases them in time order. It has no timer: sleep until `next_release()`, then call `release(now)`.

## Computed attributes

`Processor::computed_attributes().test(&attribute, &position, directory)` answers `POST /internal/attributes/test`. `None` means 204.

## Models

`model` has Traccar's objects with its JSON names: `Device`, `Group`, `Geofence`, `Attribute`, `Maintenance`, `Driver`, `Calendar`, `Server`, `User`, `Notification`, `Event`, `QueuedCommand`, `Order`, `Report`. A field named `type` in JSON is `kind` in Rust. Build them with `..Default::default()`. `Geofence::geometry` and `Calendar::schedule` fill themselves on first use.
