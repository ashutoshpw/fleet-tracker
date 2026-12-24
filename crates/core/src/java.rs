//! Small pieces of Java's standard library whose exact behaviour shows in Traccar's output.

use anyhow::{Context as _, Result, bail};

/// `Integer.parseInt(text)`.
pub fn parse_int(text: &str) -> Result<i32> {
    text.parse().with_context(|| format!("not a number: {text:?}"))
}

/// `Integer.parseInt(text, radix)`.
pub fn parse_int_radix(text: &str, radix: u32) -> Result<i32> {
    i32::from_str_radix(text, radix).with_context(|| format!("not a number: {text:?}"))
}

/// `Long.parseLong(text)`.
pub fn parse_long(text: &str) -> Result<i64> {
    text.parse().with_context(|| format!("not a number: {text:?}"))
}

/// `Long.parseLong(text, radix)`.
pub fn parse_long_radix(text: &str, radix: u32) -> Result<i64> {
    i64::from_str_radix(text, radix).with_context(|| format!("not a number: {text:?}"))
}

/// `text.trim()`: drops spaces and control characters, and no other white space.
pub fn trim(text: &str) -> &str {
    text.trim_matches(|c| c <= ' ')
}

/// `text.getBytes(US_ASCII)`: other characters become `?`.
pub fn ascii_bytes(text: &str) -> Vec<u8> {
    text.chars().map(|c| if c.is_ascii() { c as u8 } else { b'?' }).collect()
}

/// `Double.parseDouble(text)`: allows surrounding spaces and a `d` or `f` suffix.
pub fn parse_double(text: &str) -> Result<f64> {
    let trimmed = trim(text);
    let number =
        trimmed.strip_suffix(['d', 'D', 'f', 'F']).filter(|n| n.ends_with(|c: char| c.is_ascii_digit() || c == '.'));
    let number = number.unwrap_or(trimmed);
    let valid = matches!(number.trim_start_matches(['+', '-']), "NaN" | "Infinity")
        || number.bytes().all(|b| b.is_ascii_digit() || b"+-.eE".contains(&b));
    if !valid {
        bail!("not a number: {text:?}");
    }
    number.parse().with_context(|| format!("not a number: {text:?}"))
}

/// `Double.toString(value)`: always has a decimal point, and uses `1.0E10` outside 0.001 to 10000000.
pub fn double_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_owned();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_owned();
    }
    let magnitude = value.abs();
    if value == 0.0 || (1e-3..1e7).contains(&magnitude) {
        return format!("{value:?}");
    }
    let text = format!("{value:e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let point = if mantissa.contains('.') { "" } else { ".0" };
    format!("{mantissa}{point}E{exponent}")
}

/// `text.length()` for text that came from single-byte data.
pub fn len(text: &str) -> i32 {
    if text.is_ascii() { text.len() as i32 } else { text.chars().map(|c| c.len_utf16() as i32).sum() }
}

/// `text.substring(from, to)`, counted in characters. An error where Java would throw.
pub fn substring(text: &str, from: i32, to: i32) -> Result<&str> {
    if from < 0 || to < from {
        bail!("invalid range {from}..{to}");
    }
    let (from, to) = (from as usize, to as usize);
    if text.is_ascii() {
        return text.get(from..to).with_context(|| format!("range {from}..{to} exceeds {}", text.len()));
    }
    let mut offsets = text.char_indices().map(|(i, _)| i).chain([text.len()]);
    let start = offsets.clone().nth(from).context("start out of bounds")?;
    let end = offsets.nth(to).context("end out of bounds")?;
    Ok(&text[start..end])
}

/// `text.substring(from)`.
pub fn substring_from(text: &str, from: i32) -> Result<&str> {
    if from < 0 {
        bail!("invalid start {from}");
    }
    let start = text.char_indices().map(|(i, _)| i).chain([text.len()]).nth(from as usize);
    Ok(&text[start.context("start out of bounds")?..])
}

/// `text.charAt(index)`.
pub fn char_at(text: &str, index: i32) -> Result<char> {
    let index = usize::try_from(index).context("negative index")?;
    text.chars().nth(index).with_context(|| format!("index {index} out of bounds"))
}

/// `text.split(separator)`: drops empty parts at the end. The separator is plain text, not a pattern.
pub fn split<'a>(text: &'a str, separator: &str) -> Vec<&'a str> {
    let mut parts: Vec<&str> = text.split(separator).collect();
    if parts.len() > 1 {
        while parts.last().is_some_and(|part| part.is_empty()) {
            parts.pop();
        }
    }
    parts
}

/// `text.split(regex)` for a separator pattern such as `[,;]` or `\\s+`.
pub fn split_regex<'a>(text: &'a str, pattern: &fancy_regex::Regex) -> Result<Vec<&'a str>> {
    let mut parts = Vec::new();
    let mut start = 0;
    for found in pattern.find_iter(text) {
        let found = found?;
        if found.end() == 0 {
            continue;
        }
        parts.push(&text[start..found.start()]);
        start = found.end();
    }
    parts.push(&text[start..]);
    if parts.len() > 1 {
        while parts.last().is_some_and(|part| part.is_empty()) {
            parts.pop();
        }
    }
    Ok(parts)
}

/// `parts[index]`, with an error where Java would throw.
pub fn at<'a>(parts: &[&'a str], index: i32) -> Result<&'a str> {
    usize::try_from(index)
        .ok()
        .and_then(|i| parts.get(i).copied())
        .with_context(|| format!("index {index} out of bounds for {}", parts.len()))
}

/// `Math.round(double)`: halves round up.
pub fn round(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles_print_like_java() {
        for (value, text) in [
            (1.0, "1.0"),
            (0.001, "0.001"),
            (0.0001, "1.0E-4"),
            (1.5e10, "1.5E10"),
            (12345678.0, "1.2345678E7"),
            (9999999.0, "9999999.0"),
            (-0.0, "-0.0"),
        ] {
            assert_eq!(double_to_string(value), text);
        }
    }

    #[test]
    fn trims_like_java() {
        assert_eq!(trim("\0 a b\u{11}\r\n"), "a b");
        assert_eq!(trim("\u{a0}a"), "\u{a0}a");
        assert_eq!(parse_double("44.5\u{11}").unwrap(), 44.5);
    }

    #[test]
    fn splits_like_java() {
        assert_eq!(split("a,b,,", ","), ["a", "b"]);
        assert_eq!(split(",a", ","), ["", "a"]);
        assert_eq!(split("", ","), [""]);
        assert!(split(",", ",").is_empty());
    }
}
