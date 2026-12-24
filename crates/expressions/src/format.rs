//! Java `String.format` for the conversions that make sense for attributes.

use fleet_core::date::Date;
use fleet_core::java;

use crate::decimal::Decimal;
use crate::error::{Error, Result, fail};
use crate::object::{MAX_TEXT, Object};

const MAX_WIDTH: usize = 10_000;

/// `%[index$][flags][width][.precision]conversion`
#[derive(Default)]
struct Specifier {
    index: Option<usize>,
    /// Repeats the argument of the specifier before (`%<s`).
    previous: bool,
    flags: String,
    width: Option<usize>,
    precision: Option<usize>,
    /// `%tY`, where the conversion names a part of a date.
    date: bool,
    conversion: char,
}

impl Specifier {
    fn has(&self, flag: char) -> bool {
        self.flags.contains(flag)
    }
}

fn number(text: &str) -> (Option<usize>, &str) {
    let length = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
    (text[..length].parse().ok(), &text[length..])
}

fn parse(text: &str) -> Result<(Specifier, &str)> {
    let invalid = || Error::new(format!("UnknownFormatConversionException: '%{text}'"));
    let mut specifier = Specifier::default();
    let mut rest = text;
    if let (Some(index), after) = number(rest)
        && let Some(after) = after.strip_prefix('$')
    {
        specifier.index = Some(index);
        rest = after;
    } else if let Some(after) = rest.strip_prefix('<') {
        specifier.previous = true;
        rest = after;
    }
    let flags = rest.find(|c| !"-#+ 0,(".contains(c)).unwrap_or(rest.len());
    specifier.flags = rest[..flags].to_owned();
    (specifier.width, rest) = number(&rest[flags..]);
    if let Some(after) = rest.strip_prefix('.') {
        (specifier.precision, rest) = number(after);
        specifier.precision.ok_or_else(invalid)?;
    }
    if let Some(after) = rest.strip_prefix(['t', 'T']) {
        specifier.date = true;
        rest = after;
    }
    specifier.conversion = rest.chars().next().ok_or_else(invalid)?;
    if specifier.width.max(specifier.precision).is_some_and(|size| size > MAX_WIDTH) {
        fail!("text is too long");
    }
    let rest = &rest[specifier.conversion.len_utf8()..];
    Ok((specifier, rest))
}

pub fn format(pattern: &str, arguments: &[Object]) -> Result<String> {
    let mut out = String::new();
    let mut rest = pattern;
    let mut next = 0;
    let mut previous = None;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let (specifier, after) = parse(&rest[start + 1..])?;
        rest = after;
        match specifier.conversion {
            'n' if !specifier.date => {
                out.push('\n');
                continue;
            }
            '%' => {
                out.push_str(&pad(&specifier, "%".to_owned()));
                continue;
            }
            _ => {}
        }
        let index = if specifier.previous {
            previous
        } else if let Some(index) = specifier.index {
            index.checked_sub(1)
        } else {
            next += 1;
            Some(next - 1)
        };
        previous = index;
        let Some(argument) = index.and_then(|index| arguments.get(index)) else {
            fail!("MissingFormatArgumentException: '%{}'", specifier.conversion);
        };
        out.push_str(&convert(&specifier, argument)?);
        if out.len() > MAX_TEXT {
            fail!("text is too long");
        }
    }
    out.push_str(rest);
    Ok(out)
}

fn pad(specifier: &Specifier, text: String) -> String {
    let missing = specifier.width.unwrap_or(0).saturating_sub(java::len(&text) as usize);
    let blanks = " ".repeat(missing);
    if specifier.has('-') { text + &blanks } else { blanks + &text }
}

fn cut(specifier: &Specifier, text: String) -> String {
    match specifier.precision {
        Some(precision) => text.chars().take(precision).collect(),
        None => text,
    }
}

fn convert(specifier: &Specifier, argument: &Object) -> Result<String> {
    let conversion = specifier.conversion;
    if specifier.date {
        return Ok(pad(specifier, date(specifier, argument)?));
    }
    if (specifier.has('-') || specifier.has('0')) && specifier.width.is_none() {
        fail!("MissingFormatWidthException: '%{conversion}'");
    }
    if specifier.has('-') && specifier.has('0') || specifier.has('+') && specifier.has(' ') {
        fail!("IllegalFormatFlagsException: '{}'", specifier.flags);
    }
    let general = matches!(conversion, 's' | 'S' | 'b' | 'B' | 'h' | 'H' | 'c' | 'C');
    if general && specifier.flags.chars().any(|flag| flag != '-') {
        fail!("FormatFlagsConversionMismatchException: '%{conversion}'");
    }
    let text = match conversion.to_ascii_lowercase() {
        's' => cut(specifier, argument.to_limited_string()?),
        'b' => cut(
            specifier,
            match argument {
                Object::Null => "false".to_owned(),
                Object::Bool(value) => value.to_string(),
                _ => "true".to_owned(),
            },
        ),
        _ if argument.is_null() => match conversion {
            'd' | 'o' | 'x' | 'X' | 'e' | 'E' | 'f' | 'g' | 'G' | 'a' | 'A' | 'c' | 'C' | 'h' | 'H' => {
                let plain = Specifier { flags: specifier.flags.replace('0', ""), ..Specifier::default() };
                pad(&plain, "null".to_owned())
            }
            _ => fail!("UnknownFormatConversionException: '%{conversion}'"),
        },
        'h' => format!("{:x}", argument.hash_code()),
        'c' if specifier.precision.is_none() => match argument {
            Object::Char(_) => argument.to_string(),
            Object::Byte(_) | Object::Short(_) | Object::Int(_) => {
                let point = argument.as_whole().and_then(|value| u32::try_from(value).ok()).and_then(char::from_u32);
                match point {
                    Some(point) => point.to_string(),
                    None => fail!("IllegalFormatCodePointException"),
                }
            }
            _ => fail!("IllegalFormatConversionException: c != {}", argument.class_name()),
        },
        'd' | 'o' | 'x' if conversion != 'D' && conversion != 'O' => whole(specifier, argument)?,
        'f' | 'e' if conversion != 'F' => decimal(specifier, argument)?,
        'g' => general_decimal(specifier, argument)?,
        _ => fail!("UnknownFormatConversionException: '%{conversion}'"),
    };
    let text = if conversion.is_ascii_uppercase() { text.to_uppercase() } else { text };
    Ok(pad(specifier, text))
}

/// A part of a date, in UTC like everything else in Traccar.
fn date(specifier: &Specifier, argument: &Object) -> Result<String> {
    let date = match argument {
        Object::Null => return Ok("null".to_owned()),
        Object::Date(date) => *date,
        Object::Long(millis) => Date::new(*millis),
        _ => fail!("IllegalFormatConversionException: t != {}", argument.class_name()),
    };
    let pattern = match specifier.conversion {
        'H' => "%H",
        'I' => "%I",
        'k' => "%-H",
        'l' => "%-I",
        'M' => "%M",
        'S' => "%S",
        'L' => "%3f",
        'N' => "%9f",
        'p' => "%P",
        'z' => "%z",
        'Z' => "UTC",
        's' => "%s",
        'Q' => return Ok(date.millis().to_string()),
        'B' => "%B",
        'b' | 'h' => "%b",
        'A' => "%A",
        'a' => "%a",
        'C' => "%C",
        'Y' => "%Y",
        'y' => "%y",
        'j' => "%j",
        'm' => "%m",
        'd' => "%d",
        'e' => "%-d",
        'R' => "%H:%M",
        'T' => "%H:%M:%S",
        'r' => "%I:%M:%S %p",
        'D' => "%m/%d/%y",
        'F' => "%Y-%m-%d",
        'c' => "%a %b %d %H:%M:%S UTC %Y",
        other => fail!("UnknownFormatConversionException: 't{other}'"),
    };
    Ok(date.to_utc().format(pattern).to_string())
}

/// Adds the sign, grouping and zeros that the flags ask for.
fn finish(specifier: &Specifier, negative: bool, digits: &str) -> String {
    let (whole, fraction) = match digits.find(|c: char| !c.is_ascii_digit()) {
        Some(end) => digits.split_at(end),
        None => (digits, ""),
    };
    let mut number = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if specifier.has(',') && index > 0 && (whole.len() - index) % 3 == 0 {
            number.push(',');
        }
        number.push(digit);
    }
    number.push_str(fraction);
    let (before, after) = match (negative, specifier.has('(')) {
        (true, true) => ("(", ")"),
        (true, false) => ("-", ""),
        (false, _) if specifier.has('+') => ("+", ""),
        (false, _) if specifier.has(' ') => (" ", ""),
        _ => ("", ""),
    };
    let zeros = if specifier.has('0') {
        specifier.width.unwrap_or(0).saturating_sub(before.len() + number.len() + after.len())
    } else {
        0
    };
    format!("{before}{}{number}{after}", "0".repeat(zeros))
}

fn whole(specifier: &Specifier, argument: &Object) -> Result<String> {
    if specifier.precision.is_some() {
        fail!("IllegalFormatPrecisionException");
    }
    let conversion = specifier.conversion;
    if let Object::BigInteger(value) = argument {
        let digits = match conversion {
            'd' => value.unsigned_abs().to_string(),
            'o' => format!("{:o}", value.unsigned_abs()),
            _ => format!("{:x}", value.unsigned_abs()),
        };
        return Ok(finish(specifier, *value < 0, &digits));
    }
    let Some(value) = argument.as_whole() else {
        fail!("IllegalFormatConversionException: {conversion} != {}", argument.class_name());
    };
    if conversion == 'd' {
        return Ok(finish(specifier, value < 0, &value.unsigned_abs().to_string()));
    }
    if specifier.flags.contains(['+', ' ', ',', '(']) {
        fail!("FormatFlagsConversionMismatchException: '%{conversion}'");
    }
    let bits = match argument {
        Object::Byte(value) => u64::from(*value as u8),
        Object::Short(value) => u64::from(*value as u16),
        Object::Int(value) => u64::from(*value as u32),
        _ => value as u64,
    };
    let (prefix, digits) = if conversion == 'o' { ("0", format!("{bits:o}")) } else { ("0x", format!("{bits:x}")) };
    let prefix = if specifier.has('#') { prefix } else { "" };
    let width = if specifier.has('0') { specifier.width.unwrap_or(0) } else { 0 };
    let zeros = width.saturating_sub(prefix.len() + digits.len());
    Ok(format!("{prefix}{}{digits}", "0".repeat(zeros)))
}

/// The digits that Java rounds: those of its shortest text form.
fn to_decimal(argument: &Object) -> Result<Decimal> {
    let text = match argument {
        // Java prints a `Float` as the `Double` with the same value.
        Object::Float(value) => format!("{:e}", f64::from(*value)),
        Object::Double(value) => format!("{value:e}"),
        Object::Decimal(value) => return Ok((**value).clone()),
        _ => fail!("IllegalFormatConversionException: f != {}", argument.class_name()),
    };
    Decimal::parse(&text).ok_or_else(|| Error::new("not a number"))
}

/// What NaN and the infinities print as.
fn not_finite(specifier: &Specifier, argument: &Object) -> Option<String> {
    let value = argument.as_f64().filter(|value| !value.is_finite() && !matches!(argument, Object::Decimal(_)))?;
    let plain = Specifier { flags: specifier.flags.replace(['0', ','], ""), ..Specifier::default() };
    Some(if value.is_nan() { "NaN".to_owned() } else { finish_text(&plain, value < 0.0, "Infinity") })
}

fn finish_text(specifier: &Specifier, negative: bool, text: &str) -> String {
    finish(specifier, negative, "").replace(')', "") + text + if negative && specifier.has('(') { ")" } else { "" }
}

fn is_negative(argument: &Object) -> bool {
    match argument {
        Object::Decimal(value) => value.to_string().starts_with('-'),
        other => other.as_f64().is_some_and(f64::is_sign_negative),
    }
}

fn decimal(specifier: &Specifier, argument: &Object) -> Result<String> {
    if let Some(text) = not_finite(specifier, argument) {
        return Ok(text);
    }
    let value = to_decimal(argument)?;
    let precision = specifier.precision.unwrap_or(6);
    let scientific = specifier.conversion.eq_ignore_ascii_case(&'e');
    if scientific && specifier.has(',') {
        fail!("FormatFlagsConversionMismatchException: '%e'");
    }
    let digits = if scientific { value.to_scientific(precision)? } else { value.to_plain(precision)? };
    let point = if precision == 0 && specifier.has('#') { "." } else { "" };
    Ok(finish(specifier, is_negative(argument), &format!("{digits}{point}")))
}

fn general_decimal(specifier: &Specifier, argument: &Object) -> Result<String> {
    if specifier.has('#') {
        fail!("FormatFlagsConversionMismatchException: '%g'");
    }
    if let Some(text) = not_finite(specifier, argument) {
        return Ok(text);
    }
    let value = to_decimal(argument)?;
    let precision = specifier.precision.unwrap_or(6).max(1);
    let scientific = value.to_scientific(precision - 1)?;
    let exponent: i64 = scientific.split_once('e').and_then(|(_, exponent)| exponent.parse().ok()).unwrap_or(0);
    let digits = if value.is_zero() {
        value.to_plain(precision - 1)?
    } else if (-4..precision as i64).contains(&exponent) {
        value.to_plain((precision as i64 - 1 - exponent) as usize)?
    } else {
        scientific
    };
    Ok(finish(specifier, is_negative(argument), &digits))
}
