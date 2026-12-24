//! Values that expressions work with. They keep Java's types apart, because JEXL's rules depend on them.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use fleet_core::date::Date;
use fleet_core::java;
use fleet_core::model::Value;
use serde_json::json;

use crate::decimal::Decimal;
use crate::error::{Error, Result, fail};
use crate::interpreter::Closure;
use crate::pattern::Pattern;

/// Longest text that an expression may make.
pub(crate) const MAX_TEXT: usize = 1 << 20;

/// Result of an expression, or a variable for one.
#[derive(Clone, Debug)]
pub enum Object {
    Null,
    Bool(bool),
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    /// Java `BigInteger`. JEXL never lets one grow beyond 127 bits.
    BigInteger(i128),
    Float(f32),
    Double(f64),
    Decimal(Rc<Decimal>),
    /// One UTF-16 unit.
    Char(u16),
    String(Rc<str>),
    Date(Date),
    Pattern(Arc<Pattern>),
    Array(Rc<Array>),
    List(Rc<Vec<Object>>),
    Set(Rc<Vec<Object>>),
    Map(Rc<Map>),
    /// `1..5`, both ends included. The flag tells `Integer` from `Long`.
    Range(i64, i64, bool),
    Closure(Rc<Closure>),
    /// What a `catch` block receives.
    Exception(Rc<Error>),
    /// An object without any usable members, known by its class name.
    Opaque(&'static str),
}

/// Element type of an array. Traccar's sandbox lets expressions look into only some of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementType {
    Bool,
    Int,
    Double,
    String,
    Other(&'static str),
}

#[derive(Debug)]
pub struct Array {
    pub element: ElementType,
    pub items: RefCell<Vec<Object>>,
}

/// Java `HashMap`, or `LinkedHashMap` when `linked`.
#[derive(Debug, Default)]
pub struct Map {
    pub linked: bool,
    pub entries: RefCell<Vec<(Object, Object)>>,
}

impl Object {
    pub fn string(text: impl Into<Rc<str>>) -> Self {
        Self::String(text.into())
    }

    /// A Java `List`. Traccar's sandbox lets expressions ask only for its size and what it contains.
    pub fn list(items: Vec<Object>) -> Self {
        Self::List(Rc::new(items))
    }

    /// An object that only passes through, such as a `Network`.
    pub fn opaque(class_name: &'static str) -> Self {
        Self::Opaque(class_name)
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Any Java `Number` as a double. `None` for other types.
    pub fn as_f64(&self) -> Option<f64> {
        Some(match self {
            Self::Byte(v) => *v as f64,
            Self::Short(v) => *v as f64,
            Self::Int(v) => *v as f64,
            Self::Long(v) => *v as f64,
            Self::BigInteger(v) => *v as f64,
            Self::Float(v) => *v as f64,
            Self::Double(v) => *v,
            Self::Decimal(v) => v.to_f64(),
            _ => return None,
        })
    }

    /// `Byte`, `Short`, `Integer` or `Long`.
    pub(crate) fn as_whole(&self) -> Option<i64> {
        Some(match self {
            Self::Byte(v) => *v as i64,
            Self::Short(v) => *v as i64,
            Self::Int(v) => *v as i64,
            Self::Long(v) => *v,
            _ => return None,
        })
    }

    /// Java `Number.longValue()`.
    pub(crate) fn number_to_i64(&self) -> Option<i64> {
        match self {
            Self::BigInteger(v) => Some(*v as i64),
            Self::Float(v) => Some(*v as i64),
            Self::Double(v) => Some(*v as i64),
            Self::Decimal(v) => Some(v.to_i64()),
            other => other.as_whole(),
        }
    }

    /// Java `Number.intValue()`.
    pub(crate) fn number_to_i32(&self) -> i32 {
        match self {
            Self::Float(v) => *v as i32,
            Self::Double(v) => *v as i32,
            other => other.number_to_i64().unwrap_or_default() as i32,
        }
    }

    pub(crate) fn is_number(&self) -> bool {
        self.as_f64().is_some()
    }

    /// The simple name of the Java class, such as `Integer`.
    pub fn type_name(&self) -> &'static str {
        self.class_name().rsplit('.').next().unwrap_or_default()
    }

    pub(crate) fn class_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "java.lang.Boolean",
            Self::Byte(_) => "java.lang.Byte",
            Self::Short(_) => "java.lang.Short",
            Self::Int(_) => "java.lang.Integer",
            Self::Long(_) => "java.lang.Long",
            Self::BigInteger(_) => "java.math.BigInteger",
            Self::Float(_) => "java.lang.Float",
            Self::Double(_) => "java.lang.Double",
            Self::Decimal(_) => "java.math.BigDecimal",
            Self::Char(_) => "java.lang.Character",
            Self::String(_) => "java.lang.String",
            Self::Date(_) => "java.util.Date",
            Self::Pattern(_) => "java.util.regex.Pattern",
            Self::Array(array) => match array.element {
                ElementType::Bool => "[Z",
                ElementType::Int => "[I",
                ElementType::Double => "[D",
                ElementType::String => "[Ljava.lang.String;",
                ElementType::Other(name) => name,
            },
            Self::List(_) => "java.util.ArrayList",
            Self::Set(_) => "java.util.HashSet",
            Self::Map(map) if map.linked => "java.util.LinkedHashMap",
            Self::Map(_) => "java.util.HashMap",
            Self::Range(_, _, true) => "org.apache.commons.jexl3.internal.IntegerRange",
            Self::Range(..) => "org.apache.commons.jexl3.internal.LongRange",
            Self::Closure(_) => "org.apache.commons.jexl3.internal.Closure",
            Self::Exception(_) => "org.apache.commons.jexl3.JexlException",
            Self::Opaque(name) => name,
        }
    }

    /// Whether both have the same Java class, as far as `===` can tell.
    pub(crate) fn same_class(&self, other: &Self) -> bool {
        self.class_name() == other.class_name()
    }

    /// Java `equals`.
    pub(crate) fn java_equals(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::BigInteger(a), Self::BigInteger(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
            (Self::Double(a), Self::Double(b)) => a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
            (Self::Decimal(a), Self::Decimal(b)) => a == b,
            (Self::Char(a), Self::Char(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Date(a), Self::Date(b)) => a == b,
            (Self::Array(a), Self::Array(b)) => Rc::ptr_eq(a, b),
            (Self::Pattern(a), Self::Pattern(b)) => Arc::ptr_eq(a, b),
            (Self::Closure(a), Self::Closure(b)) => Rc::ptr_eq(a, b),
            (Self::Exception(a), Self::Exception(b)) => Rc::ptr_eq(a, b),
            (Self::List(a), Self::List(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| a.java_equals(b))
            }
            (Self::Set(a), Self::Set(b)) => a.len() == b.len() && a.iter().all(|a| contains(b, a)),
            (Self::Map(a), Self::Map(b)) => {
                let (a, b) = (a.entries.borrow(), b.entries.borrow());
                a.len() == b.len()
                    && a.iter().all(|(k, v)| b.iter().any(|(key, value)| k.java_equals(key) && v.java_equals(value)))
            }
            (Self::Range(a, b, c), Self::Range(d, e, f)) => (a, b, c) == (d, e, f),
            _ => self.same_class(other) && self.as_whole().is_some() && self.as_whole() == other.as_whole(),
        }
    }

    /// Java `hashCode()`, for the order of `HashMap` and `HashSet`. Zero where Java's is not predictable.
    pub(crate) fn hash_code(&self) -> i32 {
        let long = |v: i64| (v ^ (v as u64 >> 32) as i64) as i32;
        match self {
            Self::Bool(v) => {
                if *v {
                    1231
                } else {
                    1237
                }
            }
            Self::Byte(_) | Self::Short(_) | Self::Int(_) => self.as_whole().unwrap_or_default() as i32,
            Self::Long(v) => long(*v),
            Self::Float(v) => v.to_bits() as i32,
            Self::Double(v) => long(v.to_bits() as i64),
            Self::Char(v) => *v as i32,
            Self::String(v) => string_hash(v),
            Self::Date(v) => long(v.millis()),
            Self::Map(map) => {
                let hash = |(key, value): &(Object, Object)| key.hash_code() ^ value.hash_code();
                map.entries.borrow().iter().map(hash).fold(0, i32::wrapping_add)
            }
            _ => 0,
        }
    }

    /// `toString()`, but an error when the text would be very long.
    pub(crate) fn to_limited_string(&self) -> Result<String> {
        struct Limited(String);
        impl fmt::Write for Limited {
            fn write_str(&mut self, text: &str) -> fmt::Result {
                if self.0.len() + text.len() > MAX_TEXT {
                    return Err(fmt::Error);
                }
                self.0.push_str(text);
                Ok(())
            }
        }
        let mut out = Limited(String::new());
        match fmt::Write::write_fmt(&mut out, format_args!("{self}")) {
            Ok(()) => Ok(out.0),
            Err(_) => fail!("text is too long"),
        }
    }

    /// As an attribute of a position. Types that attributes do not have become text.
    pub fn to_value(&self) -> Value {
        match self {
            Self::Bool(v) => Value::Bool(*v),
            Self::Byte(_) | Self::Short(_) | Self::Int(_) => Value::Int(self.as_whole().unwrap_or_default() as i32),
            Self::Long(v) => Value::Long(*v),
            Self::BigInteger(v) => i64::try_from(*v).map_or(Value::Double(*v as f64), Value::Long),
            Self::Float(v) => Value::Double(v.to_string().parse().unwrap_or(*v as f64)),
            Self::Double(v) => Value::Double(*v),
            Self::Decimal(v) => Value::Double(v.to_f64()),
            other => Value::String(other.to_string()),
        }
    }

    /// As Traccar's API writes it.
    pub fn to_json(&self) -> serde_json::Value {
        let list = |items: &[Object]| items.iter().map(Object::to_json).collect();
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Date(v) => json!(v.to_iso()),
            Self::Array(array) => list(&array.items.borrow()),
            Self::List(items) | Self::Set(items) => list(items),
            Self::Map(map) => {
                let entries = map.entries.borrow();
                entries.iter().map(|(key, value)| (key.to_string(), value.to_json())).collect()
            }
            other => json!(other.to_value()),
        }
    }
}

pub(crate) fn string_hash(text: &str) -> i32 {
    text.encode_utf16().fold(0i32, |hash, unit| hash.wrapping_mul(31).wrapping_add(unit as i32))
}

pub(crate) fn contains(items: &[Object], item: &Object) -> bool {
    items.iter().any(|other| item.java_equals(other))
}

/// Sorts entries as a Java `HashMap` that was made for `size` of them would return them.
pub(crate) fn hash_order<T>(items: &mut [T], size: usize, key: impl Fn(&T) -> &Object) {
    let capacity = size.max(1).next_power_of_two();
    // The table doubles when it is more than three quarters full.
    let capacity = if items.len() * 4 > capacity * 3 { capacity * 2 } else { capacity };
    items.sort_by_key(|item| {
        let hash = key(item).hash_code();
        (hash ^ (hash as u32 >> 16) as i32) as u32 as usize & (capacity - 1)
    });
}

impl Map {
    pub fn get(&self, key: &Object) -> Option<Object> {
        self.entries.borrow().iter().find(|(name, _)| key.java_equals(name)).map(|(_, value)| value.clone())
    }

    pub fn put(&self, key: Object, value: Object) -> Object {
        let mut entries = self.entries.borrow_mut();
        if let Some((_, old)) = entries.iter_mut().find(|(name, _)| key.java_equals(name)) {
            return std::mem::replace(old, value);
        }
        entries.push((key, value));
        if !self.linked {
            let count = entries.len();
            hash_order(&mut entries, count.max(12) * 4 / 3, |(key, _)| key);
        }
        Object::Null
    }
}

/// Java `toString()`.
impl fmt::Display for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |f: &mut fmt::Formatter<'_>, items: &[Object]| {
            f.write_str("[")?;
            for (i, item) in items.iter().enumerate() {
                write!(f, "{}{item}", if i > 0 { ", " } else { "" })?;
            }
            f.write_str("]")
        };
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(v) => write!(f, "{v}"),
            Self::Byte(v) => write!(f, "{v}"),
            Self::Short(v) => write!(f, "{v}"),
            Self::Int(v) => write!(f, "{v}"),
            Self::Long(v) => write!(f, "{v}"),
            Self::BigInteger(v) => write!(f, "{v}"),
            Self::Float(v) => f.write_str(&float_to_string(*v)),
            Self::Double(v) => f.write_str(&java::double_to_string(*v)),
            Self::Decimal(v) => write!(f, "{v}"),
            Self::Char(v) => f.write_str(&String::from_utf16_lossy(&[*v])),
            Self::String(v) => f.write_str(v),
            Self::Date(v) => write!(f, "{}", v.to_utc().format("%a %b %d %H:%M:%S UTC %Y")),
            Self::Pattern(v) => f.write_str(v.source()),
            Self::List(items) | Self::Set(items) => list(f, items),
            Self::Range(from, to, _) => write!(f, "{from}..{to}"),
            Self::Map(map) => {
                f.write_str("{")?;
                for (i, (key, value)) in map.entries.borrow().iter().enumerate() {
                    write!(f, "{}{key}={value}", if i > 0 { ", " } else { "" })?;
                }
                f.write_str("}")
            }
            Self::Closure(_) => f.write_str("function"),
            Self::Exception(error) => write!(f, "{}: {error}", self.class_name()),
            // Java adds a hash of the address, which is different every time.
            Self::Array(_) | Self::Opaque(_) => write!(f, "{}@0", self.class_name()),
        }
    }
}

/// Java `Float.toString`.
fn float_to_string(value: f32) -> String {
    if !value.is_finite() || value == 0.0 || (1e-3..1e7).contains(&value.abs()) {
        return if value.is_finite() { format!("{value:?}") } else { java::double_to_string(value as f64) };
    }
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let point = if mantissa.contains('.') { "" } else { ".0" };
    format!("{mantissa}{point}E{exponent}")
}

impl From<bool> for Object {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i32> for Object {
    fn from(value: i32) -> Self {
        Self::Int(value)
    }
}

impl From<i64> for Object {
    fn from(value: i64) -> Self {
        Self::Long(value)
    }
}

impl From<f32> for Object {
    fn from(value: f32) -> Self {
        Self::Float(value)
    }
}

impl From<f64> for Object {
    fn from(value: f64) -> Self {
        Self::Double(value)
    }
}

impl From<&str> for Object {
    fn from(value: &str) -> Self {
        Self::string(value)
    }
}

impl From<String> for Object {
    fn from(value: String) -> Self {
        Self::string(value)
    }
}

impl From<Date> for Object {
    fn from(value: Date) -> Self {
        Self::Date(value)
    }
}

impl<T: Into<Object>> From<Option<T>> for Object {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

impl From<&Value> for Object {
    fn from(value: &Value) -> Self {
        match value {
            Value::Bool(v) => Self::Bool(*v),
            Value::Int(v) => Self::Int(*v),
            Value::Long(v) => Self::Long(*v),
            Value::Double(v) => Self::Double(*v),
            Value::String(v) => Self::string(v.as_str()),
            Value::Json(v) => Self::from(v),
        }
    }
}

impl From<&serde_json::Value> for Object {
    fn from(value: &serde_json::Value) -> Self {
        match value {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Array(items) => Self::list(items.iter().map(Self::from).collect()),
            serde_json::Value::Object(fields) => {
                let entries = fields.iter().map(|(key, value)| (Self::string(key.as_str()), Self::from(value)));
                Self::Map(Rc::new(Map { linked: true, entries: RefCell::new(entries.collect()) }))
            }
            simple => Self::from(&Value::from(simple.clone())),
        }
    }
}
