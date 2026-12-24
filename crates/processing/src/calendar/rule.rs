// Ported from ical4j (https://github.com/ical4j/ical4j), Copyright (c) 2012 Ben Fortuna, BSD 3-Clause License.
// Modified: rewritten in Rust.

//! Recurrence rules (`RRULE`).

use std::cell::Cell;
use std::collections::HashSet;

use anyhow::{Context as _, Result, bail};
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, Timelike, Weekday};

use super::zone::{Moment, Precision, Unit};

/// Repetitions without a match after which a rule counts as finished.
const MAX_EMPTY_REPETITIONS: usize = 1000;
/// Dates that all rules of a calendar may produce for one question.
const MAX_DATES: usize = 200_000;

/// Bounds the work for rules such as `FREQ=SECONDLY;COUNT=1000000000`, or one that names every second of a year. One
/// server works for all tenants, so nobody's calendar may keep it busy.
pub struct Budget(Cell<usize>);

impl Budget {
    pub fn new() -> Self {
        Self(Cell::new(MAX_DATES))
    }

    pub fn spend(&self, count: usize) -> Result<()> {
        self.0.set(self.0.get().checked_sub(count).context("recurrence rule has too many repetitions")?);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Frequency {
    Secondly,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Frequency {
    fn unit(self) -> Unit {
        match self {
            Self::Secondly => Unit::Seconds,
            Self::Minutely => Unit::Minutes,
            Self::Hourly => Unit::Hours,
            Self::Daily => Unit::Days,
            Self::Weekly => Unit::Weeks,
            Self::Monthly => Unit::Months,
            Self::Yearly => Unit::Years,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Skip {
    Omit,
    Backward,
    Forward,
}

/// A weekday, with its position such as 2 in `2MO` or -1 in `-1FR`, or 0.
type DayRule = (Weekday, i32);

#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    frequency: Frequency,
    skip: Skip,
    until: Option<Moment>,
    count: Option<usize>,
    interval: i64,
    seconds: Vec<i32>,
    minutes: Vec<i32>,
    hours: Vec<i32>,
    days: Vec<DayRule>,
    month_days: Vec<i32>,
    year_days: Vec<i32>,
    weeks: Vec<i32>,
    months: Vec<i32>,
    positions: Vec<i32>,
    week_start: Weekday,
}

fn parse_weekday(text: &str) -> Result<Weekday> {
    Ok(match text {
        "MO" => Weekday::Mon,
        "TU" => Weekday::Tue,
        "WE" => Weekday::Wed,
        "TH" => Weekday::Thu,
        "FR" => Weekday::Fri,
        "SA" => Weekday::Sat,
        "SU" => Weekday::Sun,
        _ => bail!("Invalid weekday {text}"),
    })
}

fn parse_day(text: &str) -> Result<DayRule> {
    let text = text.trim();
    let split = text.len().saturating_sub(2);
    let (offset, day) = text.split_at_checked(split).context("Invalid value for BYDAY")?;
    Ok((parse_weekday(day)?, if offset.is_empty() { 0 } else { offset.parse()? }))
}

fn parse_numbers(text: &str, minimum: i32, maximum: i32, negative: bool) -> Result<Vec<i32>> {
    let parse = |item: &str| {
        let number: i32 = item.trim().parse()?;
        let size = number.checked_abs().context("Value not in range")?;
        if !(minimum..=maximum).contains(&size) || number < 0 && !negative {
            bail!("Value not in range: {number}");
        }
        Ok(number)
    };
    text.split(',').map(parse).collect()
}

/// Day of the week from 0, counted from the first day of the week.
fn day_index(date: NaiveDate, week_start: Weekday) -> u64 {
    date.weekday().days_since(week_start) as u64
}

/// Week number and number of weeks in its year. Week 1 is the first with at least four days in the year.
fn week_of_year(date: NaiveDate, week_start: Weekday) -> (i32, i32) {
    let number = |date: NaiveDate| {
        let middle = date - Days::new(day_index(date, week_start)) + Days::new(3);
        (middle.year(), middle.ordinal0() as i32 / 7 + 1)
    };
    let (year, week) = number(date);
    let weeks = NaiveDate::from_ymd_opt(year, 12, 28).map_or(52, |last| number(last).1);
    (week, weeks)
}

impl Rule {
    pub fn parse(text: &str) -> Result<Self> {
        let mut frequency = None;
        let mut rule = Self {
            frequency: Frequency::Daily,
            skip: Skip::Omit,
            until: None,
            count: None,
            interval: 1,
            seconds: Vec::new(),
            minutes: Vec::new(),
            hours: Vec::new(),
            days: Vec::new(),
            month_days: Vec::new(),
            year_days: Vec::new(),
            weeks: Vec::new(),
            months: Vec::new(),
            positions: Vec::new(),
            week_start: Weekday::Mon,
        };
        let mut tokens = text.trim_end().trim_end_matches(';').split([';', '=']);
        while let Some(name) = tokens.next() {
            let value = tokens.next().with_context(|| format!("Missing value of {name}"))?;
            match name.to_ascii_uppercase().as_str() {
                "FREQ" => {
                    frequency = Some(match value {
                        "SECONDLY" => Frequency::Secondly,
                        "MINUTELY" => Frequency::Minutely,
                        "HOURLY" => Frequency::Hourly,
                        "DAILY" => Frequency::Daily,
                        "WEEKLY" => Frequency::Weekly,
                        "MONTHLY" => Frequency::Monthly,
                        "YEARLY" => Frequency::Yearly,
                        _ => bail!("Invalid value {value} for FREQ"),
                    });
                }
                "SKIP" => {
                    rule.skip = match value {
                        "OMIT" => Skip::Omit,
                        "BACKWARD" => Skip::Backward,
                        "FORWARD" => Skip::Forward,
                        _ => bail!("Invalid value {value} for SKIP"),
                    };
                }
                "RSCALE" if value.eq_ignore_ascii_case("GREGORIAN") => {}
                "UNTIL" => rule.until = Some(super::parse_moment(value)?),
                // Zero and below mean no limit.
                "COUNT" => rule.count = usize::try_from(value.parse::<i32>()?).ok().filter(|count| *count > 0),
                "INTERVAL" => rule.interval = value.parse::<i32>()?.max(1) as i64,
                "BYSECOND" => rule.seconds = parse_numbers(value, 0, 59, false)?,
                "BYMINUTE" => rule.minutes = parse_numbers(value, 0, 59, false)?,
                "BYHOUR" => rule.hours = parse_numbers(value, 0, 23, false)?,
                "BYDAY" => rule.days = value.split(',').map(parse_day).collect::<Result<_>>()?,
                "BYMONTHDAY" => rule.month_days = parse_numbers(value, 1, 31, true)?,
                "BYYEARDAY" => rule.year_days = parse_numbers(value, 1, 366, true)?,
                "BYWEEKNO" => rule.weeks = parse_numbers(value, 1, 53, true)?,
                "BYMONTH" => rule.months = parse_numbers(value, 1, 12, false)?,
                "BYSETPOS" => rule.positions = parse_numbers(value, 1, 366, true)?,
                "WKST" => rule.week_start = parse_weekday(value)?,
                _ => bail!("Invalid recurrence rule part: {name}={value}"),
            }
        }
        rule.frequency = frequency.context("A recurrence rule MUST contain a FREQ rule part.")?;
        Ok(rule)
    }

    fn step(&self, seed: &Moment, count: i64) -> Result<Moment> {
        let count = self.interval.checked_mul(count).context("date out of range")?;
        seed.plus(count, self.frequency.unit())
    }

    /// Occurrences from `start` to `end`, both included, for an event that begins at `seed`.
    pub fn dates(&self, seed: &Moment, start: &Moment, end: &Moment, budget: &Budget) -> Result<Vec<Moment>> {
        let mut candidate_seed = seed.clone();
        let mut multiplier = 1;
        if self.count.is_none() {
            // Jump close to the start of the period, first by doubling and then by halving.
            let limit = start.plus(-self.interval, self.frequency.unit())?.instant();
            let mut next = self.step(seed, multiplier)?;
            while next.instant() < limit {
                candidate_seed = next;
                multiplier *= 2;
                next = self.step(seed, multiplier)?;
            }
            let (mut low, mut high) = ((multiplier / 2).max(1), multiplier);
            while low < high {
                let middle = (low + high) / 2;
                next = self.step(seed, middle)?;
                if next.instant() < limit {
                    candidate_seed = next;
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            multiplier = low;
        }

        let (start, end) = (start.instant(), end.instant());
        let until = self.until.as_ref().map(Moment::instant);
        let past_end = |instant: i64| instant > end || until.is_some_and(|until| instant > until);
        let mut dates: Vec<Moment> = Vec::new();
        let mut outside = HashSet::new();
        let mut empty = 0;
        loop {
            budget.spend(1)?;
            let candidates = self.candidates(seed, &candidate_seed, budget)?;
            if candidates.is_empty() {
                empty += 1;
                if empty > MAX_EMPTY_REPETITIONS || past_end(candidate_seed.instant()) {
                    return Ok(dates);
                }
            } else {
                empty = 0;
            }
            for candidate in candidates {
                let instant = candidate.instant();
                if instant >= seed.instant() {
                    if instant < start || instant > end {
                        outside.insert((candidate.local, candidate.offset));
                    } else if !past_end(instant) {
                        dates.push(candidate);
                    }
                }
                if past_end(instant) || self.count.is_some_and(|count| dates.len() + outside.len() >= count) {
                    return Ok(dates);
                }
            }
            candidate_seed = self.step(seed, multiplier)?;
            multiplier += 1;
        }
    }

    fn day_filter(&self) -> Frequency {
        let frequency = self.frequency;
        if frequency == Frequency::Daily || !self.year_days.is_empty() || !self.month_days.is_empty() {
            Frequency::Daily
        } else if frequency == Frequency::Weekly || !self.weeks.is_empty() {
            Frequency::Weekly
        } else if frequency == Frequency::Monthly || !self.months.is_empty() {
            Frequency::Monthly
        } else {
            frequency
        }
    }

    fn candidates(&self, seed: &Moment, date: &Moment, budget: &Budget) -> Result<Vec<Moment>> {
        use Frequency::{Monthly, Weekly, Yearly};
        let frequency = self.frequency;
        let mut dates = vec![date.clone()];
        if !self.months.is_empty() {
            dates = flat_map(&dates, budget, |date| Ok(self.by_month(date)))?;
        }
        if !self.weeks.is_empty() {
            dates = flat_map(&dates, budget, |date| self.by_week(date))?;
        }
        if !self.year_days.is_empty() {
            dates = flat_map(&dates, budget, |date| self.by_year_day(date))?;
        }
        if !self.month_days.is_empty() {
            dates = flat_map(&dates, budget, |date| self.by_month_day(date, &self.month_days))?;
        } else if self.days.is_empty()
            && (frequency == Monthly || frequency == Yearly && self.year_days.is_empty() && self.weeks.is_empty())
        {
            let day = [seed.local.day() as i32];
            dates = flat_map(&dates, budget, |date| self.by_month_day(date, &day))?;
        }
        if !self.days.is_empty() {
            dates = flat_map(&dates, budget, |date| self.by_day(date, &self.days))?;
        } else if frequency == Weekly
            || frequency == Yearly && self.year_days.is_empty() && !self.weeks.is_empty() && self.month_days.is_empty()
        {
            let day = [(seed.local.weekday(), 0)];
            dates = flat_map(&dates, budget, |date| self.by_day(date, &day))?;
        }
        dates =
            by_time(dates, budget, &self.hours, frequency >= Frequency::Daily, |t| t.hour(), |t, v| t.with_hour(v))?;
        dates = by_time(
            dates,
            budget,
            &self.minutes,
            frequency >= Frequency::Hourly,
            |t| t.minute(),
            |t, v| t.with_minute(v),
        )?;
        dates = by_time(
            dates,
            budget,
            &self.seconds,
            frequency >= Frequency::Minutely,
            |t| t.second(),
            |t, v| t.with_second(v),
        )?;
        dates = distinct(dates);
        if !self.positions.is_empty() && !dates.is_empty() {
            dates.sort_by_key(Moment::instant);
            let pick = |position: &i32| at_position(&dates, *position).cloned();
            dates = distinct(self.positions.iter().filter_map(pick).collect());
        }
        let mut dates: Vec<Moment> = dates.iter().map(Moment::with_earlier_offset).collect();
        dates.sort_by_key(Moment::instant);
        Ok(dates)
    }

    fn by_month(&self, date: &Moment) -> Vec<Moment> {
        if self.frequency != Frequency::Yearly {
            let keep = self.months.contains(&(date.local.month() as i32));
            return if keep { vec![date.clone()] } else { Vec::new() };
        }
        let change = |month: &i32| {
            // The day moves back to the last one of a shorter month.
            let month = *month as u32;
            let local = (0..4).find_map(|back| (date.local - Days::new(back)).with_month(month));
            local.map(|local| date.with_local(local))
        };
        self.months.iter().filter_map(change).collect()
    }

    fn by_week(&self, date: &Moment) -> Result<Vec<Moment>> {
        let (current, weeks) = week_of_year(date.local.date(), self.week_start);
        let wanted = self.weeks.iter().filter(|week| week.abs() <= weeks);
        let wanted = wanted.map(|week| if *week > 0 { *week } else { weeks + 1 + week });
        wanted.map(|week| date.plus((week - current) as i64, Unit::Weeks)).collect()
    }

    fn by_year_day(&self, date: &Moment) -> Result<Vec<Moment>> {
        let current = date.local.ordinal() as i32;
        if self.frequency != Frequency::Yearly {
            return Ok(if self.year_days.contains(&current) { vec![date.clone()] } else { Vec::new() });
        }
        let length = if date.local.date().leap_year() { 366 } else { 365 };
        let wanted = self.year_days.iter().filter(|day| day.abs() <= length);
        let wanted = wanted.map(|day| if *day > 0 { *day } else { length + 1 + day });
        wanted.map(|day| date.plus((day - current) as i64, Unit::Days)).collect()
    }

    fn by_month_day(&self, date: &Moment, days: &[i32]) -> Result<Vec<Moment>> {
        let length = date.local.num_days_in_month() as i32;
        let current = date.local.day() as i32;
        if self.frequency < Frequency::Monthly {
            let keep = days.contains(&current) || days.contains(&-(length - current + 1));
            return Ok(if keep { vec![date.clone()] } else { Vec::new() });
        }
        let longest = if date.local.month() == 2 { 29 } else { length };
        let mut dates = Vec::new();
        for day in days.iter().filter(|day| day.abs() <= longest) {
            let set = |date: &Moment, day: i32| date.plus((day - date.local.day() as i32) as i64, Unit::Days);
            dates.push(match (*day > 0, day.abs() <= length, self.skip) {
                (true, true, _) => set(date, *day)?,
                (false, true, _) => set(date, length + 1 + day)?,
                (_, _, Skip::Omit) => continue,
                (true, _, Skip::Backward) => set(date, length)?,
                (true, _, Skip::Forward) => set(&date.plus(1, Unit::Months)?, 1)?,
                (false, _, Skip::Backward) => {
                    let previous = date.plus(-1, Unit::Months)?;
                    set(&previous, previous.local.num_days_in_month() as i32)?
                }
                (false, _, Skip::Forward) => bail!("Invalid value for DayOfMonth: {}", -length),
            });
        }
        Ok(dates)
    }

    fn by_day(&self, date: &Moment, days: &[DayRule]) -> Result<Vec<Moment>> {
        let today = date.local.date();
        // The days that the weekdays are picked from, as distances from today.
        let (first, length) = match self.day_filter() {
            Frequency::Weekly => (-(day_index(today, self.week_start) as i64), 7),
            Frequency::Monthly => (1 - today.day() as i64, today.num_days_in_month() as i64),
            Frequency::Yearly => (1 - today.ordinal() as i64, if today.leap_year() { 366 } else { 365 }),
            _ => {
                let keep = days.contains(&(today.weekday(), 0));
                return Ok(if keep { vec![date.clone()] } else { Vec::new() });
            }
        };
        let range = (first..first + length).map(|distance| date.plus(distance, Unit::Days));
        let range = range.collect::<Result<Vec<_>>>()?;
        let mut dates = Vec::new();
        for (weekday, position) in days {
            let same = range.iter().filter(|date| date.local.weekday() == *weekday).cloned().collect::<Vec<_>>();
            match position {
                0 => dates.extend(same),
                position => dates.extend(at_position(&same, *position).cloned()),
            }
        }
        Ok(dates)
    }
}

/// Position 1 is the first and -1 the last.
fn at_position<T>(items: &[T], position: i32) -> Option<&T> {
    let index =
        if position > 0 { position as usize - 1 } else { items.len().checked_sub(position.unsigned_abs() as usize)? };
    items.get(index)
}

fn flat_map(dates: &[Moment], budget: &Budget, expand: impl Fn(&Moment) -> Result<Vec<Moment>>) -> Result<Vec<Moment>> {
    let mut result = Vec::new();
    for date in dates {
        let mut expanded = expand(date)?;
        budget.spend(expanded.len())?;
        result.append(&mut expanded);
    }
    Ok(result)
}

fn distinct(dates: Vec<Moment>) -> Vec<Moment> {
    let mut seen = HashSet::new();
    dates.into_iter().filter(|date| seen.insert((date.local, date.offset))).collect()
}

/// `BYHOUR`, `BYMINUTE` and `BYSECOND`: sets the field, or keeps only times that have it when the rule repeats
/// more often than that.
fn by_time(
    dates: Vec<Moment>,
    budget: &Budget,
    values: &[i32],
    expand: bool,
    get: impl Fn(&NaiveDateTime) -> u32,
    set: impl Fn(&NaiveDateTime, u32) -> Option<NaiveDateTime>,
) -> Result<Vec<Moment>> {
    if values.is_empty() {
        return Ok(dates);
    }
    if dates.iter().any(|date| date.precision == Precision::Day) {
        bail!("Invalid temporal type for this rule");
    }
    flat_map(&dates, budget, |date| {
        if !expand {
            let keep = values.contains(&(get(&date.local) as i32));
            return Ok(if keep { vec![date.clone()] } else { Vec::new() });
        }
        let change = |value: &i32| Some(date.with_local(set(&date.local, *value as u32)?));
        Ok(values.iter().filter_map(change).collect())
    })
}
