//! Methods of `String`.

use fleet_core::java;

use super::overload::Method;
use super::values::*;
use crate::error::{Result, fail};
use crate::format::format;
use crate::object::{ElementType, Object};
use crate::pattern::Pattern;

/// Cases that take more than one character stay as they are.
pub fn change_case(value: &Object, change: fn(&str) -> String) -> Object {
    let changed = change(character(value).encode_utf8(&mut [0; 4]));
    let mut units = changed.encode_utf16();
    match (units.next(), units.next()) {
        (Some(unit), None) => Object::Char(unit),
        _ => value.clone(),
    }
}

/// Java `Character.isWhitespace`, which leaves out non-breaking spaces.
pub fn is_java_blank(c: char) -> bool {
    c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}' | '\u{85}') || ('\x1c'..='\x1f').contains(&c)
}

/// UTF-16 units of a text, and how to get text back.
fn units(value: &Object) -> Vec<u16> {
    text(value).encode_utf16().collect()
}

fn from_units(units: &[u16]) -> Object {
    String::from_utf16_lossy(units).into()
}

fn substring(value: &Object, from: i32, to: Option<i32>) -> Result<Object> {
    let units = units(value);
    let to = to.unwrap_or(units.len() as i32);
    if from < 0 || to < from || to as usize > units.len() {
        fail!("StringIndexOutOfBoundsException: begin {from}, end {to}, length {}", units.len());
    }
    Ok(from_units(&units[from as usize..to as usize]))
}

fn index_of(value: &Object, part: &[u16], from: i32) -> Object {
    let units = units(value);
    let from = (from.max(0) as usize).min(units.len());
    if part.is_empty() {
        return Object::Int(from as i32);
    }
    let found = units[from..].windows(part.len()).position(|window| window == part);
    Object::Int(found.map_or(-1, |index| (index + from) as i32))
}

fn last_index_of(value: &Object, part: &[u16], from: i32) -> Object {
    let units = units(value);
    if from < 0 || part.len() > units.len() {
        return Object::Int(-1);
    }
    let last = (from as usize).min(units.len() - part.len());
    let found = (0..=last).rev().find(|index| units[*index..].starts_with(part));
    Object::Int(found.map_or(-1, |index| index as i32))
}

/// The UTF-16 form of a code point given as a number.
fn code_point(value: &Object) -> Vec<u16> {
    let point = char::from_u32(int(value) as u32);
    // Something that is no character is not found anywhere.
    point.map_or(vec![0xD800, 0xD800], |c| c.encode_utf16(&mut [0; 2]).to_vec())
}

fn part(value: &Object) -> Result<Vec<u16>> {
    required(value).map(units)
}

/// Java compares upper case and then lower case when it ignores case.
fn fold(text: &str) -> String {
    text.chars().flat_map(char::to_uppercase).flat_map(char::to_lowercase).collect()
}

/// Text of a `char[]`.
pub fn from_chars(value: &Object) -> Object {
    match value {
        Object::Array(array) => from_units(&array.items.borrow().iter().map(unit).collect::<Vec<_>>()),
        _ => Object::Null,
    }
}

fn region_matches(
    value: &Object,
    start: &Object,
    other: &Object,
    other_start: &Object,
    count: &Object,
    ignore_case: bool,
) -> Result<bool> {
    let region = |units: Vec<u16>, start: &Object| {
        let start = usize::try_from(int(start)).ok()?;
        let end = start.checked_add(usize::try_from(int(count)).unwrap_or(0))?;
        units.get(start..end).map(String::from_utf16_lossy)
    };
    let (Some(a), Some(b)) = (region(units(value), start), region(part(other)?, other_start)) else { return Ok(false) };
    Ok(a == b || ignore_case && fold(&a) == fold(&b))
}

/// Java `compareTo`: the difference of the first units that differ, or of the lengths.
fn text_difference(a: &str, b: &str) -> Object {
    let differing = a.encode_utf16().zip(b.encode_utf16()).find(|(a, b)| a != b);
    Object::Int(differing.map_or_else(|| java::len(a) - java::len(b), |(a, b)| i32::from(a) - i32::from(b)))
}

fn matcher(value: &Object) -> Result<Pattern> {
    Pattern::compile(text(required(value)?))
}

/// Every match as Java finds them. Unlike other engines, Java also reports an empty match right after another one.
fn all_matches<'t>(pattern: &'t Pattern, text: &'t str) -> impl Iterator<Item = Result<fancy_regex::Captures<'t>>> {
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let groups = match pattern.regex().captures_from_pos(text, next?) {
            Ok(groups) => groups?,
            Err(error) => {
                next = None;
                return Some(Err(java_error(error)));
            }
        };
        let found = groups.get(0)?;
        next = if found.start() < found.end() {
            Some(found.end())
        } else {
            text[found.end()..].chars().next().map(|c| found.end() + c.len_utf8())
        };
        Some(Ok(groups))
    })
}

fn split(value: &Object, pattern: &Object, limit: i32) -> Result<Object> {
    let pattern = matcher(pattern)?;
    let value = text(value);
    let mut parts = Vec::new();
    let mut start = 0;
    for groups in all_matches(&pattern, value) {
        let groups = groups?;
        let Some(found) = groups.get(0) else { continue };
        if limit > 0 && parts.len() as i32 == limit - 1 {
            break;
        }
        // An empty match at the start gives no empty part.
        if found.end() == 0 {
            continue;
        }
        parts.push(&value[start..found.start()]);
        start = found.end();
    }
    if parts.is_empty() {
        return Ok(array(ElementType::String, vec![value.into()]));
    }
    parts.push(&value[start..]);
    if limit == 0 {
        while parts.last().is_some_and(|part| part.is_empty()) {
            parts.pop();
        }
    }
    Ok(array(ElementType::String, parts.into_iter().map(Object::from).collect()))
}

/// Java's `$1` and `${name}` in a replacement, with a backslash as escape.
fn expand(replacement: &str, groups: &fancy_regex::Captures<'_>, out: &mut String) -> Result<()> {
    let mut rest = replacement;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' => match rest.chars().next() {
                Some(escaped) => {
                    out.push(escaped);
                    rest = &rest[escaped.len_utf8()..];
                }
                None => fail!("IllegalArgumentException: character to be escaped is missing"),
            },
            '$' if rest.starts_with('{') => {
                let Some(end) = rest.find('}') else { fail!("IllegalArgumentException: named group has no '}}'") };
                out.push_str(groups.name(&rest[1..end]).map_or("", |group| group.as_str()));
                rest = &rest[end + 1..];
            }
            '$' => {
                let Some(first) = rest.chars().next().and_then(|c| c.to_digit(10)) else {
                    fail!("IllegalArgumentException: Illegal group reference");
                };
                let mut group = first as usize;
                rest = &rest[1..];
                if group >= groups.len() {
                    fail!("IndexOutOfBoundsException: No group {group}");
                }
                // Further digits count only while such a group exists.
                while let Some(digit) = rest.chars().next().and_then(|c| c.to_digit(10)) {
                    let longer = group * 10 + digit as usize;
                    if longer >= groups.len() {
                        break;
                    }
                    group = longer;
                    rest = &rest[1..];
                }
                out.push_str(groups.get(group).map_or("", |group| group.as_str()));
            }
            c => out.push(c),
        }
    }
    Ok(())
}

fn replace_matches(value: &Object, pattern: &Object, replacement: &Object, first_only: bool) -> Result<Object> {
    let pattern = matcher(pattern)?;
    let replacement = text(required(replacement)?);
    let value = text(value);
    let mut out = String::new();
    let mut start = 0;
    for groups in all_matches(&pattern, value) {
        let groups = groups?;
        let Some(found) = groups.get(0) else { continue };
        out.push_str(&value[start..found.start()]);
        expand(replacement, &groups, &mut out)?;
        start = found.end();
        if first_only || out.len() > MAX_TEXT {
            break;
        }
    }
    out.push_str(&value[start..]);
    limited(out)
}

fn trim(value: &Object) -> Object {
    text(value).trim_matches(|c| c <= ' ').into()
}

pub const STRING: &[Method] = &[
    ("length", "", |t, _| Ok(java::len(text(t)).into())),
    ("isEmpty", "", |t, _| Ok(text(t).is_empty().into())),
    ("isBlank", "", |t, _| Ok(text(t).chars().all(is_java_blank).into())),
    ("charAt", "I", |t, a| {
        let unit = usize::try_from(int(&a[0])).ok().and_then(|index| text(t).encode_utf16().nth(index));
        match unit {
            Some(unit) => Ok(Object::Char(unit)),
            None => fail!("StringIndexOutOfBoundsException: index {}", int(&a[0])),
        }
    }),
    ("codePointAt", "I", |t, a| {
        let index = usize::try_from(int(&a[0])).unwrap_or(usize::MAX);
        let units = units(t);
        let Some(rest) = units.get(index..).filter(|rest| !rest.is_empty()) else {
            fail!("StringIndexOutOfBoundsException: index {}", int(&a[0]));
        };
        let first = char::decode_utf16(rest.iter().copied()).next();
        Ok(first.and_then(|c| c.ok()).map_or(i32::from(rest[0]), |c| c as i32).into())
    }),
    ("compareTo", "O", |t, a| fail!("ClassCastException: {} is no {}", a[0].type_name(), t.type_name())),
    ("compareTo", "T", |t, a| Ok(text_difference(text(t), text(required(&a[0])?)))),
    ("compareToIgnoreCase", "T", |t, a| Ok(text_difference(&fold(text(t)), &fold(text(required(&a[0])?))))),
    ("equalsIgnoreCase", "T", |t, a| Ok((!a[0].is_null() && fold(text(t)) == fold(text(&a[0]))).into())),
    ("contentEquals", "Q", |t, a| Ok((text(t) == text(required(&a[0])?)).into())),
    ("concat", "T", |t, a| limited(format!("{}{}", text(t), text(required(&a[0])?)))),
    ("contains", "Q", |t, a| Ok(text(t).contains(text(required(&a[0])?)).into())),
    ("startsWith", "T", |t, a| Ok(text(t).starts_with(text(required(&a[0])?)).into())),
    ("startsWith", "TI", |t, a| {
        let start = usize::try_from(int(&a[1])).ok();
        let units = units(t);
        Ok(start.and_then(|start| units.get(start..)).is_some_and(|rest| rest.starts_with(&self::units(&a[0]))).into())
    }),
    ("endsWith", "T", |t, a| Ok(text(t).ends_with(text(required(&a[0])?)).into())),
    ("indexOf", "I", |t, a| Ok(index_of(t, &code_point(&a[0]), 0))),
    ("indexOf", "II", |t, a| Ok(index_of(t, &code_point(&a[0]), int(&a[1])))),
    ("indexOf", "T", |t, a| Ok(index_of(t, &part(&a[0])?, 0))),
    ("indexOf", "TI", |t, a| Ok(index_of(t, &part(&a[0])?, int(&a[1])))),
    ("lastIndexOf", "I", |t, a| Ok(last_index_of(t, &code_point(&a[0]), i32::MAX))),
    ("lastIndexOf", "II", |t, a| Ok(last_index_of(t, &code_point(&a[0]), int(&a[1])))),
    ("lastIndexOf", "T", |t, a| Ok(last_index_of(t, &part(&a[0])?, i32::MAX))),
    ("lastIndexOf", "TI", |t, a| Ok(last_index_of(t, &part(&a[0])?, int(&a[1])))),
    ("substring", "I", |t, a| substring(t, int(&a[0]), None)),
    ("substring", "II", |t, a| substring(t, int(&a[0]), Some(int(&a[1])))),
    ("subSequence", "II", |t, a| substring(t, int(&a[0]), Some(int(&a[1])))),
    ("replace", "CC", |t, a| {
        let replaced: Vec<u16> = units(t).into_iter().map(|c| if c == unit(&a[0]) { unit(&a[1]) } else { c }).collect();
        Ok(from_units(&replaced))
    }),
    ("replace", "QQ", |t, a| {
        let (from, to) = (text(required(&a[0])?), text(required(&a[1])?));
        if (text(t).len() + 1).saturating_mul(to.len().max(1)) > 8 * MAX_TEXT {
            fail!("text is too long");
        }
        limited(text(t).replace(from, to))
    }),
    ("replaceAll", "TT", |t, a| replace_matches(t, &a[0], &a[1], false)),
    ("replaceFirst", "TT", |t, a| replace_matches(t, &a[0], &a[1], true)),
    ("matches", "T", |t, a| Ok(matcher(&a[0])?.matches(text(t))?.into())),
    ("split", "T", |t, a| split(t, &a[0], 0)),
    ("split", "TI", |t, a| split(t, &a[0], int(&a[1]))),
    ("toLowerCase", "", |t, _| Ok(text(t).to_lowercase().into())),
    ("toUpperCase", "", |t, _| Ok(text(t).to_uppercase().into())),
    ("trim", "", |t, _| Ok(trim(t))),
    ("strip", "", |t, _| Ok(text(t).trim_matches(is_java_blank).into())),
    ("stripLeading", "", |t, _| Ok(text(t).trim_start_matches(is_java_blank).into())),
    ("stripTrailing", "", |t, _| Ok(text(t).trim_end_matches(is_java_blank).into())),
    ("repeat", "I", |t, a| {
        let Ok(count) = usize::try_from(int(&a[0])) else { fail!("IllegalArgumentException: count is negative") };
        if text(t).len().saturating_mul(count) > MAX_TEXT {
            fail!("text is too long");
        }
        Ok(text(t).repeat(count).into())
    }),
    ("intern", "", |t, _| Ok(t.clone())),
    ("toCharArray", "", |t, _| Ok(array(ElementType::Other("[C"), units(t).into_iter().map(Object::Char).collect()))),
    ("getBytes", "", |t, _| {
        let bytes = text(t).bytes().map(|byte| Object::Byte(byte as i8));
        Ok(array(ElementType::Other("[B"), bytes.collect()))
    }),
    ("format", "T*", |_, a| limited(format(text(required(&a[0])?), &a[1..])?)),
    ("formatted", "*", |t, a| limited(format(text(t), a)?)),
    ("join", "Q%", |_, a| {
        let parts: Vec<String> = a[1..].iter().map(Object::to_string).collect();
        limited(parts.join(text(required(&a[0])?)))
    }),
    ("join", "QL", |_, a| {
        let (Object::List(items) | Object::Set(items)) = &a[1] else { return Ok(Object::Null) };
        if !items.iter().all(|item| matches!(item, Object::String(_) | Object::Null)) {
            fail!("ClassCastException: not a CharSequence");
        }
        limited(items.iter().map(Object::to_string).collect::<Vec<_>>().join(text(required(&a[0])?)))
    }),
    ("valueOf", "V", |_, a| Ok(from_chars(&a[0]))),
    ("copyValueOf", "V", |_, a| Ok(from_chars(&a[0]))),
    ("regionMatches", "ITII", |t, a| Ok(region_matches(t, &a[0], &a[1], &a[2], &a[3], false)?.into())),
    ("regionMatches", "ZITII", |t, a| {
        Ok(region_matches(t, &a[1], &a[2], &a[3], &a[4], matches!(a[0], Object::Bool(true)))?.into())
    }),
    ("valueOf", "O", |_, a| Ok(a[0].to_limited_string()?.into())),
    ("valueOf", "Z", |_, a| Ok(a[0].to_string().into())),
    ("valueOf", "C", |_, a| Ok(a[0].to_string().into())),
    ("valueOf", "I", |_, a| Ok(a[0].to_string().into())),
    ("valueOf", "J", |_, a| Ok(a[0].to_string().into())),
    ("valueOf", "F", |_, a| Ok(a[0].to_string().into())),
    ("valueOf", "D", |_, a| Ok(a[0].to_string().into())),
];
