// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2016 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0, and from ical4j (https://github.com/ical4j/ical4j), Copyright (c) 2012 Ben Fortuna,
// BSD 3-Clause License. Modified: rewritten in Rust.

//! iCalendar schedules: when geofences, notifications and business hours apply.
//!
//! Times without a zone are UTC, as on a Traccar server that runs in UTC.

mod rule;
mod zone;

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use anyhow::{Context as _, Result, bail};
use chrono::{NaiveDate, NaiveDateTime};
use fleet_core::date::Date;

use rule::{Budget, Rule};
use zone::{Amount, Moment, Precision, Transition, Zone};

/// The events of an iCalendar file.
#[derive(Clone, Debug, PartialEq)]
pub struct Schedule {
    events: Vec<Event>,
}

/// One occurrence of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Period {
    pub start: Date,
    pub end: Date,
}

#[derive(Clone, Debug, PartialEq)]
struct Event {
    start: Moment,
    /// Set when the start names a zone that Java knows. It then also applies to extra dates.
    zone: Option<Zone>,
    length: Amount,
    rules: Vec<Rule>,
    exception_rules: Vec<Rule>,
    extra: Vec<(Moment, Moment)>,
    exceptions: Vec<i64>,
}

impl Schedule {
    pub fn parse(data: &[u8]) -> Result<Self> {
        let text = String::from_utf8_lossy(data);
        let mut lines = unfold(&text).into_iter();
        let root = lines.find_map(|line| Some(Property::parse(&line)).filter(|line| !line.name.is_empty()));
        if !root.is_some_and(|line| line.name.ends_with("BEGIN") && line.value.eq_ignore_ascii_case("VCALENDAR")) {
            bail!("not an iCalendar file");
        }
        let calendar = Component::parse(&mut lines, "VCALENDAR")?;
        let zones = Zones::parse(&calendar)?;
        let events = calendar.children("VEVENT").map(|event| Event::parse(event, &zones)).collect::<Result<_>>()?;
        Ok(Self { events })
    }

    /// Occurrences that contain the moment, or start at it, sorted by start.
    pub fn find_periods(&self, date: Date) -> Result<Vec<Period>> {
        let mut periods = BTreeSet::new();
        let budget = Budget::new();
        for event in &self.events {
            periods.extend(event.periods_at(date.millis().div_euclid(1000), &budget)?);
        }
        let date = Date::from_seconds;
        Ok(periods.into_iter().map(|(start, end)| Period { start: date(start), end: date(end) }).collect())
    }
}

impl Event {
    fn parse(component: &Component, zones: &Zones) -> Result<Self> {
        let property = component.property("DTSTART").context("event has no start")?;
        let start = zones.moment(property, &property.value)?;
        let zone = property.parameter("TZID").and_then(Zone::region);
        let zone = zone.filter(|_| start.precision == Precision::Zoned);
        let length = if let Some(duration) = component.property("DURATION") {
            parse_amount(&duration.value)?
        } else if let Some(end) = component.property("DTEND") {
            start.until(&zones.moment(end, &end.value)?)?
        } else if start.precision == Precision::Day {
            Amount::Calendar { months: 0, days: 1 }
        } else {
            Amount::Exact(0)
        };

        let mut extra = Vec::new();
        for property in component.properties("RDATE") {
            for value in property.value.split(',') {
                extra.push(match value.split_once('/') {
                    Some((start, end)) => {
                        let start = zones.moment(property, start)?;
                        let end = if end.starts_with(['P', '+', '-']) {
                            start.plus_amount(parse_amount(end)?)?
                        } else {
                            zones.moment(property, end)?
                        };
                        (start, end)
                    }
                    None => {
                        let start = zones.moment(property, value)?;
                        let end = start.plus_amount(length)?;
                        (start, end)
                    }
                });
            }
        }
        let mut exceptions = Vec::new();
        for property in component.properties("EXDATE") {
            for value in property.value.split(',') {
                exceptions.push(zones.moment(property, value)?.instant());
            }
        }
        let rules = |name| component.properties(name).map(|rule| Rule::parse(&rule.value)).collect::<Result<_>>();
        Ok(Self { start, zone, length, rules: rules("RRULE")?, exception_rules: rules("EXRULE")?, extra, exceptions })
    }

    /// Start and end in seconds since 1970.
    fn periods_at(&self, instant: i64, budget: &Budget) -> Result<Vec<(i64, i64)>> {
        let now = self.start.like(instant);
        let moment = now.instant();
        let current = |(start, end): &(Moment, Moment)| {
            start.instant() == moment || start.instant() < moment && moment < end.instant()
        };
        let from = now.minus_amount(self.length)?;
        let repeat = |rule: &Rule| -> Result<Vec<(Moment, Moment)>> {
            let dates = rule.dates(&self.start, &from, &now, budget)?.into_iter();
            dates.map(|start| start.plus_amount(self.length).map(|end| (start, end))).collect()
        };

        let mut periods: Vec<_> = self.extra.iter().filter(|period| current(period)).cloned().collect();
        if self.rules.is_empty() {
            periods.extend(Some((self.start.clone(), self.start.plus_amount(self.length)?)).filter(current));
        }
        for rule in &self.rules {
            periods.extend(repeat(rule)?.into_iter().filter(current));
        }
        budget.spend(periods.len().saturating_mul(self.exceptions.len()))?;
        periods.retain(|(start, _)| !self.exceptions.contains(&start.instant()));
        for rule in &self.exception_rules {
            let excluded = repeat(rule)?;
            budget.spend(periods.len().saturating_mul(excluded.len()))?;
            periods.retain(|period| !excluded.contains(period));
        }
        Ok(periods.iter().map(|(start, end)| (self.to_instant(start), self.to_instant(end))).collect())
    }

    fn to_instant(&self, moment: &Moment) -> i64 {
        match &self.zone {
            // Traccar reads the local time again, so of a repeated hour it always means the first.
            Some(zone) if moment.precision == Precision::Zoned => Moment::zoned(moment.local, zone).instant(),
            _ => moment.instant(),
        }
    }
}

/// Time zones by `TZID`.
struct Zones {
    /// Only those that are not in the tz database.
    custom: HashMap<String, Zone>,
}

impl Zones {
    fn parse(calendar: &Component) -> Result<Self> {
        let mut custom = HashMap::new();
        let budget = Budget::new();
        for component in calendar.children("VTIMEZONE") {
            let id = component.property("TZID").map(|id| id.value.clone()).unwrap_or_default();
            if Zone::region(&id).is_none() {
                custom.insert(id, parse_zone(component, &budget)?);
            }
        }
        Ok(Self { custom })
    }

    fn get(&self, id: &str) -> Result<Zone> {
        let custom = self.custom.get(id).cloned();
        let zone = custom.or_else(|| Zone::region(id)).or_else(|| Zone::windows(id));
        zone.with_context(|| format!("Unknown time-zone ID: {id}"))
    }

    /// Java `DateProperty.getDate`.
    fn moment(&self, property: &Property, value: &str) -> Result<Moment> {
        match property.parameter("TZID") {
            Some(id) => {
                let local = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")?;
                Ok(Moment::zoned(local, &self.get(id)?))
            }
            None => parse_moment(value),
        }
    }
}

/// `20250131`, `20250131T100000`, `20250131T100000Z` or `20250131T100000+0530`.
fn parse_moment(value: &str) -> Result<Moment> {
    if let Ok(date) = NaiveDate::parse_from_str(value, "%Y%m%d") {
        return Ok(Moment::day(date.into()));
    }
    let (local, zone) = value.split_at_checked(15).with_context(|| format!("invalid date {value}"))?;
    let local =
        NaiveDateTime::parse_from_str(local, "%Y%m%dT%H%M%S").with_context(|| format!("invalid date {value}"))?;
    match zone {
        "" => Ok(Moment::floating(local)),
        zone => Ok(Moment::with_offset(local, parse_offset(zone)?)),
    }
}

/// `Z`, `+02`, `+0530` or `-050000`, in seconds.
fn parse_offset(text: &str) -> Result<i32> {
    let invalid = || format!("invalid offset {text}");
    if text == "Z" {
        return Ok(0);
    }
    let (sign, digits) = text.split_at_checked(1).with_context(invalid)?;
    let sign = match sign {
        "+" => 1,
        "-" => -1,
        _ => bail!(invalid()),
    };
    if !matches!(digits.len(), 2 | 4 | 6) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        bail!(invalid());
    }
    let part = |i: usize| digits.get(i..i + 2).map_or(Ok(0), str::parse::<i32>);
    Ok(sign * (part(0)? * 3600 + part(2)? * 60 + part(4)?))
}

/// `P1W` and `P2D` count calendar days. Anything with a time counts seconds, 86400 for a day.
fn parse_amount(text: &str) -> Result<Amount> {
    let invalid = || format!("invalid duration {text}");
    let (sign, rest) = match text.as_bytes().first() {
        Some(b'-') => (-1, &text[1..]),
        Some(b'+') => (1, &text[1..]),
        _ => (1, text),
    };
    let rest = rest.strip_prefix('P').with_context(invalid)?;
    let (date, time) = rest.split_once('T').map_or((rest, None), |(date, time)| (date, Some(time)));
    if date.is_empty() && time.is_none_or(str::is_empty) {
        bail!(invalid());
    }
    let read = |text: &str, units: &[(char, i64)]| -> Result<i64> {
        let mut total = 0i64;
        let mut rest = text;
        while !rest.is_empty() {
            let end = rest.find(|c: char| c.is_ascii_uppercase()).with_context(invalid)?;
            let unit = rest[end..].chars().next().with_context(invalid)?;
            let size = units.iter().find(|(name, _)| *name == unit).with_context(invalid)?.1;
            let count = rest[..end].parse::<i64>()?.checked_mul(size).with_context(invalid)?;
            total = total.checked_add(count).with_context(invalid)?;
            rest = &rest[end + 1..];
        }
        Ok(total * sign)
    };
    match time {
        None => Ok(Amount::Calendar { months: 0, days: i32::try_from(read(date, &[('W', 7), ('D', 1)])?)? }),
        Some(time) => {
            let days = read(date, &[('D', 86_400)])?;
            let seconds = read(time, &[('H', 3600), ('M', 60), ('S', 1)])?;
            days.checked_add(seconds).map(Amount::Exact).with_context(invalid)
        }
    }
}

/// Clock changes of a `VTIMEZONE`, up to 2100.
fn parse_zone(component: &Component, budget: &Budget) -> Result<Zone> {
    let end = Moment::floating(NaiveDate::from_ymd_opt(2100, 1, 1).unwrap_or_default().into());
    let mut transitions = Vec::new();
    for observance in component.children.iter().filter(|child| matches!(child.name.as_str(), "STANDARD" | "DAYLIGHT")) {
        let offset = |name| {
            let property = observance.property(name).with_context(|| format!("time zone has no {name}"))?;
            parse_offset(&property.value)
        };
        let (before, after) = (offset("TZOFFSETFROM")?, offset("TZOFFSETTO")?);
        let start = parse_moment(&observance.property("DTSTART").context("time zone has no DTSTART")?.value)?;
        let mut onsets = vec![start.clone()];
        for rule in observance.properties("RRULE") {
            onsets.extend(Rule::parse(&rule.value)?.dates(&start, &start, &end, budget)?);
        }
        for dates in observance.properties("RDATE") {
            onsets.extend(dates.value.split(',').map(parse_moment).collect::<Result<Vec<_>>>()?);
        }
        transitions.extend(onsets.into_iter().map(|onset| Transition { local: onset.local, before, after }));
    }
    transitions.sort_by_key(|transition| transition.local);
    transitions.dedup();
    if transitions.is_empty() {
        bail!("time zone has no rules");
    }
    Ok(Zone::Custom(Arc::new(transitions)))
}

/// A content line, such as `DTSTART;TZID=Asia/Dubai:20250809T120000`.
#[derive(Debug)]
struct Property {
    name: String,
    parameters: Vec<(String, String)>,
    value: String,
}

impl Property {
    fn parse(line: &str) -> Self {
        let mut quoted = false;
        let mut starts = vec![0];
        let mut end = line.len();
        for (i, c) in line.char_indices() {
            match c {
                '"' => quoted = !quoted,
                ';' if !quoted => starts.push(i + 1),
                ':' if !quoted => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        starts.push(end + 1);
        let mut parts = starts.windows(2).map(|range| line.get(range[0]..range[1] - 1).unwrap_or_default());
        let name = parts.next().unwrap_or_default().trim_end().to_ascii_uppercase();
        let parameters = parts.filter_map(|part| part.split_once('='));
        let parameters =
            parameters.map(|(name, value)| (name.to_ascii_uppercase(), value.trim_matches('"').to_owned()));
        Self {
            name,
            parameters: parameters.collect(),
            value: line.get(end + 1..).unwrap_or_default().trim_end().to_owned(),
        }
    }

    fn parameter(&self, name: &str) -> Option<&str> {
        self.parameters.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

#[derive(Debug, Default)]
struct Component {
    name: String,
    properties: Vec<Property>,
    children: Vec<Component>,
}

impl Component {
    /// Reads up to the matching `END`.
    fn parse(lines: &mut impl Iterator<Item = String>, name: &str) -> Result<Self> {
        let root = Self { name: name.to_ascii_uppercase(), ..Self::default() };
        let mut open = vec![root];
        for line in lines {
            let property = Property::parse(&line);
            match property.name.as_str() {
                "" => {}
                "BEGIN" => open.push(Self { name: property.value.to_ascii_uppercase(), ..Self::default() }),
                "END" => {
                    let done = open.pop().filter(|done| property.value.eq_ignore_ascii_case(&done.name));
                    let done = done.with_context(|| format!("unexpected end of {}", property.value))?;
                    match open.last_mut() {
                        Some(parent) => parent.children.push(done),
                        None => return Ok(done),
                    }
                }
                _ => {
                    if let Some(component) = open.last_mut() {
                        component.properties.push(property);
                    }
                }
            }
        }
        bail!("Unexpected end of file")
    }

    fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Component> {
        self.children.iter().filter(move |child| child.name == name)
    }

    fn properties<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Property> {
        self.properties.iter().filter(move |property| property.name == name)
    }

    fn property(&self, name: &str) -> Option<&Property> {
        self.properties.iter().find(|property| property.name == name)
    }
}

/// Joins lines that were folded: a line that starts with a space or a tab continues the one before.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n').map(|line| line.trim_end_matches('\r')) {
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_owned()),
        }
    }
    lines
}
