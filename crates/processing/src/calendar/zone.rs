//! Local times and time zones with the rules of `java.time.ZonedDateTime`.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use anyhow::{Context as _, Result, bail};
use chrono::{Datelike, Days, LocalResult, Months, NaiveDateTime, Offset, TimeDelta, TimeZone as _};
use chrono_tz::Tz;

/// Names such as `W. Europe Standard Time` that Outlook writes, from Unicode CLDR.
static WINDOWS_ZONES: LazyLock<HashMap<&str, &str>> =
    LazyLock::new(|| include_str!("windows_zones.txt").lines().filter_map(|line| line.split_once('=')).collect());

/// Java has no zones of these names, although the tz database does.
const NOT_IN_JAVA: [&str; 4] = ["EST", "MST", "HST", "ROC"];

#[derive(Clone, Debug, PartialEq)]
pub enum Zone {
    /// Seconds east of UTC.
    Fixed(i32),
    Region(Tz),
    /// Defined by a `VTIMEZONE` in the file.
    Custom(Arc<Vec<Transition>>),
}

/// A clock change. The first one also gives the offset of all earlier times.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    /// Local time by the old offset.
    pub local: NaiveDateTime,
    pub before: i32,
    pub after: i32,
}

impl Transition {
    fn instant(&self) -> i64 {
        self.local.and_utc().timestamp() - self.before as i64
    }
}

impl Zone {
    /// A zone by its tz database name.
    pub fn region(name: &str) -> Option<Self> {
        if NOT_IN_JAVA.contains(&name) {
            return None;
        }
        name.parse().ok().map(Self::Region)
    }

    pub fn windows(name: &str) -> Option<Self> {
        Self::region(WINDOWS_ZONES.get(name)?)
    }

    fn offset_at(&self, instant: i64) -> i32 {
        match self {
            Self::Fixed(offset) => *offset,
            Self::Region(zone) => {
                let utc = chrono::DateTime::from_timestamp(instant, 0).unwrap_or_default().naive_utc();
                zone.offset_from_utc_datetime(&utc).fix().local_minus_utc()
            }
            Self::Custom(transitions) => {
                let next = transitions.partition_point(|transition| transition.instant() <= instant);
                match next.checked_sub(1).and_then(|last| transitions.get(last)) {
                    Some(last) => last.after,
                    None => transitions.first().map_or(0, |first| first.before),
                }
            }
        }
    }

    /// `Ambiguous` has the earlier moment first, so the larger offset.
    fn offsets_of(&self, local: NaiveDateTime) -> LocalResult<i32> {
        if let Self::Region(zone) = self {
            return zone.offset_from_local_datetime(&local).map(|offset| offset.fix().local_minus_utc());
        }
        let seconds = local.and_utc().timestamp();
        let mut found: Vec<i32> = Vec::new();
        for guess in [seconds - 86_400, seconds, seconds + 86_400] {
            let offset = self.offset_at(guess);
            if !found.contains(&offset) && self.offset_at(seconds - offset as i64) == offset {
                found.push(offset);
            }
        }
        found.sort_unstable();
        match found[..] {
            [] => LocalResult::None,
            [offset] => LocalResult::Single(offset),
            [low, .., high] => LocalResult::Ambiguous(high, low),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Precision {
    /// Java `LocalDate`.
    Day,
    /// Java `LocalDateTime`, taken as UTC.
    Floating,
    /// Java `OffsetDateTime`.
    Offset,
    /// Java `ZonedDateTime`.
    Zoned,
}

/// A date, or a local time with its zone.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub precision: Precision,
    pub local: NaiveDateTime,
    pub offset: i32,
    pub zone: Zone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Seconds,
    Minutes,
    Hours,
    Days,
    Weeks,
    Months,
    Years,
}

/// Java `TemporalAmount`: a `Period` of calendar days or a `Duration` of seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    Calendar { months: i32, days: i32 },
    Exact(i64),
}

impl Moment {
    pub fn day(local: NaiveDateTime) -> Self {
        Self { precision: Precision::Day, local, offset: 0, zone: Zone::Fixed(0) }
    }

    pub fn floating(local: NaiveDateTime) -> Self {
        Self { precision: Precision::Floating, ..Self::day(local) }
    }

    pub fn with_offset(local: NaiveDateTime, offset: i32) -> Self {
        Self { precision: Precision::Offset, local, offset, zone: Zone::Fixed(offset) }
    }

    /// In a clock change, a skipped time moves forward and a repeated one means the first.
    pub fn zoned(local: NaiveDateTime, zone: &Zone) -> Self {
        let moment = Self { precision: Precision::Zoned, local, offset: 0, zone: zone.clone() };
        moment.resolve(local, None)
    }

    /// The same moment in the form of another one, to look it up in a schedule.
    pub fn like(&self, instant: i64) -> Self {
        let zone = if self.precision == Precision::Zoned { self.zone.clone() } else { Zone::Fixed(self.offset) };
        let moment = Self { precision: self.precision, local: self.local, offset: self.offset, zone };
        let mut moment = moment.at_instant(instant);
        if self.precision == Precision::Day {
            moment.local = moment.local.date().into();
        }
        moment
    }

    /// Seconds since 1970.
    pub fn instant(&self) -> i64 {
        self.local.and_utc().timestamp() - self.offset as i64
    }

    fn at_instant(&self, instant: i64) -> Self {
        let offset = self.zone.offset_at(instant);
        let local = chrono::DateTime::from_timestamp(instant + offset as i64, 0).unwrap_or_default().naive_utc();
        Self { local, offset, ..self.clone() }
    }

    fn resolve(&self, local: NaiveDateTime, preferred: Option<i32>) -> Self {
        let (local, offset) = match self.zone.offsets_of(local) {
            LocalResult::Single(offset) => (local, offset),
            LocalResult::Ambiguous(first, second) if preferred == Some(second) => (local, preferred.unwrap_or(first)),
            LocalResult::Ambiguous(first, _) => (local, first),
            LocalResult::None => {
                let seconds = local.and_utc().timestamp();
                let before = self.zone.offset_at(seconds - 86_400);
                let after = self.zone.offset_at(seconds + 86_400);
                (local + TimeDelta::seconds((after - before) as i64), after)
            }
        };
        Self { local, offset, ..self.clone() }
    }

    /// Changes the local time and keeps the offset where the time occurs twice.
    pub fn with_local(&self, local: NaiveDateTime) -> Self {
        self.resolve(local, Some(self.offset))
    }

    /// The first of two equal local times.
    pub fn with_earlier_offset(&self) -> Self {
        if self.precision == Precision::Zoned { self.resolve(self.local, None) } else { self.clone() }
    }

    pub fn plus(&self, count: i64, unit: Unit) -> Result<Self> {
        let exact = |seconds: i64| count.checked_mul(seconds).context("date out of range");
        match unit {
            Unit::Seconds => self.plus_seconds(count),
            Unit::Minutes => self.plus_seconds(exact(60)?),
            Unit::Hours => self.plus_seconds(exact(3600)?),
            Unit::Days => self.plus_days(count),
            Unit::Weeks => self.plus_days(exact(7)?),
            Unit::Months => self.plus_months(count),
            Unit::Years => self.plus_months(exact(12)?),
        }
    }

    fn plus_seconds(&self, seconds: i64) -> Result<Self> {
        if self.precision == Precision::Day {
            bail!("a date without a time has no seconds");
        }
        let instant = self.instant().checked_add(seconds).context("date out of range")?;
        chrono::DateTime::from_timestamp(instant, 0).context("date out of range")?;
        Ok(self.at_instant(instant))
    }

    fn plus_days(&self, days: i64) -> Result<Self> {
        let count = Days::new(days.unsigned_abs());
        let local = if days < 0 { self.local.checked_sub_days(count) } else { self.local.checked_add_days(count) };
        Ok(self.with_local(local.context("date out of range")?))
    }

    fn plus_months(&self, months: i64) -> Result<Self> {
        let count = Months::new(u32::try_from(months.unsigned_abs())?);
        let local =
            if months < 0 { self.local.checked_sub_months(count) } else { self.local.checked_add_months(count) };
        Ok(self.with_local(local.context("date out of range")?))
    }

    pub fn plus_amount(&self, amount: Amount) -> Result<Self> {
        match amount {
            Amount::Calendar { months, days } => self.plus_months(months as i64)?.plus_days(days as i64),
            Amount::Exact(0) => Ok(self.clone()),
            Amount::Exact(seconds) => self.plus_seconds(seconds),
        }
    }

    pub fn minus_amount(&self, amount: Amount) -> Result<Self> {
        match amount {
            // A date cannot go back by hours, so it goes back by whole days.
            Amount::Exact(seconds) if self.precision == Precision::Day => {
                self.plus_days(-(seconds.div_euclid(86_400) + 1))
            }
            Amount::Exact(seconds) => self.plus_amount(Amount::Exact(-seconds)),
            Amount::Calendar { months, days } => self.plus_amount(Amount::Calendar { months: -months, days: -days }),
        }
    }

    /// The time from this moment to another.
    pub fn until(&self, end: &Self) -> Result<Amount> {
        let local_seconds = (end.local - self.local).num_seconds();
        match (self.precision, end.precision) {
            (Precision::Day, Precision::Day) => Ok(self.period_until(end)),
            (Precision::Floating, Precision::Floating | Precision::Offset | Precision::Zoned) => {
                Ok(Amount::Exact(local_seconds))
            }
            (Precision::Offset | Precision::Zoned, Precision::Offset | Precision::Zoned) => {
                Ok(Amount::Exact(end.instant() - self.instant()))
            }
            _ => bail!("start and end of the event are of different types"),
        }
    }

    /// Java `Period.between`.
    fn period_until(&self, end: &Self) -> Amount {
        let month_of = |date: NaiveDateTime| date.year() * 12 + date.month0() as i32;
        let mut months = month_of(end.local) - month_of(self.local);
        let mut days = end.local.day() as i32 - self.local.day() as i32;
        if months > 0 && days < 0 {
            months -= 1;
            let middle = self.local.checked_add_months(Months::new(months as u32)).unwrap_or(self.local);
            days = (end.local - middle).num_days() as i32;
        } else if months < 0 && days > 0 {
            months += 1;
            days -= end.local.num_days_in_month() as i32;
        }
        Amount::Calendar { months, days }
    }
}
