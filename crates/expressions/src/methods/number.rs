//! Methods of boxed numbers, booleans and characters.

use fleet_core::java;

use super::math::{max, min};
use super::overload::Method;
use super::text::{change_case, is_java_blank};
use super::values::*;
use crate::error::{Result, fail};
use crate::object::Object;

pub fn parse_whole(value: &str, radix: i32, min: i64, max: i64) -> Result<i64> {
    let radix = u32::try_from(radix).ok().filter(|radix| (2..=36).contains(radix));
    let Some(radix) = radix else { fail!("NumberFormatException: radix out of range") };
    match i64::from_str_radix(value, radix) {
        Ok(number) if (min..=max).contains(&number) => Ok(number),
        _ => fail!("NumberFormatException: For input string: \"{value}\""),
    }
}

pub fn parse_int(value: &Object, radix: i32) -> Result<i32> {
    parse_whole(text(required(value)?), radix, i32::MIN.into(), i32::MAX.into()).map(|value| value as i32)
}

pub fn parse_long(value: &Object, radix: i32) -> Result<i64> {
    parse_whole(text(required(value)?), radix, i64::MIN, i64::MAX)
}

/// Java `Integer.decode`: `0x`, `#` or `0` tell the base.
fn decode(value: &Object, min: i64, max: i64) -> Result<i64> {
    let value = text(required(value)?);
    let (negative, digits) = match value.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, value.strip_prefix('+').unwrap_or(value)),
    };
    let hex = ["0x", "0X", "#"].iter().find_map(|prefix| digits.strip_prefix(prefix));
    let (radix, digits) = match hex {
        Some(digits) => (16, digits),
        None if digits.len() > 1 && digits.starts_with('0') => (8, &digits[1..]),
        None => (10, digits),
    };
    if digits.starts_with(['-', '+']) {
        fail!("NumberFormatException: sign character in wrong position");
    }
    let signed = if negative { format!("-{digits}") } else { digits.to_owned() };
    parse_whole(&signed, radix, min, max)
}

pub fn parse_double(value: &Object) -> Result<f64> {
    java::parse_double(text(required(value)?)).map_err(java_error)
}

pub fn parse_float(value: &Object) -> Result<f32> {
    let value = text(required(value)?).trim();
    let number = java::parse_double(value).map_err(java_error)?;
    // Parsing again avoids rounding twice.
    Ok(value.trim_end_matches(['f', 'F', 'd', 'D']).parse().unwrap_or(number as f32))
}

/// Text of a number in another base, with a sign.
fn in_radix(value: i64, radix: i32) -> String {
    let radix = if (2..=36).contains(&radix) { radix as u64 } else { 10 };
    let mut magnitude = value.unsigned_abs();
    let mut digits = Vec::new();
    while magnitude > 0 || digits.is_empty() {
        digits.push(char::from_digit((magnitude % radix) as u32, radix as u32).unwrap_or('0'));
        magnitude /= radix;
    }
    if value < 0 {
        digits.push('-');
    }
    digits.iter().rev().collect()
}

pub const OBJECT: &[Method] = &[
    ("toString", "", |t, _| Ok(t.to_limited_string()?.into())),
    ("equals", "O", |t, a| Ok(t.java_equals(&a[0]).into())),
    ("hashCode", "", |t, _| Ok(t.hash_code().into())),
];

pub const NUMBER: &[Method] = &[
    ("byteValue", "", |t, _| Ok(Object::Byte(t.number_to_i32() as i8))),
    ("shortValue", "", |t, _| Ok(Object::Short(t.number_to_i32() as i16))),
    ("intValue", "", |t, _| Ok(t.number_to_i32().into())),
    ("longValue", "", |t, _| Ok(t.number_to_i64().unwrap_or_default().into())),
    ("floatValue", "", |t, _| Ok(float(t).into())),
    ("doubleValue", "", |t, _| Ok(double(t).into())),
];

pub const INTEGER: &[Method] = &[
    ("parseInt", "T", |_, a| Ok(parse_int(&a[0], 10)?.into())),
    ("parseInt", "TI", |_, a| Ok(parse_int(&a[0], int(&a[1]))?.into())),
    ("parseUnsignedInt", "T", |_, a| Ok((parse_whole(text(required(&a[0])?), 10, 0, u32::MAX.into())? as i32).into())),
    ("parseUnsignedInt", "TI", |_, a| {
        Ok((parse_whole(text(required(&a[0])?), int(&a[1]), 0, u32::MAX.into())? as i32).into())
    }),
    ("valueOf", "T", |_, a| Ok(parse_int(&a[0], 10)?.into())),
    ("valueOf", "TI", |_, a| Ok(parse_int(&a[0], int(&a[1]))?.into())),
    ("valueOf", "I", |_, a| Ok(a[0].clone())),
    ("decode", "T", |_, a| Ok((decode(&a[0], i32::MIN.into(), i32::MAX.into())? as i32).into())),
    ("toString", "I", |_, a| Ok(a[0].to_string().into())),
    ("toString", "II", |_, a| Ok(in_radix(long(&a[0]), int(&a[1])).into())),
    ("toHexString", "I", |_, a| Ok(format!("{:x}", int(&a[0])).into())),
    ("toOctalString", "I", |_, a| Ok(format!("{:o}", int(&a[0])).into())),
    ("toBinaryString", "I", |_, a| Ok(format!("{:b}", int(&a[0])).into())),
    ("toUnsignedString", "I", |_, a| Ok((int(&a[0]) as u32).to_string().into())),
    ("toUnsignedString", "II", |_, a| Ok(in_radix(i64::from(int(&a[0]) as u32), int(&a[1])).into())),
    ("toUnsignedLong", "I", |_, a| Ok(i64::from(int(&a[0]) as u32).into())),
    ("bitCount", "I", |_, a| Ok((int(&a[0]).count_ones() as i32).into())),
    ("reverse", "I", |_, a| Ok(int(&a[0]).reverse_bits().into())),
    ("reverseBytes", "I", |_, a| Ok(int(&a[0]).swap_bytes().into())),
    ("rotateLeft", "II", |_, a| Ok(int(&a[0]).rotate_left(int(&a[1]) as u32 & 31).into())),
    ("rotateRight", "II", |_, a| Ok(int(&a[0]).rotate_right(int(&a[1]) as u32 & 31).into())),
    ("highestOneBit", "I", |_, a| {
        Ok(highest_bit(int(&a[0]) as u32 as u64).map_or(0, |bit| (1u32 << bit) as i32).into())
    }),
    ("lowestOneBit", "I", |_, a| Ok((int(&a[0]) & int(&a[0]).wrapping_neg()).into())),
    ("numberOfLeadingZeros", "I", |_, a| Ok((int(&a[0]).leading_zeros() as i32).into())),
    ("numberOfTrailingZeros", "I", |_, a| Ok((int(&a[0]).trailing_zeros() as i32).into())),
    ("signum", "I", |_, a| Ok(int(&a[0]).signum().into())),
    ("compare", "II", |_, a| Ok(sign(int(&a[0]).cmp(&int(&a[1]))))),
    // `Comparable` accepts anything, and then fails.
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "i", |t, a| Ok(sign(int(t).cmp(&int(required(&a[0])?))))),
    ("compareUnsigned", "II", |_, a| Ok(sign((int(&a[0]) as u32).cmp(&(int(&a[1]) as u32))))),
    ("sum", "II", |_, a| Ok(int(&a[0]).wrapping_add(int(&a[1])).into())),
    ("max", "II", |_, a| Ok(int(&a[0]).max(int(&a[1])).into())),
    ("min", "II", |_, a| Ok(int(&a[0]).min(int(&a[1])).into())),
    ("divideUnsigned", "II", |_, a| match int(&a[1]) as u32 {
        0 => fail!("ArithmeticException: / by zero"),
        divisor => Ok(((int(&a[0]) as u32 / divisor) as i32).into()),
    }),
    ("remainderUnsigned", "II", |_, a| match int(&a[1]) as u32 {
        0 => fail!("ArithmeticException: / by zero"),
        divisor => Ok(((int(&a[0]) as u32 % divisor) as i32).into()),
    }),
    ("hashCode", "I", |_, a| Ok(a[0].clone())),
];

fn highest_bit(value: u64) -> Option<u32> {
    value.checked_ilog2()
}

pub const LONG: &[Method] = &[
    ("parseLong", "T", |_, a| Ok(parse_long(&a[0], 10)?.into())),
    ("parseLong", "TI", |_, a| Ok(parse_long(&a[0], int(&a[1]))?.into())),
    ("valueOf", "T", |_, a| Ok(parse_long(&a[0], 10)?.into())),
    ("valueOf", "TI", |_, a| Ok(parse_long(&a[0], int(&a[1]))?.into())),
    ("valueOf", "J", |_, a| Ok(a[0].clone())),
    ("decode", "T", |_, a| Ok(decode(&a[0], i64::MIN, i64::MAX)?.into())),
    ("toString", "J", |_, a| Ok(a[0].to_string().into())),
    ("toString", "JI", |_, a| Ok(in_radix(long(&a[0]), int(&a[1])).into())),
    ("toHexString", "J", |_, a| Ok(format!("{:x}", long(&a[0])).into())),
    ("toOctalString", "J", |_, a| Ok(format!("{:o}", long(&a[0])).into())),
    ("toBinaryString", "J", |_, a| Ok(format!("{:b}", long(&a[0])).into())),
    ("toUnsignedString", "J", |_, a| Ok((long(&a[0]) as u64).to_string().into())),
    ("bitCount", "J", |_, a| Ok((long(&a[0]).count_ones() as i32).into())),
    ("reverse", "J", |_, a| Ok(long(&a[0]).reverse_bits().into())),
    ("reverseBytes", "J", |_, a| Ok(long(&a[0]).swap_bytes().into())),
    ("rotateLeft", "JI", |_, a| Ok(long(&a[0]).rotate_left(int(&a[1]) as u32 & 63).into())),
    ("rotateRight", "JI", |_, a| Ok(long(&a[0]).rotate_right(int(&a[1]) as u32 & 63).into())),
    ("highestOneBit", "J", |_, a| Ok(highest_bit(long(&a[0]) as u64).map_or(0, |bit| (1u64 << bit) as i64).into())),
    ("lowestOneBit", "J", |_, a| Ok((long(&a[0]) & long(&a[0]).wrapping_neg()).into())),
    ("numberOfLeadingZeros", "J", |_, a| Ok((long(&a[0]).leading_zeros() as i32).into())),
    ("numberOfTrailingZeros", "J", |_, a| Ok((long(&a[0]).trailing_zeros() as i32).into())),
    ("signum", "J", |_, a| Ok((long(&a[0]).signum() as i32).into())),
    ("compare", "JJ", |_, a| Ok(sign(long(&a[0]).cmp(&long(&a[1]))))),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "j", |t, a| Ok(sign(long(t).cmp(&long(required(&a[0])?))))),
    ("compareUnsigned", "JJ", |_, a| Ok(sign((long(&a[0]) as u64).cmp(&(long(&a[1]) as u64))))),
    ("sum", "JJ", |_, a| Ok(long(&a[0]).wrapping_add(long(&a[1])).into())),
    ("max", "JJ", |_, a| Ok(long(&a[0]).max(long(&a[1])).into())),
    ("min", "JJ", |_, a| Ok(long(&a[0]).min(long(&a[1])).into())),
    ("hashCode", "J", |_, a| Ok(a[0].hash_code().into())),
];

pub const SHORT: &[Method] = &[
    ("parseShort", "T", |_, a| Ok(Object::Short(parse_whole(text(required(&a[0])?), 10, -32768, 32767)? as i16))),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "s", |t, a| Ok((int(t) - int(required(&a[0])?)).into())),
    ("toUnsignedInt", "S", |_, a| Ok((int(&a[0]) & 0xFFFF).into())),
];

pub const BYTE: &[Method] = &[
    ("parseByte", "T", |_, a| Ok(Object::Byte(parse_whole(text(required(&a[0])?), 10, -128, 127)? as i8))),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "b", |t, a| Ok((int(t) - int(required(&a[0])?)).into())),
    ("toUnsignedInt", "B", |_, a| Ok((int(&a[0]) & 0xFF).into())),
];

pub const DOUBLE: &[Method] = &[
    ("parseDouble", "T", |_, a| Ok(parse_double(&a[0])?.into())),
    ("valueOf", "T", |_, a| Ok(parse_double(&a[0])?.into())),
    ("valueOf", "D", |_, a| Ok(a[0].clone())),
    ("toString", "D", |_, a| Ok(a[0].to_string().into())),
    ("isNaN", "", |t, _| Ok(double(t).is_nan().into())),
    ("isNaN", "D", |_, a| Ok(double(&a[0]).is_nan().into())),
    ("isInfinite", "", |t, _| Ok(double(t).is_infinite().into())),
    ("isInfinite", "D", |_, a| Ok(double(&a[0]).is_infinite().into())),
    ("isFinite", "D", |_, a| Ok(double(&a[0]).is_finite().into())),
    ("compare", "DD", |_, a| Ok(compare_doubles(double(&a[0]), double(&a[1])))),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "d", |t, a| Ok(compare_doubles(double(t), double(required(&a[0])?)))),
    ("sum", "DD", |_, a| Ok((double(&a[0]) + double(&a[1])).into())),
    ("max", "DD", |_, a| Ok(max(double(&a[0]), double(&a[1])).into())),
    ("min", "DD", |_, a| Ok(min(double(&a[0]), double(&a[1])).into())),
    ("doubleToLongBits", "D", |_, a| Ok((java_bits(double(&a[0])) as i64).into())),
    ("doubleToRawLongBits", "D", |_, a| Ok((double(&a[0]).to_bits() as i64).into())),
    ("toHexString", "D", |_, a| Ok(hex_float(double(&a[0])).into())),
    ("longBitsToDouble", "J", |_, a| Ok(f64::from_bits(long(&a[0]) as u64).into())),
    ("hashCode", "D", |_, a| Ok(a[0].hash_code().into())),
];

/// Java `Double.toHexString`, such as `0x1.8p1`.
fn hex_float(value: f64) -> String {
    let sign = if value.is_sign_negative() && !value.is_nan() { "-" } else { "" };
    if !value.is_finite() {
        return Object::Double(value).to_string();
    }
    let bits = value.to_bits();
    let (exponent, fraction) = ((bits >> 52 & 0x7ff) as i64, bits & ((1 << 52) - 1));
    let digits = format!("{fraction:013x}");
    let digits = digits.trim_end_matches('0');
    let digits = if digits.is_empty() { "0" } else { digits };
    match (exponent, fraction) {
        (0, 0) => format!("{sign}0x0.0p0"),
        (0, _) => format!("{sign}0x0.{digits}p-1022"),
        _ => format!("{sign}0x1.{digits}p{}", exponent - 1023),
    }
}

/// All NaNs have the same bits.
fn java_bits(value: f64) -> u64 {
    if value.is_nan() { 0x7ff8_0000_0000_0000 } else { value.to_bits() }
}

pub const FLOAT: &[Method] = &[
    ("parseFloat", "T", |_, a| Ok(parse_float(&a[0])?.into())),
    ("valueOf", "T", |_, a| Ok(parse_float(&a[0])?.into())),
    ("valueOf", "F", |_, a| Ok(a[0].clone())),
    ("toString", "F", |_, a| Ok(a[0].to_string().into())),
    ("isNaN", "", |t, _| Ok(double(t).is_nan().into())),
    ("isNaN", "F", |_, a| Ok(double(&a[0]).is_nan().into())),
    ("isInfinite", "", |t, _| Ok(double(t).is_infinite().into())),
    ("isInfinite", "F", |_, a| Ok(double(&a[0]).is_infinite().into())),
    ("isFinite", "F", |_, a| Ok(double(&a[0]).is_finite().into())),
    ("compare", "FF", |_, a| Ok(compare_doubles(double(&a[0]), double(&a[1])))),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "f", |t, a| Ok(compare_doubles(double(t), double(required(&a[0])?)))),
    ("sum", "FF", |_, a| Ok((float(&a[0]) + float(&a[1])).into())),
    ("max", "FF", |_, a| Ok((max(double(&a[0]), double(&a[1])) as f32).into())),
    ("min", "FF", |_, a| Ok((min(double(&a[0]), double(&a[1])) as f32).into())),
    ("floatToIntBits", "F", |_, a| Ok((float(&a[0]).to_bits() as i32).into())),
    ("floatToRawIntBits", "F", |_, a| Ok((float(&a[0]).to_bits() as i32).into())),
    ("intBitsToFloat", "I", |_, a| Ok(f32::from_bits(int(&a[0]) as u32).into())),
];

fn boolean(value: &Object) -> bool {
    matches!(value, Object::Bool(true))
}

pub const BOOLEAN: &[Method] = &[
    ("booleanValue", "", |t, _| Ok(t.clone())),
    ("parseBoolean", "T", |_, a| Ok(text(&a[0]).eq_ignore_ascii_case("true").into())),
    ("valueOf", "T", |_, a| Ok(text(&a[0]).eq_ignore_ascii_case("true").into())),
    ("valueOf", "Z", |_, a| Ok(a[0].clone())),
    ("toString", "Z", |_, a| Ok(a[0].to_string().into())),
    ("compare", "ZZ", |_, a| Ok(sign(boolean(&a[0]).cmp(&boolean(&a[1]))))),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "z", |t, a| Ok(sign(boolean(t).cmp(&boolean(required(&a[0])?))))),
    ("logicalAnd", "ZZ", |_, a| Ok((boolean(&a[0]) && boolean(&a[1])).into())),
    ("logicalOr", "ZZ", |_, a| Ok((boolean(&a[0]) || boolean(&a[1])).into())),
    ("logicalXor", "ZZ", |_, a| Ok((boolean(&a[0]) != boolean(&a[1])).into())),
    ("hashCode", "Z", |_, a| Ok(a[0].hash_code().into())),
];

/// Java's `isDigit` covers every script. Attributes come from trackers, so ASCII and the Arabic digits are enough.
fn is_digit(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '\u{660}'..='\u{669}' | '\u{6f0}'..='\u{6f9}')
}

/// The character that a code point stands for.
fn point(value: &Object) -> Option<char> {
    char::from_u32(int(value) as u32)
}

pub const CHARACTER: &[Method] = &[
    ("charValue", "", |t, _| Ok(t.clone())),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "c", |t, a| Ok((i32::from(unit(t)) - i32::from(unit(required(&a[0])?))).into())),
    ("compare", "CC", |_, a| Ok((i32::from(unit(&a[0])) - i32::from(unit(&a[1]))).into())),
    ("isDigit", "C", |_, a| Ok(is_digit(character(&a[0])).into())),
    ("isLetter", "C", |_, a| Ok(character(&a[0]).is_alphabetic().into())),
    ("isLetterOrDigit", "C", |_, a| Ok((character(&a[0]).is_alphabetic() || is_digit(character(&a[0]))).into())),
    ("isAlphabetic", "I", |_, a| Ok(char::from_u32(int(&a[0]) as u32).is_some_and(char::is_alphabetic).into())),
    ("isUpperCase", "C", |_, a| Ok(character(&a[0]).is_uppercase().into())),
    ("isLowerCase", "C", |_, a| Ok(character(&a[0]).is_lowercase().into())),
    ("isWhitespace", "C", |_, a| Ok(is_java_blank(character(&a[0])).into())),
    ("toUpperCase", "C", |_, a| Ok(change_case(&a[0], str::to_uppercase))),
    ("toLowerCase", "C", |_, a| Ok(change_case(&a[0], str::to_lowercase))),
    ("getNumericValue", "C", |_, a| Ok(character(&a[0]).to_digit(36).map_or(-1, |digit| digit as i32).into())),
    ("isDigit", "I", |_, a| Ok(point(&a[0]).is_some_and(is_digit).into())),
    ("isLetter", "I", |_, a| Ok(point(&a[0]).is_some_and(char::is_alphabetic).into())),
    ("isLetterOrDigit", "I", |_, a| Ok(point(&a[0]).is_some_and(|c| c.is_alphabetic() || is_digit(c)).into())),
    ("isUpperCase", "I", |_, a| Ok(point(&a[0]).is_some_and(char::is_uppercase).into())),
    ("isLowerCase", "I", |_, a| Ok(point(&a[0]).is_some_and(char::is_lowercase).into())),
    ("isWhitespace", "I", |_, a| Ok(point(&a[0]).is_some_and(is_java_blank).into())),
    ("getNumericValue", "I", |_, a| {
        Ok(point(&a[0]).and_then(|c| c.to_digit(36)).map_or(-1, |digit| digit as i32).into())
    }),
    ("toString", "I", |_, a| match point(&a[0]) {
        Some(c) => Ok(c.to_string().into()),
        None => fail!("IllegalArgumentException: not a code point"),
    }),
    ("forDigit", "II", |_, a| {
        let digit = u32::try_from(int(&a[0])).ok().zip(u32::try_from(int(&a[1])).ok());
        let digit = digit.filter(|(_, radix)| (2..=36).contains(radix)).and_then(|(d, r)| char::from_digit(d, r));
        Ok(Object::Char(digit.map_or(0, |c| c as u16)))
    }),
    ("digit", "CI", |_, a| {
        let radix = u32::try_from(int(&a[1])).ok().filter(|radix| (2..=36).contains(radix));
        let digit = radix.and_then(|radix| character(&a[0]).to_digit(radix));
        Ok(digit.map_or(-1, |digit| digit as i32).into())
    }),
    ("toString", "C", |_, a| Ok(a[0].to_string().into())),
    ("valueOf", "C", |_, a| Ok(a[0].clone())),
    ("hashCode", "C", |_, a| Ok(i32::from(unit(&a[0])).into())),
];
