// Ported from Apache Commons JEXL 3.7.1 (https://commons.apache.org/proper/commons-jexl/),
// Copyright 2001-2026 The Apache Software Foundation, Apache License 2.0. Modified: rewritten in Rust.

//! Splits an expression into tokens. The longest token wins, as in JEXL's generated lexer.

use crate::decimal::Decimal;
use crate::error::{Error, Result, fail};
use crate::syntax::Literal;

#[derive(Clone, Debug, PartialEq)]
pub enum Token {
    /// A name, which may be a keyword.
    Word(Box<str>),
    /// What follows a dot. Never a keyword.
    Member(Box<str>),
    Symbol(&'static str),
    Number(Literal),
    String(Box<str>),
    /// Text between backquotes, not yet unescaped.
    Template(Box<str>),
    Regex(Box<str>),
    End,
}

#[derive(Clone, Debug)]
pub struct Lexeme {
    pub token: Token,
    pub start: usize,
    pub end: usize,
    /// Line of the first and the last character.
    pub lines: (u32, u32),
}

/// Longer symbols come before their prefixes.
const SYMBOLS: [&str; 64] = [
    ">>>=",
    ">>>",
    "===",
    "!==",
    "...",
    "<<=",
    ">>=",
    "&&",
    "||",
    "?:",
    "??",
    "?.",
    "?[",
    "==",
    "!=",
    ">=",
    "<=",
    "=~",
    "!~",
    "=^",
    "=$",
    "!^",
    "!$",
    "+=",
    "-=",
    "*=",
    "/=",
    "%=",
    "&=",
    "|=",
    "^=",
    "++",
    "--",
    "->",
    "=>",
    "..",
    "<<",
    ">>",
    "(",
    ")",
    "{",
    "}",
    "[",
    "]",
    ";",
    ":",
    ",",
    ".",
    "?",
    "<",
    ">",
    "=",
    "+",
    "-",
    "*",
    "/",
    "%",
    "!",
    "&",
    "|",
    "^",
    "~",
    "#pragma",
    "!instanceof",
];

struct Lexer<'a> {
    source: &'a str,
    position: usize,
    line: u32,
}

/// All tokens, with an [`Token::End`] at the end.
pub fn tokenize(source: &str) -> Result<Vec<Lexeme>> {
    let mut lexer = Lexer { source, position: 0, line: 1 };
    let mut lexemes = Vec::new();
    let mut after_dot = false;
    loop {
        lexer.skip_blanks()?;
        let (start, line) = (lexer.position, lexer.line);
        let token = lexer.next(after_dot)?;
        after_dot = match token {
            Token::Symbol("." | "?.") => true,
            Token::Symbol(_) => after_dot,
            _ => false,
        };
        lexer.line += source[start..lexer.position].matches('\n').count() as u32;
        let done = token == Token::End;
        lexemes.push(Lexeme { token, start, end: lexer.position, lines: (line, lexer.line) });
        if done {
            return Ok(lexemes);
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '@')
}

fn length_while(text: &str, test: impl Fn(char) -> bool) -> usize {
    text.find(|c| !test(c)).unwrap_or(text.len())
}

fn digits(text: &str) -> usize {
    length_while(text, |c| c.is_ascii_digit())
}

impl<'a> Lexer<'a> {
    fn rest(&self) -> &'a str {
        &self.source[self.position..]
    }

    fn skip_blanks(&mut self) -> Result<()> {
        loop {
            let rest = self.rest();
            let length = if rest.starts_with([' ', '\t', '\n', '\r', '\x0C']) {
                1
            } else if rest.starts_with("//") || rest.starts_with("##") {
                rest.find(['\n', '\r']).unwrap_or(rest.len())
            } else if let Some(comment) = rest.strip_prefix("/*") {
                match comment.find("*/") {
                    Some(end) => end + 4,
                    None => fail!("comment does not end"),
                }
            } else {
                return Ok(());
            };
            self.line += rest[..length].matches('\n').count() as u32;
            self.position += length;
        }
    }

    fn next(&mut self, after_dot: bool) -> Result<Token> {
        let rest = self.rest();
        let Some(first) = rest.chars().next() else { return Ok(Token::End) };
        let (token, length) = if after_dot && is_word(first) {
            let length = length_while(rest, is_word);
            (Token::Member(rest[..length].into()), length)
        } else if first == '\'' || first == '"' {
            let length = quoted_length(rest, first)?;
            (Token::String(unescape(&rest[1..length - 1], first).into()), length)
        } else if first == '`' {
            let length = quoted_length(rest, first)?;
            (Token::Template(rest[1..length - 1].into()), length)
        } else if let Some(regex) = regex(rest) {
            regex
        } else if let Some((literal, length)) = number(rest)?.filter(|_| !after_dot) {
            (Token::Number(literal), length)
        } else if is_word(first) && !first.is_ascii_digit() {
            word(rest)
        } else {
            match SYMBOLS.iter().filter(|symbol| rest.starts_with(**symbol)).max_by_key(|symbol| symbol.len()) {
                Some(symbol) => (Token::Symbol(symbol), symbol.len()),
                None => fail!("unexpected character '{first}'"),
            }
        };
        self.position += length;
        Ok(token)
    }
}

/// Length of quoted text with its quotes.
fn quoted_length(text: &str, quote: char) -> Result<usize> {
    let mut escaped = false;
    for (index, c) in text.char_indices().skip(1) {
        match c {
            '\n' | '\r' | '\u{2028}' | '\u{2029}' if quote != '`' => break,
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if c == quote => return Ok(index + 1),
            _ => {}
        }
    }
    fail!("text does not end")
}

/// Resolves escapes. Unknown ones keep their backslash. A `quote` of `\0` stands for either quote.
pub fn unescape(text: &str, quote: char) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(text.len());
    let mut chars = text.chars();
    let mut buffer = [0; 2];
    while let Some(c) = chars.next() {
        if c != '\\' {
            units.extend_from_slice(c.encode_utf16(&mut buffer));
            continue;
        }
        let Some(next) = chars.next() else { break };
        let code = chars.as_str().get(..4).filter(|code| code.bytes().all(|b| b.is_ascii_hexdigit()));
        let plain = match next {
            'u' if code.is_some() => {
                units.extend(code.and_then(|code| u16::from_str_radix(code, 16).ok()));
                chars = chars.as_str()[4..].chars();
                continue;
            }
            '\\' => '\\',
            c if c == quote || quote == '\0' && matches!(c, '\'' | '"') => c,
            'b' => '\x08',
            't' => '\t',
            'n' => '\n',
            'f' => '\x0C',
            'r' => '\r',
            other => {
                units.push('\\' as u16);
                other
            }
        };
        units.extend_from_slice(plain.encode_utf16(&mut buffer));
    }
    String::from_utf16_lossy(&units)
}

/// `~/pattern/`, in which `\/` stands for a slash.
fn regex(text: &str) -> Option<(Token, usize)> {
    let body = text.strip_prefix("~/")?;
    let mut pattern = String::new();
    let mut chars = body.char_indices().peekable();
    while let Some((index, c)) = chars.next() {
        match c {
            '/' => return Some((Token::Regex(pattern.into()), index + 3)),
            '\n' | '\r' | '\t' | '\x0C' | '\x08' | '\u{2028}' | '\u{2029}' => return None,
            '\\' if chars.peek().is_some_and(|(_, next)| *next == '/') => {
                chars.next();
                pattern.push('/');
            }
            c => pattern.push(c),
        }
    }
    None
}

/// A name, in which a backslash can put a blank, a quote or a backslash.
fn word(text: &str) -> (Token, usize) {
    let mut name = String::new();
    let mut chars = text.char_indices().peekable();
    let mut end = text.len();
    while let Some((index, c)) = chars.next() {
        let escaped = chars.peek().map(|(_, next)| *next).filter(|next| matches!(next, ' ' | '\'' | '"' | '\\'));
        match (c, escaped) {
            ('\\', Some(next)) => {
                chars.next();
                name.push(next);
            }
            (c, _) if is_word(c) => name.push(c),
            _ => {
                end = index;
                break;
            }
        }
    }
    (Token::Word(name.into()), end)
}

fn number(text: &str) -> Result<Option<(Literal, usize)>> {
    if text.starts_with("#NaN") {
        return Ok(Some((Literal::Double(f64::NAN), 4)));
    }
    match (float_length(text), whole_length(text)) {
        (Some(length), whole) if whole.is_none_or(|whole| length > whole) => {
            Ok(Some((parse_float(&text[..length])?, length)))
        }
        (_, Some(length)) => Ok(Some((parse_whole(&text[..length])?, length))),
        _ => Ok(None),
    }
}

/// An exponent, a type letter or both.
fn float_suffix(text: &str) -> usize {
    let mut length = 0;
    if text.starts_with(['e', 'E']) {
        let sign = text[1..].starts_with(['+', '-']) as usize;
        let count = digits(&text[1 + sign..]);
        if count > 0 {
            length = 1 + sign + count;
        }
    }
    length + text[length..].starts_with(['f', 'F', 'd', 'D', 'b', 'B']) as usize
}

fn float_length(text: &str) -> Option<usize> {
    let whole = digits(text);
    let has_point = text[whole..].starts_with('.');
    let fraction = if has_point { digits(&text[whole + 1..]) } else { 0 };
    let mantissa = whole + if has_point { 1 + fraction } else { 0 };
    let suffix = float_suffix(&text[mantissa..]);
    match (whole > 0, fraction > 0, suffix > 0) {
        (true, true, _) | (_, _, true) if whole + fraction > 0 => Some(mantissa + suffix),
        _ => None,
    }
}

fn whole_length(text: &str) -> Option<usize> {
    let count = digits(text);
    let length = if text.starts_with(['0']) {
        let hex = text.get(1..2).filter(|x| x.eq_ignore_ascii_case("x"));
        let hex_digits = hex.map_or(0, |_| length_while(&text[2..], |c| c.is_ascii_hexdigit()));
        if hex_digits > 0 { 2 + hex_digits } else { length_while(text, |c| ('0'..='7').contains(&c)) }
    } else if count > 0 {
        count
    } else {
        return None;
    };
    Some(length + text[length..].starts_with(['l', 'L', 'h', 'H']) as usize)
}

/// Digits a `BigInteger` literal may have, by base.
fn max_digits(base: u32) -> usize {
    match base {
        16 => 28,
        8 => 38,
        _ => 34,
    }
}

fn parse_whole(text: &str) -> Result<Literal> {
    let (body, suffix) = match text.char_indices().next_back() {
        Some((index, suffix @ ('l' | 'L' | 'h' | 'H'))) => (&text[..index], Some(suffix.to_ascii_lowercase())),
        _ => (text, None),
    };
    let (base, body) = match body.strip_prefix("0x").or_else(|| body.strip_prefix("0X")) {
        Some(hex) => (16, hex),
        None if body.starts_with('0') => (8, body),
        None => (10, body),
    };
    let invalid = |_| Error::new(format!("invalid number: {text}"));
    let big = || {
        if body.len() > max_digits(base) {
            fail!("BigInteger literal too long");
        }
        i128::from_str_radix(body, base).map(Literal::BigInteger).map_err(invalid)
    };
    match suffix {
        Some('l') => i64::from_str_radix(body, base).map(Literal::Long).map_err(invalid),
        Some(_) => big(),
        None => match (i32::from_str_radix(body, base), i64::from_str_radix(body, base)) {
            (Ok(value), _) => Ok(Literal::Int(value)),
            (_, Ok(value)) => Ok(Literal::Long(value)),
            _ => big(),
        },
    }
}

pub fn parse_float(text: &str) -> Result<Literal> {
    let invalid = || Error::new(format!("invalid number: {text}"));
    let body = &text[..text.len().saturating_sub(1)];
    Ok(match text.bytes().last() {
        Some(b'b' | b'B') => Literal::Decimal(Decimal::parse(body).ok_or_else(invalid)?),
        Some(b'f' | b'F') => Literal::Float(body.parse().map_err(|_| invalid())?),
        Some(b'd' | b'D') => Literal::Double(body.parse().map_err(|_| invalid())?),
        _ => Literal::Double(text.parse().map_err(|_| invalid())?),
    })
}
