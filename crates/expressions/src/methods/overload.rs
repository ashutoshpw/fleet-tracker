//! Java's choice among methods of the same name, as JEXL makes it.

use crate::arithmetic::narrow_argument;
use crate::error::Result;
use crate::object::{ElementType, Object};

type Run = fn(&Object, &[Object]) -> Result<Object>;

/// Name, parameter types and code of a Java method. Each parameter is a letter: Java's own `ZBCSIJFD` for
/// primitive types, the same in lower case for their boxed forms, and [`TEXT`] and so on for classes.
pub type Method = (&'static str, &'static str, Run);

pub const TEXT: char = 'T';
const CHAR_SEQUENCE: char = 'Q';
const DATE: char = 'K';
const MAP: char = 'M';
/// `Iterable`
const ITEMS: char = 'L';
const ANY: char = 'O';
/// `char[]`
const CHARS: char = 'V';
/// `Object...`, only as the last parameter.
const MORE: char = '*';
/// `CharSequence...`, only as the last parameter.
const MORE_TEXT: char = '%';

/// Whether a value can be passed to a parameter.
pub fn accepts(parameter: char, value: &Object) -> bool {
    match parameter {
        'Z' => matches!(value, Object::Bool(_)),
        'C' => matches!(value, Object::Char(_)),
        'B' => matches!(value, Object::Byte(_)),
        'S' => matches!(value, Object::Byte(_) | Object::Short(_)),
        'I' => matches!(value, Object::Byte(_) | Object::Short(_) | Object::Int(_)),
        'J' => value.as_whole().is_some(),
        'F' => value.as_whole().is_some() || matches!(value, Object::Float(_)),
        'D' => value.as_whole().is_some() || matches!(value, Object::Float(_) | Object::Double(_)),
        ANY => true,
        _ if value.is_null() => true,
        'z' => matches!(value, Object::Bool(_)),
        'c' => matches!(value, Object::Char(_)),
        'b' => matches!(value, Object::Byte(_)),
        's' => matches!(value, Object::Short(_)),
        'i' => matches!(value, Object::Int(_)),
        'j' => matches!(value, Object::Long(_)),
        'f' => matches!(value, Object::Float(_)),
        'd' => matches!(value, Object::Double(_)),
        TEXT | CHAR_SEQUENCE => matches!(value, Object::String(_)),
        DATE => matches!(value, Object::Date(_)),
        MAP => matches!(value, Object::Map(_)),
        ITEMS => matches!(value, Object::List(_) | Object::Set(_)),
        CHARS => matches!(value, Object::Array(array) if array.element == ElementType::Other("[C")),
        _ => false,
    }
}

/// Whether every value of one parameter type fits another.
fn widens(from: char, to: char) -> bool {
    const ORDER: &str = "BSIJFD";
    match (ORDER.find(from), ORDER.find(to)) {
        (Some(from), Some(to)) => from <= to,
        _ => {
            from == to
                || to == ANY && !from.is_ascii_uppercase()
                || (from, to) == (TEXT, CHAR_SEQUENCE)
                || to == ANY && matches!(from, TEXT | CHAR_SEQUENCE | DATE | MAP | CHARS | ITEMS)
        }
    }
}

fn is_primitive(parameter: char) -> bool {
    "ZBCSIJFD".contains(parameter)
}

/// The parameters before `Object...`, and what the further ones must be.
fn split_more(parameters: &str) -> (&str, Option<char>) {
    if let Some(fixed) = parameters.strip_suffix(MORE) {
        (fixed, Some(ANY))
    } else if let Some(fixed) = parameters.strip_suffix(MORE_TEXT) {
        (fixed, Some(CHAR_SEQUENCE))
    } else {
        (parameters, None)
    }
}

/// An array of objects can take the place of the further arguments.
fn as_more(arguments: &[Object], more: char) -> Option<Vec<Object>> {
    let [Object::Array(array)] = arguments else { return None };
    let fits = match array.element {
        ElementType::String => true,
        ElementType::Other(name) => more == ANY && name.starts_with("[L"),
        _ => false,
    };
    fits.then(|| array.items.borrow().clone())
}

fn is_applicable(parameters: &str, arguments: &[Object]) -> bool {
    let (fixed, more) = split_more(parameters);
    if arguments.len() < fixed.len() || more.is_none() && arguments.len() > fixed.len() {
        return false;
    }
    let (first, rest) = arguments.split_at(fixed.len());
    fixed.chars().zip(first).all(|(parameter, value)| accepts(parameter, value))
        && more.is_none_or(|more| rest.iter().all(|value| accepts(more, value)) || as_more(rest, more).is_some())
}

/// Whether the first signature fits the arguments better. `None` when neither does.
fn is_better(first: &str, second: &str, arguments: &[Object]) -> Option<bool> {
    if first.len() != second.len() {
        let (a, b) = (first.len() > arguments.len(), second.len() > arguments.len());
        return Some(if a != b { b } else { first.len() > second.len() });
    }
    for ((a, b), argument) in first.chars().zip(second.chars()).zip(arguments) {
        if a == b {
            continue;
        }
        // For null, JEXL prefers `Object` to anything more specific.
        if argument.is_null() && (a == ANY) != (b == ANY) {
            return Some(a == ANY);
        }
        let both = if is_primitive(a) != is_primitive(b) {
            (is_primitive(a) != argument.is_null(), is_primitive(b) != argument.is_null())
        } else {
            (widens(a, b), widens(b, a))
        };
        if both.0 != both.1 {
            return Some(both.0);
        }
    }
    None
}

/// Converts an argument to the type of a parameter.
pub fn convert(parameter: char, value: &Object) -> Object {
    let whole = value.as_whole().unwrap_or_default();
    match parameter {
        'S' => Object::Short(whole as i16),
        'I' => Object::Int(whole as i32),
        'J' => Object::Long(whole),
        'F' if value.as_whole().is_some() => Object::Float(whole as f32),
        'D' => Object::Double(value.as_f64().unwrap_or_default()),
        _ => value.clone(),
    }
}

/// Java's choice among overloads. `None` when nothing fits or nothing fits best.
fn select<'a>(methods: impl Iterator<Item = &'a Method>, arguments: &[Object]) -> Option<&'a Method> {
    let mut best: Vec<&Method> = Vec::new();
    for method in methods.filter(|(_, parameters, _)| is_applicable(parameters, arguments)) {
        let is_worse = best.iter().any(|other| is_better(method.1, other.1, arguments) == Some(false));
        best.retain(|other| is_better(method.1, other.1, arguments) != Some(true));
        if !is_worse {
            best.push(method);
        }
    }
    if let [method] = best[..] { Some(method) } else { None }
}

pub fn invoke(
    tables: &[&'static [Method]],
    target: &Object,
    name: &str,
    arguments: &[Object],
) -> Result<Option<Object>> {
    let named = || tables.iter().flat_map(|table| table.iter()).filter(|(other, ..)| *other == name);
    if named().next().is_none() {
        return Ok(None);
    }
    let narrowed: Vec<Object>;
    let (method, arguments) = match select(named(), arguments) {
        Some(method) => (method, arguments),
        None => {
            narrowed = arguments.iter().map(narrow_argument).collect();
            match select(named(), &narrowed) {
                Some(method) => (method, &narrowed[..]),
                None => return Ok(None),
            }
        }
    };
    let (fixed, more) = split_more(method.1);
    let mut converted: Vec<Object> = fixed.chars().zip(arguments).map(|(kind, value)| convert(kind, value)).collect();
    let rest = &arguments[fixed.len()..];
    match more.and_then(|more| as_more(rest, more)) {
        Some(items) => converted.extend(items),
        None => converted.extend_from_slice(rest),
    }
    method.2(target, &converted).map(Some)
}
