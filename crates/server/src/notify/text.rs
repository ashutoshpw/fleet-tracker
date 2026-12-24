// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust; only the one-line text, which is what browsers show.

//! The message of an event in the language, units and time zone of a user.
//!
//! `texts/digests.json` holds the `$digest` line of Traccar's notification templates, and `texts/alarms.json` the
//! names of alarms from its web app. Other channels are formatted by `packages/jobs`.

use std::collections::HashMap;
use std::sync::LazyLock;

use anyhow::{Result, bail};
use fleet_core::date::{Date, DateFormat, TimeZone};
use fleet_core::model::Position;
use fleet_processing::model::{Device, Driver, Event, Geofence, Maintenance, Server, User};

type Texts = HashMap<String, HashMap<String, String>>;

const DEFAULT_LANGUAGE: &str = "en";

fn read(text: &str) -> Texts {
    serde_json::from_str(text).unwrap_or_default()
}

static DIGESTS: LazyLock<Texts> = LazyLock::new(|| read(include_str!("../../texts/digests.json")));
static ALARMS: LazyLock<Texts> = LazyLock::new(|| read(include_str!("../../texts/alarms.json")));

/// Everything that a text may mention.
pub struct Subject<'a> {
    pub server: Option<&'a Server>,
    pub device: &'a Device,
    pub event: &'a Event,
    pub position: Option<&'a Position>,
    pub geofence: Option<&'a Geofence>,
    pub maintenance: Option<&'a Maintenance>,
    pub driver: Option<&'a Driver>,
}

/// Java `UserUtil.lookupStringAttribute`: the user's choice, unless the server forces its own.
fn preference(server: Option<&Server>, user: &User, key: &str) -> Option<String> {
    let own = user.get_string(key);
    let common = server.and_then(|server| server.get_string(key));
    if server.is_some_and(|server| server.force_settings) { common.or(own) } else { own.or(common) }
}

pub fn digest(subject: &Subject<'_>, user: &User) -> Result<String> {
    let language = preference(subject.server, user, "language").unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned());
    if language.is_empty() || !language.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        bail!("Invalid language");
    }
    let find = |language: &str| DIGESTS.get(language)?.get(&subject.event.kind);
    let Some(template) = find(&language).or_else(|| find(DEFAULT_LANGUAGE)) else {
        return Ok(subject.event.kind.clone());
    };
    // Units are compared with words of the template's own language, which goes wrong in Greek.
    let template_language = if find(&language).is_some() { &language } else { DEFAULT_LANGUAGE };
    let zone = preference(subject.server, user, "timezone").map_or(TimeZone::UTC, |name| TimeZone::get(&name));
    let words = Words {
        subject,
        zone,
        speed: speed_text(subject, user, template_language),
        alarm: alarm_name(subject.event, &language),
    };
    Ok(words.fill(template))
}

fn speed_text(subject: &Subject<'_>, user: &User, language: &str) -> Option<String> {
    let speed = subject.position?.speed;
    let unit = preference(subject.server, user, "speedUnit").unwrap_or_else(|| "kn".to_owned());
    Some(match (unit.as_str(), language) {
        ("kmh", "ru") => format!("{:.1} км/ч", speed * 1.852),
        ("kmh", language) if language != "el" => format!("{:.1} km/h", speed * 1.852),
        ("mph", language) if language != "el" => format!("{:.1} mph", speed * 1.15078),
        _ => format!("{speed:.1} kn"),
    })
}

fn alarm_name(event: &Event, language: &str) -> Option<String> {
    let alarm = event.get_string(Position::KEY_ALARM)?;
    let mut letters = alarm.chars();
    let key = format!("alarm{}{}", letters.next()?.to_uppercase(), letters.as_str());
    ALARMS.get(language).or_else(|| ALARMS.get(DEFAULT_LANGUAGE))?.get(&key).cloned()
}

struct Words<'a> {
    subject: &'a Subject<'a>,
    zone: TimeZone,
    speed: Option<String>,
    alarm: Option<String>,
}

const GEOFENCE_CONDITION: (&str, &str) = ("#{if}($geofence)", "#{else}#{end}");

impl Words<'_> {
    fn fill(&self, template: &str) -> String {
        let (start, end) = GEOFENCE_CONDITION;
        let template = match template.split_once(start).and_then(|(a, rest)| Some((a, rest.split_once(end)?))) {
            Some((before, (_, after))) if self.subject.geofence.is_none() => format!("{before}{after}"),
            Some((before, (inside, after))) => format!("{before}{inside}{after}"),
            None => template.to_owned(),
        };
        let mut out = String::with_capacity(template.len() + 64);
        let mut rest = template.as_str();
        while let Some(position) = rest.find('$') {
            out.push_str(&rest[..position]);
            rest = &rest[position..];
            let length = reference_length(rest);
            let (reference, after) = rest.split_at(length);
            // Velocity leaves a reference without a value in the text.
            out.push_str(&self.value(reference).unwrap_or_else(|| reference.to_owned()));
            rest = after;
        }
        out.push_str(rest);
        out
    }

    fn value(&self, reference: &str) -> Option<String> {
        let Subject { device, event, position, geofence, maintenance, driver, .. } = self.subject;
        match reference {
            "$device.name" => return device.name.clone(),
            "$geofence.name" => return (*geofence)?.name.clone(),
            "$maintenance.name" => return (*maintenance)?.name.clone(),
            "$alarmName" => return self.alarm.clone(),
            "$speedString" => return self.speed.clone(),
            "$driverName" => {
                return match driver {
                    Some(driver) => driver.name.clone(),
                    None => event.get_string(Position::KEY_DRIVER_UNIQUE_ID),
                };
            }
            _ => {}
        }
        let argument = reference.split('\'').nth(1)?;
        if reference.starts_with("$event.getString(") {
            event.get_string(argument)
        } else if reference.starts_with("$position.getString(") {
            (*position)?.get_string(argument)
        } else if reference.starts_with("$dateTool.format(") {
            let date = if reference.contains("$lastUpdate") {
                Date::new(event.get_i64("lastUpdate"))
            } else {
                event.event_time?
            };
            Some(DateFormat::new(argument).with_zone(self.zone).format(date))
        } else {
            None
        }
    }
}

/// Length of the reference that a text begins with, such as `$device.name` or `$event.getString('file')`.
fn reference_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut end = 1;
    while let Some(&byte) = bytes.get(end) {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' => end += 1,
            // A dot belongs to the reference only when a name follows.
            b'.' if bytes.get(end + 1).is_some_and(u8::is_ascii_alphabetic) => end += 1,
            b'(' => return text.find(')').map_or(text.len(), |close| close + 1),
            _ => break,
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject<'a>(device: &'a Device, event: &'a Event, position: &'a Position) -> Subject<'a> {
        Subject {
            server: None,
            device,
            event,
            position: Some(position),
            geofence: None,
            maintenance: None,
            driver: None,
        }
    }

    #[test]
    fn writes_texts_like_the_templates() {
        let device = Device { name: Some("Car".to_owned()), ..Device::default() };
        let position = Position { speed: 50.0, ..Position::default() };
        let mut event = Event { kind: "alarm".to_owned(), event_time: Some(Date::new(0)), ..Event::default() };
        event.set("alarm", "hardBraking");
        let mut user = User::default();
        let text = digest(&subject(&device, &event, &position), &user).unwrap();
        assert_eq!(text, "Car alarm: Hard Braking at 1970-01-01 00:00:00");

        event.kind = "deviceOverspeed".to_owned();
        user.set("speedUnit", "kmh");
        user.set("language", "de");
        user.set("timezone", "Asia/Kolkata");
        let geofence = Geofence { name: Some("Depot".to_owned()), ..Geofence::default() };
        let mut inside = subject(&device, &event, &position);
        let expected = " am 01.01.1970 um 05:30:00 Uhr &uuml;berschritten";
        assert_eq!(digest(&inside, &user).unwrap(), format!("Car hat die Geschwindigkeit 92.6 km/h{expected}"));
        inside.geofence = Some(&geofence);
        assert_eq!(
            digest(&inside, &user).unwrap(),
            format!("Car hat die Geschwindigkeit 92.6 km/h in Depot{expected}")
        );

        event.kind = "commandResult".to_owned();
        user.set("language", "xx");
        let text = digest(&subject(&device, &event, &position), &user).unwrap();
        assert_eq!(text, "Car command result received: $position.getString('result') at 1970-01-01 05:30:00");
        event.kind = "other".to_owned();
        assert_eq!(digest(&subject(&device, &event, &position), &user).unwrap(), "other");
        user.set("language", "../x");
        assert!(digest(&subject(&device, &event, &position), &user).is_err());
    }

    #[test]
    fn every_template_uses_known_words_only() {
        let device = Device { name: Some("D".to_owned()), ..Device::default() };
        let mut position = Position::default();
        position.set("result", "OK");
        let mut event = Event { event_time: Some(Date::new(0)), ..Event::default() };
        for (key, value) in [("alarm", "sos"), ("media", "image"), ("file", "a.jpg"), ("driverUniqueId", "1")] {
            event.set(key, value);
        }
        let geofence = Geofence { name: Some("G".to_owned()), ..Geofence::default() };
        let maintenance = Maintenance { name: Some("M".to_owned()), ..Maintenance::default() };
        for (language, texts) in &*DIGESTS {
            assert_eq!(texts.len(), 23, "{language}");
            for kind in texts.keys() {
                event.kind = kind.clone();
                let mut subject = subject(&device, &event, &position);
                (subject.geofence, subject.maintenance) = (Some(&geofence), Some(&maintenance));
                let mut user = User::default();
                user.set("language", language);
                let text = digest(&subject, &user).unwrap();
                assert!(!text.contains(['$', '#']), "{language} {kind}: {text}");
            }
        }
    }
}
