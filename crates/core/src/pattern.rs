// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2012 - 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

//! Regular expressions built from Traccar's pattern notation, and a reader for their groups.

use std::sync::{LazyLock, OnceLock};

use anyhow::{Context as _, Result};
use fancy_regex::Regex;

use crate::date::{Date, DateBuilder, TimeZone};
use crate::java;

/// Builds a pattern from fragments. Fragment order and quirks follow Traccar's `PatternBuilder`.
#[derive(Clone, Debug, Default)]
pub struct PatternBuilder {
    fragments: Vec<String>,
}

impl PatternBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes the previous fragment optional.
    pub fn optional(self) -> Self {
        self.optional_n(1)
    }

    /// Makes the previous `count` fragments optional.
    pub fn optional_n(mut self, count: usize) -> Self {
        self.fragments.insert(self.fragments.len() - count, "(?:".to_owned());
        self.fragments.push(")?".to_owned());
        self
    }

    /// A regular expression. A `|` at the end is a literal delimiter.
    pub fn expression(mut self, text: &str) -> Self {
        self.fragments.push(escape_last_bar(text));
        self
    }

    /// Literal text.
    pub fn text(mut self, text: &str) -> Self {
        let mut out = String::new();
        for c in text.chars() {
            if "\\.[{()*+?^$|".contains(c) {
                out.push('\\');
            }
            out.push(c);
        }
        self.fragments.push(out);
        self
    }

    /// Numbers: `d` is a digit, `x` a hex digit, `dd` two digits. A dot is literal.
    pub fn number(mut self, text: &str) -> Self {
        let mut s = text.replace("dddd", "d{4}").replace("ddd", "d{3}").replace("dd", "d{2}");
        s = s.replace("xxxx", "x{4}").replace("xxx", "x{3}").replace("xx", "x{2}");
        s = s.replace('d', "\\d").replace('x', "[0-9a-fA-F]").replace('.', "\\.");
        s = escape_last_bar(&s);
        if s.starts_with('|') {
            s.insert(0, '\\');
        }
        self.fragments.push(s);
        self
    }

    pub fn any(mut self) -> Self {
        self.fragments.push(".*".to_owned());
        self
    }

    /// Bytes in hex. Traccar escapes each pair of hex digits.
    pub fn binary(mut self, text: &str) -> Self {
        let mut out = String::new();
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if i + 1 < bytes.len() && bytes[i].is_ascii_hexdigit() && bytes[i + 1].is_ascii_hexdigit() {
                out.push_str(&format!("\\x{}", &text[i..i + 2]));
                i += 2;
            } else {
                out.push(bytes[i] as char);
                i += 1;
            }
        }
        self.fragments.push(out);
        self
    }

    pub fn or(mut self) -> Self {
        self.fragments.push("|".to_owned());
        self
    }

    pub fn group_begin(self) -> Self {
        self.expression("(?:")
    }

    pub fn group_end(self) -> Self {
        self.expression(")")
    }

    /// Ends a group with a suffix such as `?` or `*`.
    pub fn group_end_with(self, suffix: &str) -> Self {
        self.expression(&format!("){suffix}"))
    }

    /// # Panics
    /// On an invalid expression. Patterns are constants, and tests compile all of them.
    pub fn compile(self) -> Pattern {
        Pattern::new(&self.fragments.concat())
    }
}

fn escape_last_bar(text: &str) -> String {
    match text.strip_suffix('|') {
        Some(rest) => format!("{rest}\\|"),
        None => text.to_owned(),
    }
}

/// A compiled pattern where `.` also matches line breaks.
#[derive(Debug)]
pub struct Pattern {
    source: String,
    full: Regex,
    find: OnceLock<Regex>,
}

/// A pattern in a `static`.
pub type LazyPattern = LazyLock<Pattern>;

impl Pattern {
    /// # Panics
    /// On an invalid expression.
    pub fn new(expression: &str) -> Self {
        let source = convert(expression);
        let full = Regex::new(&format!(r"(?s)\A(?:{source})\z")).unwrap_or_else(|e| panic!("pattern {source}: {e}"));
        Self { source, full, find: OnceLock::new() }
    }

    fn find_regex(&self) -> &Regex {
        self.find.get_or_init(|| Regex::new(&format!("(?s){}", self.source)).expect("already compiled once"))
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.full.is_match(text).unwrap_or(false)
    }
}

/// Java's `$` also matches before a line break that ends the text.
const END_OF_TEXT: &str = "(?=(?:\\r\\n|[\\n\\r\u{85}\u{2028}\u{2029}])?\\z)";

/// Rewrites Java syntax for the Rust engine: ASCII classes and unescaped brackets inside a class.
fn convert(expression: &str) -> String {
    let mut out = String::with_capacity(expression.len() * 2);
    let mut chars = expression.chars().peekable();
    let mut class_start: Option<usize> = None;
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                let Some(next) = chars.next() else { break };
                let class = match next {
                    'd' => "0-9",
                    'w' => "0-9A-Za-z_",
                    's' => " \\t\\n\\x0B\\x0C\\r",
                    'D' | 'W' | 'S' => {
                        let negated = ["[^0-9]", "[^0-9A-Za-z_]", "[^ \\t\\n\\x0B\\x0C\\r]"];
                        out.push_str(negated["DWS".find(next).unwrap_or(0)]);
                        continue;
                    }
                    'p' if chars.clone().take(8).eq("{XDigit}".chars()) => {
                        chars.nth(7);
                        out.push_str(if class_start.is_some() { "0-9A-Fa-f" } else { "[0-9A-Fa-f]" });
                        continue;
                    }
                    'p' => {
                        out.push_str("\\p");
                        continue;
                    }
                    _ => {
                        if next.is_ascii_alphanumeric() || next.is_ascii_punctuation() && next != '<' && next != '>' {
                            out.push('\\');
                        }
                        out.push(next);
                        continue;
                    }
                };
                if class_start.is_some() {
                    out.push_str(class);
                } else {
                    out.push('[');
                    out.push_str(class);
                    out.push(']');
                }
            }
            '$' if class_start.is_none() => out.push_str(END_OF_TEXT),
            '[' if class_start.is_none() => {
                out.push('[');
                if chars.next_if_eq(&'^').is_some() {
                    out.push('^');
                }
                class_start = Some(out.len());
            }
            '[' => out.push_str("\\["),
            ']' if class_start == Some(out.len()) => out.push_str("\\]"),
            ']' => {
                class_start = None;
                out.push(']');
            }
            '&' | '~' if class_start.is_some() => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoordinateFormat {
    DegDeg,
    DegDegHem,
    DegHem,
    DegMinMin,
    DegMinHem,
    DegMinMinHem,
    HemDegMinMin,
    HemDeg,
    HemDegMin,
    HemDegMinHem,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateTimeFormat {
    Hms,
    Smh,
    HmsYmd,
    HmsDmy,
    SmhYmd,
    SmhDmy,
    DmyHms,
    DmyHmss,
    YmdHms,
    YmdHmss,
}

/// Reads the groups of a match one after another.
#[derive(Debug)]
pub struct Parser<'a> {
    pattern: &'a Pattern,
    input: &'a str,
    groups: Vec<Option<&'a str>>,
    position: usize,
    next_search: usize,
}

impl<'a> Parser<'a> {
    pub fn new(pattern: &'a Pattern, input: &'a str) -> Self {
        Self { pattern, input, groups: Vec::new(), position: 1, next_search: 0 }
    }

    /// Whether the whole input matches.
    pub fn matches(&mut self) -> bool {
        self.capture(&self.pattern.full, 0)
    }

    /// Finds the next match anywhere in the input.
    pub fn find(&mut self) -> bool {
        self.next_search <= self.input.len() && self.capture(self.pattern.find_regex(), self.next_search)
    }

    fn capture(&mut self, regex: &Regex, start: usize) -> bool {
        self.position = 1;
        let Ok(Some(captures)) = regex.captures_from_pos(self.input, start) else { return false };
        self.groups = (0..captures.len()).map(|i| captures.get(i).map(|m| m.as_str())).collect();
        if let Some(whole) = captures.get(0) {
            let step = self.input[whole.end()..].chars().next().map_or(1, char::len_utf8);
            self.next_search = if whole.end() == whole.start() { whole.end() + step } else { whole.end() };
        }
        true
    }

    fn group(&self, index: usize) -> Option<&'a str> {
        self.groups.get(index).copied().flatten()
    }

    pub fn skip(&mut self, number: usize) {
        self.position += number;
    }

    /// Whether the next group has text. An empty one is skipped.
    pub fn has_next(&mut self) -> bool {
        self.has_next_n(1)
    }

    /// Whether the next `number` groups all have text. If not, all of them are skipped.
    pub fn has_next_n(&mut self, number: usize) -> bool {
        let filled = (self.position..self.position + number).all(|i| self.group(i).is_some_and(|v| !v.is_empty()));
        if !filled {
            self.position += number;
        }
        filled
    }

    /// Whether any of the next `number` groups has text. If not, all of them are skipped.
    pub fn has_next_any(&mut self, number: usize) -> bool {
        let filled = (self.position..self.position + number).any(|i| self.group(i).is_some_and(|v| !v.is_empty()));
        if !filled {
            self.position += number;
        }
        filled
    }

    /// The next group. `None` when it took no part in the match.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Option<&'a str> {
        self.position += 1;
        self.group(self.position - 1)
    }

    /// The next group, or an error where Java would fail on `null`.
    pub fn next_str(&mut self) -> Result<&'a str> {
        self.next().context("missing value")
    }

    pub fn next_int(&mut self) -> Result<Option<i32>> {
        if self.has_next() { java::parse_int(self.next_str()?).map(Some) } else { Ok(None) }
    }

    pub fn next_int_or(&mut self, default: i32) -> Result<i32> {
        Ok(self.next_int()?.unwrap_or(default))
    }

    pub fn next_hex_int(&mut self) -> Result<Option<i32>> {
        if self.has_next() { java::parse_int_radix(self.next_str()?, 16).map(Some) } else { Ok(None) }
    }

    pub fn next_hex_int_or(&mut self, default: i32) -> Result<i32> {
        Ok(self.next_hex_int()?.unwrap_or(default))
    }

    pub fn next_bin_int(&mut self) -> Result<Option<i32>> {
        if self.has_next() { java::parse_int_radix(self.next_str()?, 2).map(Some) } else { Ok(None) }
    }

    pub fn next_bin_int_or(&mut self, default: i32) -> Result<i32> {
        Ok(self.next_bin_int()?.unwrap_or(default))
    }

    pub fn next_long(&mut self) -> Result<Option<i64>> {
        if self.has_next() { java::parse_long(self.next_str()?).map(Some) } else { Ok(None) }
    }

    pub fn next_long_or(&mut self, default: i64) -> Result<i64> {
        Ok(self.next_long()?.unwrap_or(default))
    }

    pub fn next_hex_long(&mut self) -> Result<Option<i64>> {
        if self.has_next() { java::parse_long_radix(self.next_str()?, 16).map(Some) } else { Ok(None) }
    }

    /// Java `nextLong(radix, default)`.
    pub fn next_long_radix_or(&mut self, radix: u32, default: i64) -> Result<i64> {
        if self.has_next() { java::parse_long_radix(self.next_str()?, radix) } else { Ok(default) }
    }

    pub fn next_double(&mut self) -> Result<Option<f64>> {
        if self.has_next() { java::parse_double(self.next_str()?).map(Some) } else { Ok(None) }
    }

    pub fn next_double_or(&mut self, default: f64) -> Result<f64> {
        Ok(self.next_double()?.unwrap_or(default))
    }

    /// Two groups joined with a decimal point.
    fn next_joined(&mut self) -> Result<f64> {
        let whole = self.next().unwrap_or("null");
        let fraction = self.next().unwrap_or("null");
        java::parse_double(&format!("{whole}.{fraction}"))
    }

    /// Java `nextCoordinate()`: degrees, minutes, hemisphere.
    pub fn next_coordinate(&mut self) -> Result<f64> {
        self.next_coordinate_as(CoordinateFormat::DegMinHem)
    }

    pub fn next_coordinate_as(&mut self, format: CoordinateFormat) -> Result<f64> {
        use CoordinateFormat::*;
        let mut hemisphere = None;
        if matches!(format, HemDeg | HemDegMin | HemDegMinHem | HemDegMinMin) {
            hemisphere = self.next();
        }
        let mut coordinate = match format {
            DegDeg | DegDegHem => self.next_joined()?,
            DegHem | HemDeg => self.next_double_or(0.0)?,
            DegMinMin | DegMinMinHem | HemDegMinMin => self.next_int_or(0)? as f64 + self.next_joined()? / 60.0,
            DegMinHem | HemDegMin | HemDegMinHem => self.next_int_or(0)? as f64 + self.next_double_or(0.0)? / 60.0,
        };
        match format {
            DegDegHem | DegHem | DegMinMinHem | DegMinHem => hemisphere = self.next(),
            HemDegMinHem if self.has_next() => hemisphere = self.next(),
            _ => {}
        }
        if matches!(hemisphere, Some("S" | "W" | "-")) {
            coordinate = -coordinate.abs();
        }
        Ok(coordinate)
    }

    /// Java `nextDateTime()`: year, month, day, hour, minute, second in UTC.
    pub fn next_date_time(&mut self) -> Result<Date> {
        self.next_date_time_in(DateTimeFormat::YmdHms, TimeZone::UTC)
    }

    pub fn next_date_time_as(&mut self, format: DateTimeFormat) -> Result<Date> {
        self.next_date_time_in(format, TimeZone::UTC)
    }

    pub fn next_date_time_in(&mut self, format: DateTimeFormat, zone: TimeZone) -> Result<Date> {
        use DateTimeFormat::*;
        let mut read = || self.next_int_or(0);
        let (mut date, time) = match format {
            Hms => (None, [read()?, read()?, read()?]),
            Smh => {
                let [s, m, h] = [read()?, read()?, read()?];
                (None, [h, m, s])
            }
            HmsYmd | HmsDmy | SmhYmd | SmhDmy => {
                let [a, b, c] = [read()?, read()?, read()?];
                let time = if matches!(format, HmsYmd | HmsDmy) { [a, b, c] } else { [c, b, a] };
                let [a, b, c] = [read()?, read()?, read()?];
                (Some(if matches!(format, HmsYmd | SmhYmd) { [a, b, c] } else { [c, b, a] }), time)
            }
            DmyHms | DmyHmss => {
                let [d, m, y] = [read()?, read()?, read()?];
                (Some([y, m, d]), [read()?, read()?, read()?])
            }
            YmdHms | YmdHmss => (Some([read()?, read()?, read()?]), [read()?, read()?, read()?]),
        };
        let millis = if matches!(format, YmdHmss | DmyHmss) { read()? } else { 0 };
        if let Some([year, ..]) = &mut date
            && (0..100).contains(year)
        {
            *year += 2000;
        }
        let builder = match date {
            Some([year, month, day]) => DateBuilder::with_zone(zone).set_date(year, month, day),
            None => DateBuilder::from_date_in(Date::now(), zone),
        };
        Ok(builder.set_time_millis(time[0], time[1], time[2], millis).get_date())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_groups_in_order() {
        let pattern = PatternBuilder::new()
            .text("IMEI,")
            .number("(d+),")
            .number("(dddd)/(dd)/(dd), ")
            .number("(dd):(dd):(dd), ")
            .expression("([NS]), ")
            .number("Lat:(dd)(d+.d+), ")
            .expression("([^,[]*)|")
            .any()
            .compile();
        let mut parser = Parser::new(&pattern, "IMEI,1234,2012/12/11, 10:09:08, S, Lat:1030.5000, ab|\nrest");
        assert!(parser.matches());
        assert_eq!(parser.next(), Some("1234"));
        assert_eq!(parser.next_date_time().unwrap().to_iso(), "2012-12-11T10:09:08.000+00:00");
        assert_eq!(parser.next_coordinate_as(CoordinateFormat::HemDegMin).unwrap(), -(10.0 + 30.5 / 60.0));
        assert_eq!(parser.next(), Some("ab"));
    }

    #[test]
    fn finds_repeatedly() {
        let pattern = PatternBuilder::new().number("(d+)").compile();
        let mut parser = Parser::new(&pattern, "1 22 333");
        let mut found = Vec::new();
        while parser.find() {
            found.push(parser.next_int().unwrap().unwrap());
        }
        assert_eq!(found, [1, 22, 333]);
    }
}
