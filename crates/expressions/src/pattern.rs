//! Regular expressions in Java's syntax.

use fancy_regex::{Regex, RegexBuilder};

use crate::error::{Error, Result, fail};

/// JEXL's own limit.
const MAX_PATTERN: usize = 2048;
/// Stops patterns that would try for ages.
const MAX_BACKTRACKING: usize = 100_000;

/// A compiled `java.util.regex.Pattern`.
#[derive(Debug)]
pub struct Pattern {
    source: String,
    /// Matches anywhere in a text.
    search: Regex,
    /// Matches only a whole text.
    whole: Regex,
}

/// Rewrites the few constructs that Java spells differently.
fn translate(source: &str) -> String {
    const CLASSES: [(&str, &str); 14] = [
        ("Alpha", "a-zA-Z"),
        ("Digit", "0-9"),
        ("Alnum", "a-zA-Z0-9"),
        ("Upper", "A-Z"),
        ("Lower", "a-z"),
        ("Punct", r"!-/:-@\[-`{-~"),
        ("Space", r" \t\n\x0B\x0C\r"),
        ("XDigit", "0-9a-fA-F"),
        ("Blank", r" \t"),
        ("Graph", "!-~"),
        ("Print", " -~"),
        ("Cntrl", r"\x00-\x1F\x7F"),
        ("ASCII", r"\x00-\x7F"),
        ("IsDigit", r"\p{Nd}"),
    ];
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    let mut in_class = false;
    while let Some(c) = rest.chars().next() {
        let class = |set: &str, negated: bool| match (in_class, negated) {
            (true, false) => set.to_owned(),
            (true, true) => format!("[^{set}]"),
            (false, _) => format!("[{}{set}]", if negated { "^" } else { "" }),
        };
        let mut taken = c.len_utf8();
        if c == '\\' {
            let next = rest[1..].chars().next();
            taken += next.map_or(0, char::len_utf8);
            // Java's short classes cover only ASCII.
            match next {
                Some('d') => out.push_str(&class("0-9", false)),
                Some('D') => out.push_str(&class("0-9", true)),
                Some('w') => out.push_str(&class("a-zA-Z0-9_", false)),
                Some('W') => out.push_str(&class("a-zA-Z0-9_", true)),
                Some('s') => out.push_str(&class(r" \t\n\x0B\x0C\r", false)),
                Some('S') => out.push_str(&class(r" \t\n\x0B\x0C\r", true)),
                Some('h') => out.push_str(&class(r" \t\xA0", false)),
                Some('Q') => {
                    let quoted = &rest[2..];
                    let end = quoted.find(r"\E");
                    out.push_str(&fancy_regex::escape(&quoted[..end.unwrap_or(quoted.len())]));
                    taken = end.map_or(rest.len(), |end| end + 4);
                }
                Some('p' | 'P') if rest[2..].starts_with('{') => {
                    let name = rest[3..].split('}').next().unwrap_or_default();
                    match CLASSES.iter().find(|(class, _)| *class == name) {
                        Some((_, set)) => {
                            out.push_str(&class(set, next == Some('P')));
                            taken = (4 + name.len()).min(rest.len());
                        }
                        None => out.push_str(&rest[..2]),
                    }
                }
                _ => out.push_str(&rest[..taken]),
            }
        } else {
            match c {
                '[' if in_class => {}
                '[' => in_class = true,
                ']' => in_class = false,
                _ => {}
            }
            out.push(c);
        }
        rest = &rest[taken..];
    }
    out
}

impl Pattern {
    pub fn compile(source: &str) -> Result<Self> {
        if source.len() > MAX_PATTERN {
            fail!("regular expression too long");
        }
        let translated = translate(source);
        let compile = |pattern: &str| {
            let regex = RegexBuilder::new(pattern).backtrack_limit(MAX_BACKTRACKING).build();
            regex.map_err(|error| Error::new(error.to_string()))
        };
        Ok(Self {
            source: source.to_owned(),
            search: compile(&translated)?,
            whole: compile(&format!(r"\A(?:{translated})\z"))?,
        })
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn regex(&self) -> &Regex {
        &self.search
    }

    /// Java `matcher(text).matches()`.
    pub fn matches(&self, text: &str) -> Result<bool> {
        self.whole.is_match(text).map_err(|error| Error::new(error.to_string()))
    }
}
