// Ported from Apache Commons JEXL 3.7.1 (https://commons.apache.org/proper/commons-jexl/),
// Copyright 2001-2026 The Apache Software Foundation, Apache License 2.0. Modified: rewritten in Rust.

//! JEXL's operators in strict mode: how types mix, and when a result becomes an `Integer` again.

use std::cmp::Ordering;
use std::rc::Rc;

use fleet_core::java;

use crate::decimal::Decimal;
use crate::error::{Error, Result, fail};
use crate::object::{MAX_TEXT, Object, contains};
use crate::pattern::Pattern;

/// JEXL refuses to let a `BigInteger` pass 34 decimal digits.
const MAX_BITS: u32 = 114;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    And,
    Or,
    Xor,
    ShiftLeft,
    ShiftRight,
    ShiftRightUnsigned,
    Equal,
    NotEqual,
    StrictEqual,
    StrictNotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    Matches,
    NotMatches,
    StartsWith,
    NotStartsWith,
    EndsWith,
    NotEndsWith,
    Range,
}

impl Operator {
    /// Whether it stands on the same level as `<` and `=~`.
    pub fn is_relational(self) -> bool {
        matches!(
            self,
            Self::Less
                | Self::LessOrEqual
                | Self::Greater
                | Self::GreaterOrEqual
                | Self::Matches
                | Self::NotMatches
                | Self::StartsWith
                | Self::NotStartsWith
                | Self::EndsWith
                | Self::NotEndsWith
        )
    }

    /// Whether a variable that is null is an error right where it is read.
    pub fn is_strict(self) -> bool {
        !matches!(
            self,
            Self::Equal
                | Self::NotEqual
                | Self::StrictEqual
                | Self::StrictNotEqual
                | Self::Matches
                | Self::NotMatches
                | Self::Range
                | Self::ShiftLeft
                | Self::ShiftRight
                | Self::ShiftRightUnsigned
        )
    }

    /// Whether a null operand is an error at all.
    fn refuses_null(self) -> bool {
        !matches!(
            self,
            Self::Equal
                | Self::NotEqual
                | Self::StrictEqual
                | Self::StrictNotEqual
                | Self::Matches
                | Self::NotMatches
                | Self::StartsWith
                | Self::NotStartsWith
                | Self::EndsWith
                | Self::NotEndsWith
        )
    }

    pub fn apply(self, left: &Object, right: &Object) -> Result<Object> {
        if self.refuses_null() && (left.is_null() || right.is_null()) {
            return Err(Error::null_operand());
        }
        let compared = |test: fn(Ordering) -> bool| Ok(Object::Bool(test(compare(left, right, false)?)));
        Ok(match self {
            Self::Add => add(left, right)?,
            Self::Subtract | Self::Multiply | Self::Divide | Self::Modulo => calculate(self, left, right)?,
            Self::And => Object::Long(to_long(left)? & to_long(right)?),
            Self::Or => Object::Long(to_long(left)? | to_long(right)?),
            Self::Xor => Object::Long(to_long(left)? ^ to_long(right)?),
            Self::ShiftLeft => Object::Long(to_long(left)?.wrapping_shl(to_integer(right)? as u32)),
            Self::ShiftRight => Object::Long(to_long(left)?.wrapping_shr(to_integer(right)? as u32)),
            Self::ShiftRightUnsigned => {
                Object::Long((to_long(left)? as u64).wrapping_shr(to_integer(right)? as u32) as i64)
            }
            Self::Equal => Object::Bool(equals(left, right)?),
            Self::NotEqual => Object::Bool(!equals(left, right)?),
            Self::StrictEqual => Object::Bool(left.java_equals(right)),
            Self::StrictNotEqual => Object::Bool(!left.java_equals(right)),
            Self::Less => compared(Ordering::is_lt)?,
            Self::LessOrEqual => compared(Ordering::is_le)?,
            Self::Greater => compared(Ordering::is_gt)?,
            Self::GreaterOrEqual => compared(Ordering::is_ge)?,
            Self::Matches => Object::Bool(matches(left, right)?),
            Self::NotMatches => Object::Bool(!matches(left, right)?),
            Self::StartsWith => Object::Bool(affix(left, right, |text, part| text.starts_with(part))?),
            Self::NotStartsWith => Object::Bool(!affix(left, right, |text, part| text.starts_with(part))?),
            Self::EndsWith => Object::Bool(affix(left, right, |text, part| text.ends_with(part))?),
            Self::NotEndsWith => Object::Bool(!affix(left, right, |text, part| text.ends_with(part))?),
            Self::Range => {
                let (from, to) = (to_long(left)?, to_long(right)?);
                let small = i32::try_from(from).is_ok() && i32::try_from(to).is_ok();
                Object::Range(from, to, small)
            }
        })
    }
}

/// `Long` for whole numbers and booleans.
fn as_long(value: &Object) -> Option<i64> {
    match value {
        Object::Bool(value) => Some(*value as i64),
        other => other.as_whole(),
    }
}

/// `Integer`, `Long`, `Byte`, `Short` or `Character`.
fn is_numberable(value: &Object) -> bool {
    value.as_whole().is_some() || matches!(value, Object::Char(_))
}

fn is_floating(value: &Object) -> bool {
    matches!(value, Object::Float(_) | Object::Double(_))
}

/// A float, or text that is written like one: `^[+-]?\d*(\.\d*)?([eE][+-]?\d+)?$` with a point or an exponent.
fn is_floating_number(value: &Object) -> bool {
    let Object::String(text) = value else { return is_floating(value) };
    let text = text.strip_prefix(['+', '-']).unwrap_or(text);
    let (mantissa, exponent) = match text.find(['e', 'E']) {
        Some(index) => (&text[..index], Some(&text[index + 1..])),
        None => (text, None),
    };
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    let exponent_fits = exponent.is_none_or(|exponent| {
        let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        !exponent.is_empty() && digits(exponent)
    });
    let mantissa_fits = match mantissa.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(mantissa) && exponent.is_some(),
    };
    mantissa_fits && exponent_fits
}

/// Back to an `Integer` where it fits, unless a `Long` took part.
fn narrow(left: &Object, right: &Object, value: i64) -> Object {
    match i32::try_from(value) {
        Ok(small) if !matches!(left, Object::Long(_)) && !matches!(right, Object::Long(_)) => Object::Int(small),
        _ => Object::Long(value),
    }
}

fn narrow_big(left: &Object, right: &Object, value: i128) -> Object {
    if is_numberable(left) || is_numberable(right) {
        if let Ok(small) = i32::try_from(value) {
            return Object::Int(small);
        }
        if let Ok(long) = i64::try_from(value) {
            return Object::Long(long);
        }
    }
    Object::BigInteger(value)
}

fn bits(value: i128) -> u32 {
    let magnitude = if value < 0 { !value } else { value };
    i128::BITS - magnitude.leading_zeros()
}

fn check_bits(value: i128) -> Result<i128> {
    if bits(value) > MAX_BITS {
        fail!("BigInteger precision exceeded");
    }
    Ok(value)
}

fn add(left: &Object, right: &Object) -> Result<Object> {
    let text = matches!(left, Object::String(_)) || matches!(right, Object::String(_));
    if !text && let Ok(sum) = calculate(Operator::Add, left, right) {
        return Ok(sum);
    }
    let result = to_text(left)? + &to_text(right)?;
    if result.len() > MAX_TEXT {
        fail!("text is too long");
    }
    Ok(result.into())
}

/// `+`, `-`, `*`, `/` and `%` on numbers.
fn calculate(operator: Operator, left: &Object, right: &Object) -> Result<Object> {
    use Operator::{Add, Divide, Multiply, Subtract};
    let divides = matches!(operator, Divide | Operator::Modulo);
    if let (Some(a), Some(b)) = (as_long(left), as_long(right)) {
        if divides && b == 0 {
            fail!("division by zero");
        }
        let (exact, wide) = match operator {
            Add => (a.checked_add(b), a as i128 + b as i128),
            Subtract => (a.checked_sub(b), a as i128 - b as i128),
            Multiply => (a.checked_mul(b), a as i128 * b as i128),
            Divide => return Ok(narrow(left, right, a.wrapping_div(b))),
            _ => return Ok(narrow(left, right, a.wrapping_rem(b))),
        };
        return Ok(exact.map_or(Object::BigInteger(wide), |value| narrow(left, right, value)));
    }
    if matches!(left, Object::Decimal(_)) || matches!(right, Object::Decimal(_)) {
        let (a, b) = (to_decimal(left)?, to_decimal(right)?);
        if divides && b.is_zero() {
            fail!("division by zero");
        }
        return Ok(Object::Decimal(Rc::new(match operator {
            Add => a.add(&b)?,
            Subtract => a.add(&b.negate())?,
            Multiply => a.multiply(&b),
            Divide => a.divide(&b)?,
            _ => a.remainder(&b)?,
        })));
    }
    if is_floating_number(left) || is_floating_number(right) {
        let (a, b) = (to_double(left)?, to_double(right)?);
        if divides && b == 0.0 {
            fail!("division by zero");
        }
        return Ok(Object::Double(match operator {
            Add => a + b,
            Subtract => a - b,
            Multiply => a * b,
            Divide => a / b,
            _ => a % b,
        }));
    }
    let (a, b) = (to_big_integer(left)?, to_big_integer(right)?);
    let result = match operator {
        Add => a.checked_add(b).map(check_bits).transpose()?,
        Subtract => a.checked_sub(b).map(check_bits).transpose()?,
        Multiply if bits(a) + bits(b) > MAX_BITS => None,
        Multiply => a.checked_mul(b),
        _ if b == 0 => fail!("division by zero"),
        Divide => a.checked_div(b),
        _ if b < 0 => fail!("BigInteger: modulus not positive"),
        _ => a.checked_rem_euclid(b),
    };
    match result {
        Some(result) => Ok(narrow_big(left, right, result)),
        None => fail!("BigInteger precision exceeded"),
    }
}

/// JEXL `==`.
pub fn equals(left: &Object, right: &Object) -> Result<bool> {
    match (left, right) {
        (Object::Null, Object::Null) => Ok(true),
        (Object::Null, _) | (_, Object::Null) => Ok(false),
        (Object::Bool(_), _) | (_, Object::Bool(_)) => Ok(to_boolean(left)? == to_boolean(right)?),
        _ => Ok(is_same(left, right) || compare(left, right, true)? == Ordering::Equal),
    }
}

/// The same object in memory. Java shares small boxed numbers, but those are equal anyway.
fn is_same(left: &Object, right: &Object) -> bool {
    match (left, right) {
        (Object::List(a), Object::List(b)) | (Object::Set(a), Object::Set(b)) => Rc::ptr_eq(a, b),
        (Object::Map(a), Object::Map(b)) => Rc::ptr_eq(a, b),
        (Object::Array(a), Object::Array(b)) => Rc::ptr_eq(a, b),
        (Object::Opaque(a), Object::Opaque(b)) => a == b,
        _ => false,
    }
}

/// Order of two values. NaN is below everything, and equal to itself.
fn compare(left: &Object, right: &Object, for_equality: bool) -> Result<Ordering> {
    match compare_converted(left, right) {
        Ok(Some(order)) => return Ok(order),
        Ok(None) => {}
        // Text that is no number does not equal one. Any other failure ends the comparison.
        Err(Conversion::Coercion) => {}
        Err(Conversion::Other(error)) => return Err(error),
    }
    if for_equality {
        return Ok(if left.java_equals(right) { Ordering::Equal } else { Ordering::Less });
    }
    if is_same(left, right) {
        return Ok(Ordering::Equal);
    }
    match (left, right) {
        (Object::Date(a), Object::Date(b)) => Ok(a.cmp(b)),
        (Object::Bool(a), Object::Bool(b)) => Ok(a.cmp(b)),
        (Object::String(a), Object::String(b)) => Ok(compare_text(a, b)),
        _ => fail!("Object comparison: ({} with {})", left.type_name(), right.type_name()),
    }
}

enum Conversion {
    Coercion,
    Other(Error),
}

fn compare_converted(left: &Object, right: &Object) -> std::result::Result<Option<Ordering>, Conversion> {
    let either = |test: fn(&Object) -> bool| test(left) || test(right);
    let failed = |_: Error| Conversion::Coercion;
    if either(|value| matches!(value, Object::Decimal(_))) {
        let (a, b) = (to_decimal(left).map_err(failed)?, to_decimal(right).map_err(failed)?);
        return a.compare(&b).map(Some).map_err(Conversion::Other);
    }
    if either(|value| matches!(value, Object::BigInteger(_))) {
        let (a, b) = (to_big_integer(left).map_err(failed)?, to_big_integer(right).map_err(failed)?);
        return Ok(Some(a.cmp(&b)));
    }
    if either(is_floating) {
        let (a, b) = (to_double(left).map_err(failed)?, to_double(right).map_err(failed)?);
        return Ok(Some(match (a.is_nan(), b.is_nan()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            // Java puts -0.0 below 0.0.
            _ => a.total_cmp(&b),
        }));
    }
    if either(is_numberable) {
        let (a, b) = (to_long(left).map_err(failed)?, to_long(right).map_err(failed)?);
        return Ok(Some(a.cmp(&b)));
    }
    if either(|value| matches!(value, Object::String(_))) {
        return Ok(Some(compare_text(&to_text(left).map_err(failed)?, &to_text(right).map_err(failed)?)));
    }
    Ok(None)
}

/// Java `String.compareTo`, by UTF-16 units.
pub fn compare_text(left: &str, right: &str) -> Ordering {
    left.encode_utf16().cmp(right.encode_utf16())
}

/// `left =~ right`: matches a pattern, or is in a collection.
fn matches(value: &Object, container: &Object) -> Result<bool> {
    if value.is_null() || container.is_null() {
        return Ok(value.is_null() && container.is_null());
    }
    let items = |value: &Object| match value {
        Object::Array(array) => Some(array.items.borrow().clone()),
        Object::List(items) | Object::Set(items) => Some(items.to_vec()),
        _ => None,
    };
    match container {
        Object::Pattern(pattern) => return pattern.matches(&value.to_limited_string()?),
        Object::String(pattern) => return Pattern::compile(pattern)?.matches(&value.to_limited_string()?),
        Object::Map(map) => {
            let has = |key: &Object| map.entries.borrow().iter().any(|(name, _)| key.java_equals(name));
            return Ok(match value {
                Object::Map(keys) => keys.entries.borrow().iter().all(|(key, _)| has(key)),
                key => has(key),
            });
        }
        Object::Range(from, to, small) => {
            let (low, high) = (*from.min(to), *from.max(to));
            let has = |item: &Object| match item {
                Object::Int(item) => *small && (low..=high).contains(&i64::from(*item)),
                Object::Long(item) => !small && (low..=high).contains(item),
                _ => false,
            };
            return Ok(match value {
                Object::Range(a, b, inner) => {
                    let item = |value: i64| if *inner { Object::Int(value as i32) } else { Object::Long(value) };
                    has(&item(*a)) && has(&item(*b))
                }
                value => items(value).map_or_else(|| has(value), |items| items.iter().all(has)),
            });
        }
        _ => {}
    }
    match (items(container), items(value)) {
        (Some(container), Some(values)) => Ok(values.iter().all(|value| contains(&container, value))),
        (Some(container), None) => Ok(contains(&container, value)),
        (None, _) => equals(container, value),
    }
}

fn affix(left: &Object, right: &Object, test: impl Fn(&str, &str) -> bool) -> Result<bool> {
    match (left, right) {
        (Object::Null, Object::Null) => Ok(true),
        (Object::Null, _) | (_, Object::Null) => Ok(false),
        (Object::String(text), part) => Ok(test(text, &to_text(part)?)),
        _ => equals(left, right),
    }
}

/// JEXL's text of a value: nothing for NaN.
fn to_text(value: &Object) -> Result<String> {
    match value {
        Object::Double(value) if value.is_nan() => Ok(String::new()),
        other => other.to_limited_string(),
    }
}

pub fn to_boolean(value: &Object) -> Result<bool> {
    match value {
        Object::Null => Err(Error::null_operand()),
        Object::Bool(value) => Ok(*value),
        Object::String(text) => Ok(!text.is_empty() && &**text != "false"),
        other => Ok(other.as_f64().is_none_or(|number| !number.is_nan() && number != 0.0)),
    }
}

fn parse_text(text: &str) -> Result<f64> {
    if text.is_empty() {
        return Ok(f64::NAN);
    }
    java::parse_double(text).map_err(|_| Error::new(format!("Double coercion: ({text})")))
}

fn to_double(value: &Object) -> Result<f64> {
    match value {
        Object::Null => Err(Error::null_operand()),
        Object::Bool(value) => Ok(*value as i32 as f64),
        Object::String(text) => parse_text(text),
        Object::Char(unit) => Ok(*unit as f64),
        other => match other.as_f64() {
            Some(value) => Ok(value),
            None => fail!("Double coercion: {}", other.type_name()),
        },
    }
}

fn to_long(value: &Object) -> Result<i64> {
    match value {
        Object::Null => Err(Error::null_operand()),
        Object::Bool(value) => Ok(*value as i64),
        Object::String(text) => {
            let number = parse_text(text)?;
            if number.is_nan() || number == number.floor() {
                return Ok(number as i64);
            }
            fail!("Long coercion: ({text})")
        }
        Object::Char(unit) => Ok(*unit as i64),
        other => match other.number_to_i64() {
            Some(value) => Ok(value),
            None => fail!("Long coercion: {}", other.type_name()),
        },
    }
}

fn to_integer(value: &Object) -> Result<i32> {
    match value {
        Object::Double(value) => Ok(*value as i32),
        Object::Float(value) => Ok(*value as i32),
        Object::String(_) => {
            let value = to_long(value)?;
            i32::try_from(value).map_err(|_| Error::new(format!("Int coercion: ({value})")))
        }
        other => to_long(other).map(|value| value as i32),
    }
}

fn to_big_integer(value: &Object) -> Result<i128> {
    match value {
        Object::BigInteger(value) => Ok(*value),
        Object::String(text) if text.is_empty() => Ok(0),
        Object::String(text) => {
            let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                fail!("BigInteger coercion: ({text})");
            }
            match text.parse() {
                Ok(value) => check_bits(value),
                Err(_) => fail!("BigInteger precision exceeded"),
            }
        }
        other => to_long(other).map(i128::from),
    }
}

fn to_decimal(value: &Object) -> Result<Decimal> {
    let parse = |text: &str| match Decimal::parse(text) {
        Some(value) => Ok(value.round()),
        None => fail!("BigDecimal coercion: ({text})"),
    };
    match value {
        Object::Null => Err(Error::null_operand()),
        Object::Decimal(value) => Ok((**value).clone()),
        Object::Double(value) if value.is_nan() => Ok(Decimal::from_integer(0)),
        Object::Bool(value) => parse(if *value { "1.0" } else { "0.0" }),
        Object::Char(unit) => Ok(Decimal::from_integer(*unit as i128)),
        Object::String(text) if text.is_empty() => Ok(Decimal::from_integer(0)),
        Object::String(text) => parse(text),
        other if other.is_number() => parse(&other.to_string()),
        other => fail!("BigDecimal coercion: {}", other.type_name()),
    }
}

pub fn not(value: &Object) -> Result<Object> {
    Ok(Object::Bool(!to_boolean(value)?))
}

pub fn complement(value: &Object) -> Result<Object> {
    Ok(Object::Long(!to_long(value)?))
}

pub fn negate(value: &Object) -> Result<Object> {
    Ok(match value {
        Object::Null => return Err(Error::null_operand()),
        Object::Bool(value) => Object::Bool(!value),
        Object::Byte(value) => Object::Byte(value.wrapping_neg()),
        Object::Short(value) => Object::Short(value.wrapping_neg()),
        Object::Int(value) => Object::Int(value.wrapping_neg()),
        Object::Long(value) => Object::Long(value.wrapping_neg()),
        Object::BigInteger(value) => Object::BigInteger(value.wrapping_neg()),
        Object::Float(value) => Object::Float(-value),
        Object::Double(value) => Object::Double(-value),
        Object::Decimal(value) => Object::Decimal(Rc::new(value.negate())),
        other => fail!("Object negate: ({})", other.type_name()),
    })
}

pub fn positivize(value: &Object) -> Result<Object> {
    Ok(match value {
        Object::Null => return Err(Error::null_operand()),
        Object::Char(value) => Object::Int(*value as i32),
        Object::Byte(value) => Object::Int(*value as i32),
        Object::Short(value) => Object::Int(*value as i32),
        value if value.is_number() || matches!(value, Object::Bool(_)) => value.clone(),
        other => fail!("Object positivize: ({})", other.type_name()),
    })
}

/// `++` and `--`.
pub fn increment(value: &Object, by: i8) -> Result<Object> {
    Ok(match value {
        Object::Null => return Err(Error::null_operand()),
        Object::Byte(value) => Object::Byte(value.wrapping_add(by)),
        Object::Short(value) => Object::Short(value.wrapping_add(by as i16)),
        Object::Int(value) => Object::Int(value.wrapping_add(by as i32)),
        Object::Long(value) => Object::Long(value.wrapping_add(by as i64)),
        Object::BigInteger(value) => Object::BigInteger(value.wrapping_add(by as i128)),
        Object::Float(value) => Object::Float(value + by as f32),
        Object::Double(value) => Object::Double(value + by as f64),
        Object::Decimal(value) => Object::Decimal(Rc::new(value.add(&Decimal::from_integer(by as i128))?)),
        other => fail!("Object increment: ({})", other.type_name()),
    })
}

/// JEXL `size`: 0 for null and for values without a size.
pub fn size(value: &Object) -> i32 {
    match value {
        Object::String(text) => java::len(text),
        Object::Array(array) => array.items.borrow().len() as i32,
        Object::List(items) | Object::Set(items) => items.len() as i32,
        Object::Map(map) => map.entries.borrow().len() as i32,
        Object::Range(from, to, _) => i32::try_from((*from as i128 - *to as i128).abs() + 1).unwrap_or(i32::MAX),
        _ => 0,
    }
}

/// JEXL `empty`: null, zero, NaN, and collections or text without content.
pub fn is_empty(value: &Object) -> bool {
    match value {
        Object::Null => true,
        Object::String(_) | Object::Array(_) | Object::List(_) | Object::Set(_) | Object::Map(_) => size(value) == 0,
        other => other.as_f64().is_some_and(|number| number.is_nan() || number == 0.0),
    }
}

/// The smallest type that holds a whole number, for finding methods: 128 is a `Short` and 2.0 a `Byte`.
pub fn narrow_argument(value: &Object) -> Object {
    let whole = match value {
        Object::Double(number) if *number as i64 as f64 != *number => return value.clone(),
        Object::Float(number) if *number as i64 as f32 != *number => return value.clone(),
        Object::Decimal(number) => match number.to_exact_i64() {
            Some(whole) => Some(whole),
            None => return Object::Double(number.to_f64()),
        },
        Object::BigInteger(number) => i64::try_from(*number).ok(),
        other => other.number_to_i64(),
    };
    let Some(whole) = whole else { return value.clone() };
    if let Ok(value) = i8::try_from(whole) {
        Object::Byte(value)
    } else if let Ok(value) = i16::try_from(whole) {
        Object::Short(value)
    } else if let Ok(value) = i32::try_from(whole) {
        Object::Int(value)
    } else if matches!(value, Object::Decimal(_) | Object::BigInteger(_)) {
        value.clone()
    } else {
        Object::Long(whole)
    }
}
