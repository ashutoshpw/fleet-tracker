// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2015 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Address {
    pub postcode: Option<String>,
    pub country: Option<String>,
    pub state: Option<String>,
    pub district: Option<String>,
    pub settlement: Option<String>,
    pub suburb: Option<String>,
    pub street: Option<String>,
    pub house: Option<String>,
    pub formatted: Option<String>,
}

/// A pattern such as `%h %r, %t, %s, %c`. A part that is not known disappears together with the
/// commas and spaces in front of it.
#[derive(Clone, Debug)]
pub struct AddressFormat(String);

impl Default for AddressFormat {
    fn default() -> Self {
        Self::new("%h %r, %t, %s, %c")
    }
}

const SEPARATORS: [char; 2] = [',', ' '];

impl AddressFormat {
    pub fn new(format: &str) -> Self {
        Self(format.to_owned())
    }

    pub fn format(&self, address: &Address) -> String {
        let parts = [
            ("%p", &address.postcode),
            ("%c", &address.country),
            ("%s", &address.state),
            ("%d", &address.district),
            ("%t", &address.settlement),
            ("%u", &address.suburb),
            ("%r", &address.street),
            ("%h", &address.house),
            ("%f", &address.formatted),
        ];
        let text = parts.into_iter().fold(self.0.clone(), |text, (key, value)| match value {
            Some(value) => text.replace(key, value),
            None => remove(&text, key),
        });
        text.trim_start_matches(SEPARATORS).to_owned()
    }
}

/// Java `text.replaceAll("[, ]*" + key, "")`.
fn remove(text: &str, key: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(key) {
        out.push_str(before.trim_end_matches(SEPARATORS));
        rest = after;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_traccar() {
        let address = Address {
            country: Some("NZ".into()),
            settlement: Some("Auckland".into()),
            street: Some("Queen St".into()),
            house: Some("1A".into()),
            ..Address::default()
        };
        for (format, expected) in [
            ("%h %r %t %d %s %c %p", "1A Queen St Auckland NZ"),
            ("%h %r %t", "1A Queen St Auckland"),
            ("%h %r, %t", "1A Queen St, Auckland"),
            ("%h %r, %t %p", "1A Queen St, Auckland"),
            ("%t %d %c", "Auckland NZ"),
            ("%t, %d, %c", "Auckland, NZ"),
            ("%d %c", "NZ"),
            ("%d, %c", "NZ"),
            ("%p", ""),
        ] {
            assert_eq!(AddressFormat::new(format).format(&address), expected);
        }
    }
}
