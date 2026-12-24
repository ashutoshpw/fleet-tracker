// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Dates in milliseconds, time zones and calendars that behave like Java's.

use std::fmt;

use anyhow::{Context as _, Result, bail};
use chrono::{
    DateTime, Datelike, LocalResult, NaiveDate, NaiveDateTime, Offset, TimeDelta, TimeZone as _, Timelike, Utc,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Lets tests stop the clock on their own thread, because some decoders fill in today's date.
pub mod clock {
    use std::cell::Cell;

    thread_local!(static FIXED: Cell<Option<i64>> = const { Cell::new(None) });

    pub fn set_fixed(millis: Option<i64>) {
        FIXED.set(millis);
    }

    pub(super) fn fixed() -> Option<i64> {
        FIXED.get()
    }
}

/// Milliseconds since 1970, like `java.util.Date`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date(i64);

impl Date {
    /// Java `new Date(millis)`.
    pub const fn new(millis: i64) -> Self {
        Self(millis)
    }

    pub fn from_seconds(seconds: i64) -> Self {
        Self(seconds.wrapping_mul(1000))
    }

    pub fn now() -> Self {
        Self(clock::fixed().unwrap_or_else(|| Utc::now().timestamp_millis()))
    }

    /// Java `getTime()`.
    pub const fn millis(self) -> i64 {
        self.0
    }

    pub fn plus_millis(self, millis: i64) -> Self {
        Self(self.0.wrapping_add(millis))
    }

    pub fn to_utc(self) -> DateTime<Utc> {
        DateTime::from_timestamp_millis(self.0).unwrap_or_default()
    }

    /// Java `DateUtil.parseDate`: ISO 8601 with an offset, such as `2024-01-02T03:04:05Z`.
    pub fn parse_iso(text: &str) -> Result<Self> {
        let text = text.split('[').next().unwrap_or(text);
        for format in ["%Y-%m-%dT%H:%M:%S%.f%#z", "%Y-%m-%dT%H:%M%#z"] {
            if let Ok(date) = DateTime::parse_from_str(text, format) {
                return Ok(Self(date.timestamp_millis()));
            }
        }
        bail!("invalid date: {text}")
    }

    /// `2024-01-02T03:04:05.000+00:00`, the form Traccar's API uses.
    pub fn to_iso(self) -> String {
        self.to_utc().format("%Y-%m-%dT%H:%M:%S%.3f+00:00").to_string()
    }

    /// Java `DateUtil.correctDay`: moves a guessed date by one day when that brings it closer to now.
    pub fn correct_day(self) -> Self {
        self.correct(Self::now(), |date, amount| date.checked_add_signed(TimeDelta::days(amount as i64)))
    }

    /// Java `DateUtil.correctYear`.
    pub fn correct_year(self) -> Self {
        self.correct(Self::now(), |date, amount| {
            let year = date.year() + amount;
            date.with_year(year).or_else(|| date.with_day(28)?.with_year(year))
        })
    }

    fn correct(self, now: Self, add: impl Fn(NaiveDateTime, i32) -> Option<NaiveDateTime>) -> Self {
        let shift = |amount| {
            add(self.to_utc().naive_utc(), amount).map_or(self, |date| Self(date.and_utc().timestamp_millis()))
        };
        if self > now {
            let previous = shift(-1);
            if now.0 - previous.0 < self.0 - now.0 {
                return previous;
            }
        } else if self < now {
            let next = shift(1);
            if next.0 - now.0 < now.0 - self.0 {
                return next;
            }
        }
        self
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_iso())
    }
}

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_iso())
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse_iso(&String::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimeZone {
    /// Seconds east of UTC.
    Fixed(i32),
    Region(chrono_tz::Tz),
}

impl TimeZone {
    pub const UTC: TimeZone = TimeZone::Fixed(0);

    /// Java `TimeZone.getTimeZone`: region names and `GMT+8`, `GMT+08:00`, `GMT-0530`. Unknown names mean GMT.
    pub fn get(id: &str) -> Self {
        if let Some(offset) = id.strip_prefix("GMT").and_then(parse_offset) {
            return Self::Fixed(offset);
        }
        match id {
            "UTC" | "GMT" | "Z" => Self::UTC,
            _ => id.parse().map_or(Self::UTC, Self::Region),
        }
    }

    pub fn from_seconds(seconds: i32) -> Self {
        Self::Fixed(seconds)
    }

    /// Offset from UTC at a moment, in seconds.
    pub fn offset_at(self, date: Date) -> i32 {
        match self {
            Self::Fixed(offset) => offset,
            Self::Region(zone) => zone.offset_from_utc_datetime(&date.to_utc().naive_utc()).fix().local_minus_utc(),
        }
    }

    /// Offset without daylight saving, in milliseconds. Java `getRawOffset()`.
    pub fn raw_offset(self) -> i32 {
        match self {
            Self::Fixed(offset) => offset * 1000,
            Self::Region(zone) => {
                use chrono_tz::OffsetComponents;
                let now = Date::now().to_utc().naive_utc();
                zone.offset_from_utc_datetime(&now).base_utc_offset().num_milliseconds() as i32
            }
        }
    }

    fn local(self, date: Date) -> NaiveDateTime {
        let offset = TimeDelta::seconds(self.offset_at(date) as i64);
        date.to_utc().naive_utc().checked_add_signed(offset).unwrap_or_default()
    }

    /// The moment of a local time. In a clock change, the earlier offset wins, as in Java.
    fn resolve(self, local: NaiveDateTime) -> Date {
        let offset = match self {
            Self::Fixed(offset) => offset as i64,
            Self::Region(zone) => match zone.offset_from_local_datetime(&local) {
                LocalResult::Single(offset) => offset.fix().local_minus_utc() as i64,
                LocalResult::Ambiguous(_, standard) => standard.fix().local_minus_utc() as i64,
                LocalResult::None => {
                    let before = local - TimeDelta::hours(3);
                    zone.offset_from_local_datetime(&before).earliest().map_or(0, |o| o.fix().local_minus_utc() as i64)
                }
            },
        };
        Date(local.and_utc().timestamp_millis().wrapping_sub(offset * 1000))
    }
}

fn parse_offset(text: &str) -> Option<i32> {
    let (sign, digits) = match text.split_at_checked(1)? {
        ("+", rest) => (1, rest),
        ("-", rest) => (-1, rest),
        _ => return None,
    };
    let (hours, minutes) = match digits.split_once(':') {
        Some((hours, minutes)) if minutes.len() == 2 => (hours, minutes),
        Some(_) => return None,
        None if digits.len() <= 2 => (digits, "0"),
        None => digits.split_at_checked(digits.len() - 2)?,
    };
    let (hours, minutes): (i32, i32) = (hours.parse().ok()?, minutes.parse().ok()?);
    (hours <= 23 && minutes <= 59).then_some(sign * (hours * 3600 + minutes * 60))
}

/// Builds a date from fields. Values outside their range roll over, like Java's lenient calendar.
#[derive(Clone, Debug)]
pub struct DateBuilder {
    zone: TimeZone,
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
    millis: i32,
}

impl Default for DateBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl DateBuilder {
    pub fn new() -> Self {
        Self::with_zone(TimeZone::UTC)
    }

    pub fn with_zone(zone: TimeZone) -> Self {
        Self::from_date_in(Date::new(0), zone)
    }

    pub fn from_date(date: Date) -> Self {
        Self::from_date_in(date, TimeZone::UTC)
    }

    pub fn from_date_in(date: Date, zone: TimeZone) -> Self {
        let local = zone.local(date);
        Self {
            zone,
            year: local.year(),
            month: local.month0() as i32,
            day: local.day() as i32,
            hour: local.hour() as i32,
            minute: local.minute() as i32,
            second: local.second() as i32,
            millis: local.and_utc().timestamp_subsec_millis() as i32,
        }
    }

    /// A year below 100 means 2000 and later.
    pub fn set_year(mut self, year: i32) -> Self {
        self.year = if year < 100 { year + 2000 } else { year };
        self
    }

    /// 1 to 12.
    pub fn set_month(mut self, month: i32) -> Self {
        self.month = month - 1;
        self
    }

    pub fn set_day(mut self, day: i32) -> Self {
        self.day = day;
        self
    }

    pub fn set_date(self, year: i32, month: i32, day: i32) -> Self {
        self.set_year(year).set_month(month).set_day(day)
    }

    pub fn set_date_reverse(self, day: i32, month: i32, year: i32) -> Self {
        self.set_date(year, month, day)
    }

    pub fn set_current_date(self) -> Self {
        let now = self.zone.local(Date::now());
        self.set_date(now.year(), now.month() as i32, now.day() as i32)
    }

    pub fn set_hour(mut self, hour: i32) -> Self {
        self.hour = hour;
        self
    }

    pub fn set_minute(mut self, minute: i32) -> Self {
        self.minute = minute;
        self
    }

    pub fn add_minute(self, minute: i32) -> Self {
        self.add_millis(minute as i64 * 60_000)
    }

    pub fn set_second(mut self, second: i32) -> Self {
        self.second = second;
        self
    }

    pub fn add_seconds(self, seconds: i64) -> Self {
        self.add_millis(seconds.wrapping_mul(1000))
    }

    pub fn set_millis(mut self, millis: i32) -> Self {
        self.millis = millis;
        self
    }

    pub fn add_millis(self, millis: i64) -> Self {
        Self::from_date_in(self.get_date().plus_millis(millis), self.zone)
    }

    pub fn set_time(self, hour: i32, minute: i32, second: i32) -> Self {
        self.set_hour(hour).set_minute(minute).set_second(second)
    }

    pub fn set_time_reverse(self, second: i32, minute: i32, hour: i32) -> Self {
        self.set_time(hour, minute, second)
    }

    pub fn set_time_millis(self, hour: i32, minute: i32, second: i32, millis: i32) -> Self {
        self.set_time(hour, minute, second).set_millis(millis)
    }

    pub fn get_date(&self) -> Date {
        let year = self.year.wrapping_add(self.month.div_euclid(12));
        let month = self.month.rem_euclid(12) as u32 + 1;
        let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else { return Date::new(0) };
        let millis = (self.day as i64 - 1) * 86_400_000
            + self.hour as i64 * 3_600_000
            + self.minute as i64 * 60_000
            + self.second as i64 * 1000
            + self.millis as i64;
        let local = NaiveDateTime::from(first).checked_add_signed(TimeDelta::milliseconds(millis));
        local.map_or(Date::new(0), |local| self.zone.resolve(local))
    }
}

/// Parses and prints dates by a Java `DateTimeFormatter` pattern.
///
/// Supports `y M d H h m s S a X Z z`, English month names (`MMM`, `MMMM`) and quoted text.
#[derive(Clone, Debug)]
pub struct DateFormat {
    parts: Vec<Part>,
    zone: Option<TimeZone>,
}

#[derive(Clone, Debug)]
enum Part {
    Text(String),
    /// Pattern letter, its count, and whether another number follows without a separator.
    Field(char, usize, bool),
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

impl DateFormat {
    pub fn new(pattern: &str) -> Self {
        let mut parts = Vec::new();
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '\'' {
                let mut text = String::new();
                if chars.next_if_eq(&'\'').is_some() {
                    text.push('\'');
                } else {
                    text.extend(chars.by_ref().take_while(|&c| c != '\''));
                }
                parts.push(Part::Text(text));
            } else if c.is_ascii_alphabetic() {
                let mut count = 1;
                while chars.next_if_eq(&c).is_some() {
                    count += 1;
                }
                parts.push(Part::Field(c, count, false));
            } else {
                parts.push(Part::Text(c.to_string()));
            }
        }
        for i in 1..parts.len() {
            if matches!(parts[i], Part::Field(..))
                && let Part::Field(_, _, adjacent) = &mut parts[i - 1]
            {
                *adjacent = true;
            }
        }
        Self { parts, zone: None }
    }

    /// Zone for patterns without an offset. Java `withZone`.
    pub fn with_zone(mut self, zone: TimeZone) -> Self {
        self.zone = Some(zone);
        self
    }

    pub fn parse(&self, text: &str) -> Result<Date> {
        let mut rest = text;
        let (mut year, mut month, mut day) = (None, None, None);
        let (mut hour, mut minute, mut second, mut millis) = (None, 0, 0, 0);
        let (mut half, mut afternoon) = (None, None);
        let mut zone = self.zone;
        for part in &self.parts {
            match part {
                Part::Text(expected) => {
                    rest = rest.strip_prefix(expected.as_str()).with_context(|| format!("invalid date: {text}"))?;
                }
                Part::Field('M', count, _) if *count >= 3 => {
                    let index = MONTHS.iter().position(|name| {
                        let name = if *count == 3 { &name[..3] } else { name };
                        rest.starts_with(name)
                    });
                    let index = index.with_context(|| format!("invalid month: {text}"))?;
                    rest = &rest[if *count == 3 { 3 } else { MONTHS[index].len() }..];
                    month = Some(index as i32 + 1);
                }
                Part::Field('a', ..) => {
                    afternoon = Some(match rest.get(..2) {
                        Some("AM") => false,
                        Some("PM") => true,
                        _ => bail!("invalid date: {text}"),
                    });
                    rest = &rest[2..];
                }
                Part::Field('X' | 'x' | 'Z' | 'z' | 'V', ..) => {
                    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "+-:/_".contains(c)));
                    let (name, tail) = rest.split_at(end.unwrap_or(rest.len()));
                    zone = Some(parse_offset(name).map_or_else(|| TimeZone::get(name), TimeZone::Fixed));
                    rest = tail;
                }
                Part::Field(letter, count, adjacent) => {
                    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                    let width = match (letter, count) {
                        (_, 1) if !adjacent => digits.min(19),
                        (_, count) => *count,
                    };
                    if width == 0 || digits < width {
                        bail!("invalid date: {text}");
                    }
                    let (number, tail) = rest.split_at(width);
                    rest = tail;
                    let value: i32 = number.parse()?;
                    match letter {
                        'y' | 'u' => year = Some(if *count == 2 { 2000 + value } else { value }),
                        'M' | 'L' => month = Some(value),
                        'd' => day = Some(value),
                        'H' => hour = Some(value),
                        'h' => half = Some(value),
                        'm' => minute = value,
                        's' => second = value,
                        'S' => millis = (format!("0.{number}").parse::<f64>()? * 1000.0) as i32,
                        other => bail!("unsupported date pattern letter {other}"),
                    }
                }
            }
        }
        if !rest.is_empty() {
            bail!("unexpected text after date: {text}");
        }
        if let (Some(half), Some(afternoon)) = (half, afternoon) {
            hour = Some(half % 12 + if afternoon { 12 } else { 0 });
        }
        let (Some(year), Some(month), Some(day), Some(hour)) = (year, month, day, hour) else {
            bail!("incomplete date: {text}");
        };
        // Java's default resolver moves the 30th of February to its last day, and rejects other wrong values.
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 59 {
            bail!("invalid date: {text}");
        }
        let date = (28..=day.max(28))
            .rev()
            .chain([day])
            .find_map(|d| NaiveDate::from_ymd_opt(year, month as u32, if day < 28 { day } else { d } as u32));
        let local = date
            .and_then(|date| date.and_hms_milli_opt(hour as u32, minute as u32, second as u32, millis as u32))
            .with_context(|| format!("invalid date: {text}"))?;
        Ok(zone.context("date without a time zone")?.resolve(local))
    }

    /// Parses only a time of day and returns it on 1970-01-01.
    pub fn parse_time(&self, text: &str) -> Result<Date> {
        let dated = Self { parts: [DateFormat::new("yyyyMMdd").parts, self.parts.clone()].concat(), zone: self.zone };
        dated.parse(&format!("19700101{text}"))
    }

    pub fn format(&self, date: Date) -> String {
        let zone = self.zone.unwrap_or(TimeZone::UTC);
        let local = zone.local(date);
        let mut out = String::new();
        for part in &self.parts {
            let (letter, count) = match part {
                Part::Text(text) => {
                    out.push_str(text);
                    continue;
                }
                Part::Field(letter, count, _) => (*letter, *count),
            };
            let value = match letter {
                'y' | 'u' if count == 2 => local.year() % 100,
                'y' | 'u' => local.year(),
                'M' if count == 3 => {
                    out.push_str(&MONTHS[local.month0() as usize][..3]);
                    continue;
                }
                'M' if count > 3 => {
                    out.push_str(MONTHS[local.month0() as usize]);
                    continue;
                }
                'M' => local.month() as i32,
                'd' => local.day() as i32,
                'H' => local.hour() as i32,
                'h' => local.hour12().1 as i32,
                'm' => local.minute() as i32,
                's' => local.second() as i32,
                'S' => {
                    let millis = format!("{:03}", local.and_utc().timestamp_subsec_millis());
                    out.extend(millis.chars().chain(std::iter::repeat('0')).take(count));
                    continue;
                }
                'a' => {
                    out.push_str(if local.hour() >= 12 { "PM" } else { "AM" });
                    continue;
                }
                _ => {
                    let offset = zone.offset_at(date);
                    let (sign, offset) = if offset < 0 { ('-', -offset) } else { ('+', offset) };
                    if offset == 0 && letter == 'X' {
                        out.push('Z');
                    } else {
                        let colon = if letter != 'Z' && count >= 3 { ":" } else { "" };
                        out.push_str(&format!("{sign}{:02}{colon}{:02}", offset / 3600, offset / 60 % 60));
                    }
                    continue;
                }
            };
            out.push_str(&format!("{value:0count$}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builder_rolls_over() {
        let date = DateBuilder::new().set_date(24, 13, 32).set_time(25, 61, 61).get_date();
        assert_eq!(date.to_iso(), "2025-02-02T02:02:01.000+00:00");
    }

    #[test]
    fn zones() {
        let date = DateBuilder::with_zone(TimeZone::get("GMT+05:30")).set_date(2024, 1, 1).set_time(0, 0, 0).get_date();
        assert_eq!(date.to_iso(), "2023-12-31T18:30:00.000+00:00");
        let date =
            DateBuilder::with_zone(TimeZone::get("Europe/Berlin")).set_date(2024, 7, 1).set_time(0, 0, 0).get_date();
        assert_eq!(date.to_iso(), "2024-06-30T22:00:00.000+00:00");
        assert_eq!(TimeZone::get("GMT-0330"), TimeZone::Fixed(-12600));
        assert_eq!(TimeZone::get("nonsense"), TimeZone::UTC);
    }

    #[test]
    fn formats() {
        let format = DateFormat::new("yyyyMMddHHmmss").with_zone(TimeZone::UTC);
        assert_eq!(format.parse("20240229010203").unwrap().to_iso(), "2024-02-29T01:02:03.000+00:00");
        assert_eq!(format.parse("20230230010203").unwrap().to_iso(), "2023-02-28T01:02:03.000+00:00");
        assert!(format.parse("20231330010203").is_err());
        assert_eq!(format.format(Date::new(0)), "19700101000000");
        let format = DateFormat::new("HH:mm MMM d yyyy").with_zone(TimeZone::UTC);
        assert_eq!(format.parse("09:05 Dec 4 2012").unwrap().to_iso(), "2012-12-04T09:05:00.000+00:00");
        let format = DateFormat::new("yyyy-MM-dd'T'HH:mm:ss.SSS'Z'").with_zone(TimeZone::UTC);
        assert_eq!(format.parse("2019-01-02T03:04:05.678Z").unwrap().millis(), 1546398245678);
    }

    #[test]
    fn iso() {
        for text in ["2024-01-02T03:04:05Z", "2024-01-02T05:04:05+02:00", "2024-01-02T03:04:05.000+0000"] {
            assert_eq!(Date::parse_iso(text).unwrap().to_iso(), "2024-01-02T03:04:05.000+00:00", "{text}");
        }
    }
}
