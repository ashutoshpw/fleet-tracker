//! Access to arguments, whose types the overload already guarantees, and small helpers for results.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::rc::Rc;

use crate::error::{Error, Result, fail};
pub(crate) use crate::object::MAX_TEXT;
use crate::object::{Array, ElementType, Object};

pub fn text(value: &Object) -> &str {
    match value {
        Object::String(text) => text,
        _ => "",
    }
}

pub fn int(value: &Object) -> i32 {
    long(value) as i32
}

pub fn long(value: &Object) -> i64 {
    value.as_whole().unwrap_or_default()
}

pub fn double(value: &Object) -> f64 {
    value.as_f64().unwrap_or_default()
}

pub fn float(value: &Object) -> f32 {
    match value {
        Object::Float(value) => *value,
        other => double(other) as f32,
    }
}

pub fn unit(value: &Object) -> u16 {
    match value {
        Object::Char(unit) => *unit,
        _ => 0,
    }
}

pub fn character(value: &Object) -> char {
    char::from_u32(unit(value).into()).unwrap_or(char::REPLACEMENT_CHARACTER)
}

pub fn date(value: &Object) -> i64 {
    match value {
        Object::Date(date) => date.millis(),
        _ => 0,
    }
}

pub fn required(value: &Object) -> Result<&Object> {
    if value.is_null() { fail!("NullPointerException") } else { Ok(value) }
}

pub fn java_error(error: impl std::fmt::Display) -> Error {
    Error::new(error.to_string())
}

pub fn array(element: ElementType, items: Vec<Object>) -> Object {
    Object::Array(Rc::new(Array { element, items: RefCell::new(items) }))
}

pub fn limited(text: String) -> Result<Object> {
    if text.len() > MAX_TEXT {
        fail!("text is too long");
    }
    Ok(text.into())
}

pub fn sign(order: Ordering) -> Object {
    Object::Int(order as i32)
}

/// Java `Double.compare`: `-0.0` is below `0.0` and NaN above everything.
pub fn compare_doubles(a: f64, b: f64) -> Object {
    let plain = |value: f64| if value.is_nan() { f64::NAN } else { value };
    sign(plain(a).total_cmp(&plain(b)))
}
