//! Properties, constructors and `instanceof`.

use std::rc::Rc;

use fleet_core::date::Date;

use super::call;
use super::number::{parse_double, parse_float, parse_int, parse_long, parse_whole};
use super::objects::{DATES, from_fields, put};
use super::overload::{Method, TEXT, accepts, convert, invoke};
use super::text::{from_chars, is_java_blank};
use super::values::*;
use crate::error::{Result, fail};
use crate::object::{ElementType, Map, Object};

/// `object.name` or `object[name]`. `None` when there is no such property, or the sandbox hides it.
pub fn property(object: &Object, name: &Object) -> Option<Object> {
    let key = match name {
        Object::String(name) => &**name,
        _ => "",
    };
    match object {
        Object::Map(map) => Some(map.get(name).unwrap_or(Object::Null)),
        Object::Array(array) if !matches!(array.element, ElementType::Other(_)) => {
            array.items.borrow().get(array_index(name)?).cloned()
        }
        Object::String(value) => match key {
            "empty" => Some(value.is_empty().into()),
            "blank" => Some(value.chars().all(is_java_blank).into()),
            "bytes" => call(object, "getBytes", &[]).ok().flatten(),
            _ => None,
        },
        Object::Date(_) => {
            let mut chars = key.chars();
            let first = chars.next()?;
            let getter = format!("get{}{}", first.to_ascii_uppercase(), chars.as_str());
            DATES.iter().find(|(name, ..)| *name == getter)?.2(object, &[]).ok()
        }
        Object::Double(value) => match key {
            "naN" | "NaN" => Some(value.is_nan().into()),
            "infinite" | "Infinite" => Some(value.is_infinite().into()),
            _ => constant(object, key),
        },
        Object::Float(value) => match key {
            "naN" => Some(value.is_nan().into()),
            "infinite" => Some(value.is_infinite().into()),
            _ => constant(object, key),
        },
        _ => constant(object, key),
    }
}

/// A public static field, such as `MAX_VALUE`.
fn constant(object: &Object, name: &str) -> Option<Object> {
    Some(match (object, name) {
        (Object::Int(_), "MAX_VALUE") => i32::MAX.into(),
        (Object::Int(_), "MIN_VALUE") => i32::MIN.into(),
        (Object::Int(_), "SIZE") => 32.into(),
        (Object::Int(_), "BYTES") => 4.into(),
        (Object::Long(_), "MAX_VALUE") => i64::MAX.into(),
        (Object::Long(_), "MIN_VALUE") => i64::MIN.into(),
        (Object::Long(_), "SIZE") => 64.into(),
        (Object::Long(_), "BYTES") => 8.into(),
        (Object::Double(_), "MAX_VALUE") => f64::MAX.into(),
        (Object::Double(_), "MIN_VALUE") => f64::from_bits(1).into(),
        (Object::Double(_), "MIN_NORMAL") => f64::MIN_POSITIVE.into(),
        (Object::Double(_), "POSITIVE_INFINITY") => f64::INFINITY.into(),
        (Object::Double(_), "NEGATIVE_INFINITY") => f64::NEG_INFINITY.into(),
        (Object::Double(_), "MAX_EXPONENT") => 1023.into(),
        (Object::Double(_), "MIN_EXPONENT") => (-1022).into(),
        (Object::Double(_), "SIZE") => 64.into(),
        (Object::Double(_), "BYTES") => 8.into(),
        (Object::Float(_), "MAX_VALUE") => f32::MAX.into(),
        (Object::Float(_), "MIN_VALUE") => f32::from_bits(1).into(),
        (Object::Float(_), "MIN_NORMAL") => f32::MIN_POSITIVE.into(),
        (Object::Float(_), "POSITIVE_INFINITY") => f32::INFINITY.into(),
        (Object::Float(_), "NEGATIVE_INFINITY") => f32::NEG_INFINITY.into(),
        (Object::Float(_), "SIZE") => 32.into(),
        (Object::Float(_), "BYTES") => 4.into(),
        (Object::Bool(_), "TRUE") => true.into(),
        (Object::Bool(_), "FALSE") => false.into(),
        _ => return None,
    })
}

fn array_index(name: &Object) -> Option<usize> {
    match name {
        index if index.is_number() => usize::try_from(index.number_to_i32()).ok(),
        _ => None,
    }
}

/// `object[name] = value`
pub fn set_property(object: &Object, name: Object, value: Object) -> Result<()> {
    match object {
        Object::Map(_) => put(object, &name, &value).map(drop),
        Object::Array(array) => {
            let fits = match array.element {
                ElementType::Bool => accepts('Z', &value),
                ElementType::Int => accepts('I', &value),
                ElementType::Double => accepts('D', &value),
                ElementType::String => accepts(TEXT, &value),
                ElementType::Other(_) => false,
            };
            let value = match array.element {
                ElementType::Int => convert('I', &value),
                ElementType::Double => convert('D', &value),
                _ => value,
            };
            let mut items = array.items.borrow_mut();
            match array_index(&name).and_then(|index| items.get_mut(index)).filter(|_| fits) {
                Some(place) => *place = value,
                None => fail!("property '{name}' cannot be set"),
            }
            Ok(())
        }
        _ => fail!("property '{name}' cannot be set"),
    }
}

fn simple_class(name: &str) -> Option<&str> {
    let packages = ["java.lang.", "java.util."];
    packages.iter().find_map(|package| name.strip_prefix(package)).or((!name.contains('.')).then_some(name))
}

/// `new('class', arguments)`. `None` when the class or its constructor is not available.
pub fn construct(class: &str, arguments: &[Object]) -> Result<Option<Object>> {
    let table: &[Method] = match simple_class(class) {
        Some("Integer") => &[("", "T", |_, a| Ok(parse_int(&a[0], 10)?.into())), ("", "I", |_, a| Ok(a[0].clone()))],
        Some("Long") => &[("", "T", |_, a| Ok(parse_long(&a[0], 10)?.into())), ("", "J", |_, a| Ok(a[0].clone()))],
        Some("Short") => &[
            ("", "T", |_, a| Ok(Object::Short(parse_whole(text(required(&a[0])?), 10, -32768, 32767)? as i16))),
            ("", "S", |_, a| Ok(a[0].clone())),
        ],
        Some("Byte") => &[
            ("", "T", |_, a| Ok(Object::Byte(parse_whole(text(required(&a[0])?), 10, -128, 127)? as i8))),
            ("", "B", |_, a| Ok(a[0].clone())),
        ],
        Some("Double") => &[("", "T", |_, a| Ok(parse_double(&a[0])?.into())), ("", "D", |_, a| Ok(a[0].clone()))],
        Some("Float") => &[
            ("", "T", |_, a| Ok(parse_float(&a[0])?.into())),
            ("", "F", |_, a| Ok(a[0].clone())),
            ("", "D", |_, a| Ok((double(&a[0]) as f32).into())),
        ],
        Some("Boolean") => {
            &[("", "T", |_, a| Ok(text(&a[0]).eq_ignore_ascii_case("true").into())), ("", "Z", |_, a| Ok(a[0].clone()))]
        }
        Some("Character") => &[("", "C", |_, a| Ok(a[0].clone()))],
        Some("String") => &[
            ("", "", |_, _| Ok("".into())),
            ("", "T", |_, a| Ok(required(&a[0])?.clone())),
            ("", "V", |_, a| Ok(from_chars(required(&a[0])?))),
        ],
        Some("Date") => &[
            ("", "", |_, _| Ok(Date::now().into())),
            ("", "J", |_, a| Ok(Date::new(long(&a[0])).into())),
            ("", "III", |_, a| Ok(from_int_fields(a))),
            ("", "IIIII", |_, a| Ok(from_int_fields(a))),
            ("", "IIIIII", |_, a| Ok(from_int_fields(a))),
        ],
        Some("HashMap") => &[("", "", |_, _| Ok(new_map(false))), ("", "I", |_, _| Ok(new_map(false)))],
        Some("LinkedHashMap") => &[("", "", |_, _| Ok(new_map(true))), ("", "I", |_, _| Ok(new_map(true)))],
        _ => return Ok(None),
    };
    // Only the full name is a class of the sandbox.
    if !class.contains('.') {
        return Ok(None);
    }
    let table: &'static [Method] = table;
    invoke(&[table], &Object::Null, "", arguments)
}

/// Missing hours, minutes and seconds are zero.
fn from_int_fields(arguments: &[Object]) -> Object {
    let mut fields = [0; 6];
    for (field, argument) in fields.iter_mut().zip(arguments) {
        *field = long(argument);
    }
    Date::new(from_fields(fields)).into()
}

fn new_map(linked: bool) -> Object {
    Object::Map(Rc::new(Map { linked, ..Map::default() }))
}

/// `value instanceof class`, with the class given by name.
pub fn is_instance(value: &Object, class: &Object) -> bool {
    if value.is_null() || class.is_null() {
        return false;
    }
    let class = class.to_string();
    let class = class.as_str();
    match class {
        "java.lang.Object" => true,
        "java.lang.Number" => value.is_number(),
        "java.lang.CharSequence" => matches!(value, Object::String(_)),
        "java.lang.Comparable" => {
            value.is_number()
                || matches!(value, Object::String(_) | Object::Bool(_) | Object::Char(_) | Object::Date(_))
        }
        "java.util.Map" | "java.util.HashMap" => matches!(value, Object::Map(_)),
        "java.util.List" => matches!(value, Object::List(_)),
        "java.util.Set" => matches!(value, Object::Set(_)),
        "java.util.Collection" | "java.lang.Iterable" => {
            matches!(value, Object::List(_) | Object::Set(_) | Object::Range(..))
        }
        // JEXL finds only classes of the JDK.
        class => class.starts_with("java.") && value.class_name() == class,
    }
}
