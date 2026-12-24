//! Traccar's `MotionEventHandlerTest`, `OverspeedEventHandlerTest` and `NewMotionProcessorTest`, and more.

mod common;

use common::time;
use fleet_core::date::Date;
use fleet_core::model::Position;
use fleet_core::util::geo::longitude_delta;
use fleet_processing::model::{CompactPosition, Event};
use fleet_processing::state::motion::{MotionState, TripsConfig};
use fleet_processing::state::overspeed::{OverspeedState, SpeedRule};
use fleet_processing::state::track::{TrackConfig, TrackState};

// Movement flag

const TRIPS: TripsConfig = TripsConfig {
    minimal_trip_distance: 500.0,
    minimal_trip_duration: 300_000,
    minimal_parking_duration: 300_000,
    minimal_no_data_duration: 0,
    use_ignition: false,
    ignore_odometer: false,
};

fn moving_at(text: &str, motion: bool, distance: f64, ignition: Option<bool>) -> Position {
    let mut position = Position::default();
    position.set_time(time(text));
    position.set(Position::KEY_MOTION, motion);
    position.set(Position::KEY_TOTAL_DISTANCE, distance);
    position.set(Position::KEY_IGNITION, ignition);
    position
}

fn step(state: &mut MotionState, position: &Position, config: &TripsConfig) -> Option<Event> {
    state.update(None, position, position.get_bool(Position::KEY_MOTION), config);
    state.event.clone()
}

#[track_caller]
fn verify(state: &MotionState, moving: bool, distance: f64) {
    assert_eq!(state.state, moving);
    assert!((state.distance - distance).abs() < 0.1, "{}", state.distance);
}

#[test]
fn motion_with_position() {
    let mut state = MotionState::default();
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:00:00", false, 0.0, None), &TRIPS), None);
    verify(&state, false, 0.0);
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:02:00", true, 100.0, None), &TRIPS), None);
    verify(&state, true, 100.0);
    let event = step(&mut state, &moving_at("2017-01-01 00:02:00", true, 700.0, None), &TRIPS).unwrap();
    assert_eq!(event.kind, Event::TYPE_DEVICE_MOVING);
    verify(&state, true, 0.0);
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:03:00", false, 700.0, None), &TRIPS), None);
    verify(&state, false, 700.0);
    let event = step(&mut state, &moving_at("2017-01-01 00:10:00", false, 700.0, None), &TRIPS).unwrap();
    assert_eq!(event.kind, Event::TYPE_DEVICE_STOPPED);
    assert_eq!(event.event_time, Some(time("2017-01-01 00:03:00")));
    verify(&state, false, 0.0);
}

#[test]
fn motion_fluctuation() {
    let mut state = MotionState::default();
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:00:00", false, 0.0, None), &TRIPS), None);
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:02:00", true, 100.0, None), &TRIPS), None);
    let event = step(&mut state, &moving_at("2017-01-01 00:02:00", true, 700.0, None), &TRIPS).unwrap();
    assert_eq!(event.kind, Event::TYPE_DEVICE_MOVING);
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:03:00", false, 700.0, None), &TRIPS), None);
    verify(&state, false, 700.0);
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:04:00", true, 1000.0, None), &TRIPS), None);
    verify(&state, true, 0.0);
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:06:00", true, 2000.0, None), &TRIPS), None);
    verify(&state, true, 0.0);
}

#[test]
fn motion_starts_by_duration_alone() {
    let mut state = MotionState::default();
    step(&mut state, &moving_at("2017-01-01 00:00:00", true, 0.0, None), &TRIPS);
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:04:59", true, 10.0, None), &TRIPS), None);
    let event = step(&mut state, &moving_at("2017-01-01 00:05:00", true, 10.0, None), &TRIPS).unwrap();
    assert_eq!(event.kind, Event::TYPE_DEVICE_MOVING);
}

#[test]
fn stop_with_position_ignition() {
    let config = TripsConfig { use_ignition: true, ..TRIPS };
    let mut state = MotionState { streak: true, state: true, ..Default::default() };
    assert_eq!(step(&mut state, &moving_at("2017-01-01 00:00:00", false, 100.0, Some(true)), &config), None);
    verify(&state, false, 100.0);
    let event = step(&mut state, &moving_at("2017-01-01 00:02:00", false, 100.0, Some(false)), &config).unwrap();
    assert_eq!(event.kind, Event::TYPE_DEVICE_STOPPED);
    verify(&state, false, 0.0);
}

#[test]
fn stop_with_gap_and_double_gap() {
    let config = TripsConfig { minimal_no_data_duration: 600_000, ..TRIPS };
    let mut state = MotionState { streak: true, state: true, ..Default::default() };
    let first = moving_at("2017-01-01 00:00:00", false, 100.0, None);
    state.update(None, &first, false, &config);
    assert_eq!(state.event, None);
    let second = moving_at("2017-01-01 00:10:00", false, 100.0, None);
    state.update(Some(&first), &second, false, &config);
    let event = state.event.clone().unwrap();
    assert_eq!(event.kind, Event::TYPE_DEVICE_STOPPED);
    assert_eq!(event.event_time, first.device_time);
    let third = moving_at("2017-01-01 00:20:00", false, 100.0, None);
    state.update(Some(&second), &third, false, &config);
    assert_eq!(state.event, None);
}

// Overspeed

fn speeding(text: &str, speed: f64) -> Position {
    let mut position = Position::default();
    position.set_time(time(text));
    position.speed = speed;
    position
}

#[test]
fn overspeed_with_position() {
    for geofence_id in [0, 1] {
        let rule = SpeedRule { limit: 40.0, multiplier: 1.0, minimal_duration: 15_000, geofence_id };
        let mut state = OverspeedState::default();
        state.update(&speeding("2017-01-01 00:00:00", 50.0), &rule);
        assert_eq!(state.event, None);
        assert_eq!((state.state, state.geofence_id), (true, geofence_id));
        state.update(&speeding("2017-01-01 00:00:10", 55.0), &rule);
        assert_eq!(state.event, None);
        state.update(&speeding("2017-01-01 00:00:20", 55.0), &rule);
        let event = state.event.clone().unwrap();
        assert_eq!(event.kind, Event::TYPE_DEVICE_OVERSPEED);
        assert_eq!(event.get_f64("speed"), 55.0);
        assert_eq!(event.get_f64("speedLimit"), 40.0);
        assert_eq!(event.geofence_id, geofence_id);
        assert_eq!((state.state, state.geofence_id), (true, 0));
        state.update(&speeding("2017-01-01 00:00:30", 55.0), &rule);
        assert_eq!(state.event, None);
        assert_eq!((state.state, state.geofence_id), (true, 0));
        state.update(&speeding("2017-01-01 00:00:30", 30.0), &rule);
        assert_eq!(state.event, None);
        assert_eq!((state.state, state.geofence_id), (false, 0));
    }
}

#[test]
fn overspeed_without_duration_reports_at_once() {
    let rule = SpeedRule { limit: 40.0, multiplier: 1.1, minimal_duration: 0, geofence_id: 0 };
    let mut state = OverspeedState::default();
    state.update(&speeding("2017-01-01 00:00:00", 43.9), &rule);
    assert!(!state.changed && state.event.is_none());
    state.update(&speeding("2017-01-01 00:00:10", 44.1), &rule);
    assert!(state.event.is_some());
}

#[test]
fn overspeed_ends_when_the_limit_goes() {
    let rule = SpeedRule { limit: 0.0, multiplier: 1.0, minimal_duration: 0, geofence_id: 0 };
    let mut state = OverspeedState { state: true, time: Some(Date::new(0)), ..Default::default() };
    state.update(&speeding("2017-01-01 00:00:00", 500.0), &rule);
    assert!(state.changed && !state.state && state.time.is_none() && state.event.is_none());
}

// Track

const TRACK: TrackConfig =
    TrackConfig { min_distance: 500.0, min_duration: 300_000, stop_gap: i64::MAX, use_ignition: false };

/// A place on the equator, some metres east of longitude 0.
fn at(text: &str, metres: f64) -> Position {
    let mut position = Position::default();
    position.set_time(time(text));
    position.longitude = longitude_delta(metres, 0.0);
    position.device_id = 1;
    position
}

fn track(positions: &[Position]) -> Vec<CompactPosition> {
    positions.iter().map(CompactPosition::from).collect()
}

/// A state whose current trip or stop began at the first position.
fn state(streak: bool, track: &[CompactPosition]) -> TrackState {
    TrackState { changed: false, ..TrackState::starting_at(streak, &track[0]) }
}

fn kinds(state: &TrackState) -> Vec<&str> {
    common::kinds(&state.events)
}

const MOVING: &str = Event::TYPE_DEVICE_MOVING;
const STOPPED: &str = Event::TYPE_DEVICE_STOPPED;

#[test]
fn track_motion_detected() {
    let track =
        track(&[at("2017-01-01 00:00:00", 0.0), at("2017-01-01 00:02:00", 0.0), at("2017-01-01 00:04:00", 0.0)]);
    let mut state = state(false, &track);
    state.update(&at("2017-01-01 00:05:00", 600.0), &track, &TRACK);
    assert!(state.streak);
    assert_eq!(kinds(&state), [MOVING]);
}

#[test]
fn track_stop_detected() {
    let track =
        track(&[at("2017-01-01 00:00:00", 0.0), at("2017-01-01 00:02:00", 100.0), at("2017-01-01 00:04:00", 100.0)]);
    let mut state = state(true, &track);
    state.update(&at("2017-01-01 00:06:00", 100.0), &track, &TRACK);
    assert_eq!(kinds(&state), [STOPPED]);
    assert!(!state.streak);
}

#[test]
fn track_no_stop_before_duration() {
    let track = track(&[at("2017-01-01 00:00:00", 0.0), at("2017-01-01 00:01:00", 100.0)]);
    let mut state = state(true, &track);
    state.update(&at("2017-01-01 00:02:00", 100.0), &track, &TRACK);
    assert!(state.events.is_empty() && state.streak && !state.changed);
}

#[test]
fn track_no_event_when_already_moving() {
    let track = track(&[at("2017-01-01 00:00:00", 0.0), at("2017-01-01 00:02:00", 0.0)]);
    let mut state = state(true, &track);
    state.update(&at("2017-01-01 00:03:00", 600.0), &track, &TRACK);
    assert!(state.events.is_empty() && state.streak);
}

#[test]
fn track_motion_with_fast_average_speed() {
    let track = track(&[at("2017-01-01 00:00:00", 0.0)]);
    let mut state = state(false, &track);
    state.update(&at("2017-01-01 00:10:00", 1200.0), &track, &TRACK);
    assert!(state.streak);
    assert_eq!(kinds(&state), [MOVING]);
}

#[test]
fn track_gaps() {
    let config = TrackConfig { stop_gap: 3_600_000, ..TRACK };
    let track = track(&[at("2017-01-01 00:00:00", 0.0)]);
    for (streak, metres, expected) in [
        (true, 13_000.0, vec![STOPPED, MOVING, STOPPED]),
        (false, 13_000.0, vec![MOVING, STOPPED]),
        (true, 100.0, vec![STOPPED]),
    ] {
        let mut state = state(streak, &track);
        let mut current = at("2017-01-01 02:00:00", metres);
        current.set(Position::KEY_DISTANCE, metres);
        state.update(&current, &track, &config);
        assert_eq!(kinds(&state), expected);
        assert!(!state.streak);
    }
}

#[test]
fn track_trip_start_backtrack() {
    let departure = at("2017-01-01 00:02:00", 0.0);
    let track = track(&[
        at("2017-01-01 00:00:00", 0.0),
        at("2017-01-01 00:01:00", 0.0),
        departure.clone(),
        at("2017-01-01 00:03:00", 120.0),
        at("2017-01-01 00:04:00", 300.0),
    ]);
    let mut state = state(false, &track);
    state.update(&at("2017-01-01 00:05:00", 600.0), &track, &TRACK);
    assert!(state.streak);
    assert_eq!(kinds(&state), [MOVING]);
    assert_eq!(state.events[0].event_time, departure.fix_time);
}

#[test]
fn track_stop_backtrack_ignores_sub_second_leg() {
    let arrival = at("2017-01-01 00:01:00", 1000.0);
    let periodic = at("2017-01-01 00:36:00", 1000.0);
    let mut current = at("2017-01-01 00:36:00", 1003.0);
    current.set_time(periodic.fix_time.unwrap().plus_millis(10));
    let config = TrackConfig { min_distance: 200.0, min_duration: 180_000, ..TRACK };
    let start = CompactPosition::from(&at("2016-12-31 23:50:00", 0.0));
    let mut state = TrackState::starting_at(true, &start);
    state.update(&current, &track(&[arrival.clone(), periodic]), &config);
    assert!(!state.streak);
    assert_eq!(kinds(&state), [STOPPED]);
    assert_eq!(state.events[0].event_time, arrival.fix_time);
}

#[test]
fn track_events_are_chronological() {
    let config = TrackConfig { min_distance: 200.0, min_duration: 180_000, stop_gap: 3_600_000, ..TRACK };
    let metres = [0.0, 0.0, 0.0, 100.0, 220.0, 0.0, 60.0, 320.0];
    let input: Vec<Position> =
        metres.iter().enumerate().map(|(minute, metres)| at(&format!("2017-01-01 00:0{minute}:00"), *metres)).collect();
    let mut state = TrackState::starting_at(false, &CompactPosition::from(&input[0]));
    let mut history = fleet_processing::history::PositionHistory::default();
    let mut events = Vec::new();
    for current in &input {
        state.update(current, &history.track(), &config);
        events.append(&mut state.events);
        history.update(current.clone().into(), Some(config.min_duration));
    }
    assert_eq!(common::kinds(&events), [MOVING, STOPPED, MOVING]);
    let times: Vec<_> = events.iter().map(|event| event.event_time).collect();
    assert_eq!(times, [input[2].fix_time, input[5].fix_time, input[6].fix_time]);
}

#[test]
fn track_motion_detected_with_ignition() {
    let config = TrackConfig { use_ignition: true, ..TRACK };
    let track = track(&[at("2017-01-01 00:00:00", 0.0)]);
    let mut state = state(false, &track);
    let mut current = at("2017-01-01 00:01:00", 0.0);
    current.set(Position::KEY_IGNITION, true);
    state.update(&current, &track, &config);
    assert!(state.streak);
    assert_eq!(kinds(&state), [MOVING]);
    assert_eq!(state.events[0].event_time, current.fix_time);

    // The same again changes nothing, and switching off ends the trip at once.
    state.update(&current, &track, &config);
    assert!(state.events.is_empty());
    current.set(Position::KEY_IGNITION, false);
    state.update(&current, &track, &config);
    assert_eq!(kinds(&state), [STOPPED]);
}

#[test]
fn track_without_history_waits() {
    let mut state = TrackState::starting_at(false, &CompactPosition::from(&at("2017-01-01 00:00:00", 0.0)));
    state.update(&at("2017-01-01 00:10:00", 5000.0), &[], &TRACK);
    assert!(state.events.is_empty());
}
