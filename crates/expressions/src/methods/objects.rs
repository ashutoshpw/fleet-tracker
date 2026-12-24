//! Methods of `Date` and `HashMap`.

use std::rc::Rc;

use chrono::{Datelike, Timelike};
use fleet_core::date::Date;

use super::overload::Method;
use super::values::*;
use crate::error::{Result, fail};
use crate::object::{Map, Object};

/// Java `new Date(year, month, ...)`: years count from 1900, months from 0, and anything too large carries over.
pub fn from_fields([year, month, day, hour, minute, second]: [i64; 6]) -> i64 {
    let months = (year + 1900) * 12 + month;
    let first = chrono::NaiveDate::from_ymd_opt(
        months.div_euclid(12).clamp(-200_000, 200_000) as i32,
        months.rem_euclid(12) as u32 + 1,
        1,
    );
    let days = first.map_or(0, |first| i64::from(first.num_days_from_ce()) - 719_163) + day - 1;
    (((days * 24 + hour) * 60 + minute) * 60 + second) * 1000
}

fn field(value: &Object, get: fn(chrono::DateTime<chrono::Utc>) -> i32) -> Object {
    get(Date::new(date(value)).to_utc()).into()
}

/// Traccar sets the time zone of its process to UTC, so that dates read as UTC here.
pub const DATES: &[Method] = &[
    ("getTime", "", |t, _| Ok(date(t).into())),
    ("after", "K", |t, a| Ok((date(t) > date(required(&a[0])?)).into())),
    ("before", "K", |t, a| Ok((date(t) < date(required(&a[0])?)).into())),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "K", |t, a| Ok(sign(date(t).cmp(&date(required(&a[0])?))))),
    ("getYear", "", |t, _| Ok(field(t, |date| date.year() - 1900))),
    ("getMonth", "", |t, _| Ok(field(t, |date| date.month0() as i32))),
    ("getDate", "", |t, _| Ok(field(t, |date| date.day() as i32))),
    ("getDay", "", |t, _| Ok(field(t, |date| date.weekday().num_days_from_sunday() as i32))),
    ("getHours", "", |t, _| Ok(field(t, |date| date.hour() as i32))),
    ("getMinutes", "", |t, _| Ok(field(t, |date| date.minute() as i32))),
    ("getSeconds", "", |t, _| Ok(field(t, |date| date.second() as i32))),
    ("getTimezoneOffset", "", |_, _| Ok(0.into())),
    ("clone", "", |t, _| Ok(t.clone())),
    ("UTC", "IIIIII", |_, a| {
        let [year, month, day, hour, minute, second] = [0, 1, 2, 3, 4, 5].map(|index| long(&a[index]));
        Ok(from_fields([year, month, day, hour, minute, second]).into())
    }),
    ("toGMTString", "", |t, _| Ok(Date::new(date(t)).to_utc().format("%-d %b %Y %H:%M:%S GMT").to_string().into())),
];

fn entries(value: &Object) -> &Map {
    thread_local!(static EMPTY: &'static Map = Box::leak(Box::default()));
    match value {
        Object::Map(map) => map,
        _ => EMPTY.with(|map| *map),
    }
}

/// Collections cannot go into an existing map: it could end up inside itself.
fn check_simple(value: &Object) -> Result<()> {
    if matches!(value, Object::Array(_) | Object::List(_) | Object::Set(_) | Object::Map(_) | Object::Closure(_)) {
        fail!("a collection cannot be put into another one");
    }
    Ok(())
}

pub fn put(map: &Object, key: &Object, value: &Object) -> Result<Object> {
    check_simple(key)?;
    check_simple(value)?;
    Ok(entries(map).put(key.clone(), value.clone()))
}

pub const MAP: &[Method] = &[
    ("get", "O", |t, a| Ok(entries(t).get(&a[0]).unwrap_or(Object::Null))),
    ("getOrDefault", "OO", |t, a| Ok(entries(t).get(&a[0]).unwrap_or_else(|| a[1].clone()))),
    ("put", "OO", |t, a| put(t, &a[0], &a[1])),
    ("putIfAbsent", "OO", |t, a| match entries(t).get(&a[0]) {
        Some(value) if !value.is_null() => Ok(value),
        _ => put(t, &a[0], &a[1]),
    }),
    ("remove", "O", |t, a| {
        let mut entries = entries(t).entries.borrow_mut();
        let index = entries.iter().position(|(key, _)| a[0].java_equals(key));
        Ok(index.map_or(Object::Null, |index| entries.remove(index).1))
    }),
    ("remove", "OO", |t, a| {
        let mut entries = entries(t).entries.borrow_mut();
        let index = entries.iter().position(|(key, value)| a[0].java_equals(key) && a[1].java_equals(value));
        Ok(index.map(|index| entries.remove(index)).is_some().into())
    }),
    ("replace", "OO", |t, a| match entries(t).get(&a[0]) {
        Some(_) => put(t, &a[0], &a[1]),
        None => Ok(Object::Null),
    }),
    ("replace", "OOO", |t, a| {
        let found = entries(t).get(&a[0]).is_some_and(|value| value.java_equals(&a[1]));
        if found {
            put(t, &a[0], &a[2])?;
        }
        Ok(found.into())
    }),
    ("putAll", "M", |t, a| {
        for (key, value) in entries(required(&a[0])?).entries.borrow().iter() {
            put(t, key, value)?;
        }
        Ok(Object::Null)
    }),
    ("clone", "", |t, _| {
        let map = entries(t);
        Ok(Object::Map(Rc::new(Map { linked: map.linked, entries: map.entries.clone() })))
    }),
    ("clear", "", |t, _| {
        entries(t).entries.borrow_mut().clear();
        Ok(Object::Null)
    }),
    ("containsKey", "O", |t, a| Ok(entries(t).get(&a[0]).is_some().into())),
    ("containsValue", "O", |t, a| {
        Ok(entries(t).entries.borrow().iter().any(|(_, value)| a[0].java_equals(value)).into())
    }),
    ("size", "", |t, _| Ok((entries(t).entries.borrow().len() as i32).into())),
    ("isEmpty", "", |t, _| Ok(entries(t).entries.borrow().is_empty().into())),
    ("keySet", "", |t, _| {
        let keys = entries(t).entries.borrow().iter().map(|(key, _)| key.clone()).collect();
        Ok(Object::Set(Rc::new(keys)))
    }),
    ("values", "", |t, _| {
        Ok(Object::list(entries(t).entries.borrow().iter().map(|(_, value)| value.clone()).collect()))
    }),
];
