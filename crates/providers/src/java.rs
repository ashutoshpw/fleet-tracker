//! Text formats of Java's standard library and of Jackson, digit for digit.

use std::io;

use anyhow::Result;
use fleet_core::java::double_to_string;
use serde::Serialize;

/// `String.format("%.{digits}f", value)`. Java rounds the shortest decimal form of the number, halves up,
/// where Rust rounds the exact binary value.
pub fn fixed(value: f64, digits: usize) -> String {
    if !value.is_finite() {
        return double_to_string(value);
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    let text = value.abs().to_string();
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    if fraction.len() <= digits {
        let point = if digits > 0 { "." } else { "" };
        return format!("{sign}{whole}{point}{fraction:0<digits$}");
    }
    let mut number: Vec<u8> = whole.bytes().chain(fraction.bytes().take(digits)).collect();
    if fraction.as_bytes()[digits] >= b'5' {
        let mut carry = true;
        for digit in number.iter_mut().rev() {
            if *digit == b'9' {
                *digit = b'0';
            } else {
                *digit += 1;
                carry = false;
                break;
            }
        }
        if carry {
            number.insert(0, b'1');
        }
    }
    let number: String = number.into_iter().map(char::from).collect();
    let (whole, fraction) = number.split_at(number.len() - digits);
    let point = if digits > 0 { "." } else { "" };
    format!("{sign}{whole}{point}{fraction}")
}

/// `String.format(template, latitude, longitude)` for the forms `%f`, `%1$f`, `%2$f` and `%%`.
/// Anything else stays as it is, where Java would throw.
pub fn format_coordinates(template: &str, latitude: f64, longitude: f64) -> String {
    let (latitude, longitude) = (fixed(latitude, 6), fixed(longitude, 6));
    let mut out = String::with_capacity(template.len() + 16);
    let mut rest = template;
    let mut next = 0;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let (length, value) = if rest.starts_with("%f") && next < 2 {
            next += 1;
            (2, if next == 1 { &*latitude } else { &*longitude })
        } else if rest.starts_with("%1$f") {
            (4, &*latitude)
        } else if rest.starts_with("%2$f") {
            (4, &*longitude)
        } else if rest.starts_with("%%") {
            (2, "%")
        } else {
            (1, "%")
        };
        out.push_str(value);
        rest = &rest[length..];
    }
    out.push_str(rest);
    out
}

/// `URLEncoder.encode(text, UTF_8)`.
pub fn url_encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

/// JSON text as Jackson writes it: `1.0E-5` instead of `1e-5`.
pub fn to_json(value: &impl Serialize) -> Result<String> {
    let mut out = Vec::with_capacity(1024);
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, Jackson))?;
    Ok(String::from_utf8(out)?)
}

struct Jackson;

impl serde_json::ser::Formatter for Jackson {
    fn write_f64<W: ?Sized + io::Write>(&mut self, writer: &mut W, value: f64) -> io::Result<()> {
        writer.write_all(double_to_string(value).as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_halves_up_on_decimal_digits() {
        for (value, digits, text) in [
            (0.0000005, 6, "0.000001"),
            (-0.0000001, 6, "-0.000000"),
            (1.005, 2, "1.01"),
            (999.9996, 3, "1000.000"),
            (12.0, 2, "12.00"),
            (0.5, 0, "1"),
            (1e21, 1, "1000000000000000000000.0"),
            (f64::NAN, 2, "NaN"),
        ] {
            assert_eq!(fixed(value, digits), text);
        }
    }

    #[test]
    fn leaves_unknown_formats_alone() {
        assert_eq!(format_coordinates("a%20b=%f&%f&%f&100%", 1.0, 2.0), "a%20b=1.000000&2.000000&%f&100%");
    }
}
