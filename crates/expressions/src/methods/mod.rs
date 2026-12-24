//! The Java methods, properties and constructors that Traccar's sandbox opens to expressions.

mod math;
mod number;
mod objects;
mod overload;
mod properties;
mod text;
mod values;

use math::MATH;
use number::{BOOLEAN, BYTE, CHARACTER, DOUBLE, FLOAT, INTEGER, LONG, NUMBER, OBJECT, SHORT};
use objects::{DATES, MAP};
use overload::{Method, invoke};
use text::STRING;

pub use properties::{construct, is_instance, property, set_property};

use crate::error::Result;
use crate::object::Object;

/// `target.name(arguments)`. `None` when there is no such method, or the sandbox hides it.
pub fn call(target: &Object, name: &str, arguments: &[Object]) -> Result<Option<Object>> {
    let tables: &[&[Method]] = match target {
        Object::String(_) => &[STRING, OBJECT],
        Object::Int(_) => &[INTEGER, NUMBER, OBJECT],
        Object::Long(_) => &[LONG, NUMBER, OBJECT],
        Object::Double(_) => &[DOUBLE, NUMBER, OBJECT],
        Object::Float(_) => &[FLOAT, NUMBER, OBJECT],
        Object::Short(_) => &[SHORT, NUMBER, OBJECT],
        Object::Byte(_) => &[BYTE, NUMBER, OBJECT],
        Object::Bool(_) => &[BOOLEAN, OBJECT],
        Object::Char(_) => &[CHARACTER, OBJECT],
        Object::Date(_) => &[DATES, OBJECT],
        Object::Map(_) => &[MAP, OBJECT],
        _ => return Ok(None),
    };
    invoke(tables, target, name, arguments)
}

/// `math:name(arguments)`
pub fn call_math(name: &str, arguments: &[Object]) -> Result<Option<Object>> {
    invoke(&[MATH], &Object::Null, name, arguments)
}
