//! HTTP messages for protocols that report over HTTP, and an incremental HTTP/1.1 codec.

use anyhow::{Context as _, Result, bail};
use indexmap::IndexMap;

use crate::buf::ByteBuf;

const MAX_HEAD_LENGTH: usize = 16 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct HttpRequest {
    pub method: String,
    pub uri: String,
    pub headers: Vec<(String, String)>,
    pub body: ByteBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: ByteBuf,
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
}

impl HttpRequest {
    pub fn new(method: &str, uri: &str) -> Self {
        Self { method: method.to_owned(), uri: uri.to_owned(), ..Self::default() }
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }

    /// Decoded path without the query.
    pub fn path(&self) -> String {
        percent_decode(self.uri.split('?').next().unwrap_or(""), false)
    }

    /// Java `new QueryStringDecoder(uri).parameters()`.
    pub fn query(&self) -> Params {
        parse_query(self.uri.split_once('?').map_or("", |(_, query)| query))
    }

    /// The body read as `application/x-www-form-urlencoded`.
    pub fn form(&self) -> Params {
        parse_query(&self.body.to_utf8())
    }

    pub fn body_text(&self) -> String {
        self.body.to_utf8()
    }
}

impl HttpResponse {
    pub fn new(status: u16, body: ByteBuf) -> Self {
        let length = body.readable_bytes().to_string();
        Self { status, headers: vec![("content-length".to_owned(), length)], body }
    }

    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }
}

/// Query parameters in order. A name can repeat.
pub type Params = IndexMap<String, Vec<String>>;

/// First value of a parameter.
pub fn first<'a>(params: &'a Params, name: &str) -> Option<&'a str> {
    params.get(name).and_then(|values| values.first()).map(String::as_str)
}

/// Splits `a=1&b=2` the way Netty does: `;` also separates, and a name without `=` has an empty value.
pub fn parse_query(query: &str) -> Params {
    let mut params = Params::new();
    let query = query.split('#').next().unwrap_or("");
    for pair in query.split(['&', ';']).filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        if name.is_empty() {
            continue;
        }
        params.entry(percent_decode(name, true)).or_default().push(percent_decode(value, true));
    }
    params
}

/// Decodes `%41`, and `+` as a space in queries. Text that isn't valid UTF-8 is replaced.
pub fn percent_decode(text: &str, plus: bool) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => match text.get(i + 1..i + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                Some(byte) => {
                    out.push(byte);
                    i += 2;
                }
                None => out.push(b'%'),
            },
            b'+' if plus => out.push(b' '),
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn reason(status: u16) -> &'static str {
    match status {
        100 => "Continue",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        411 => "Length Required",
        413 => "Request Entity Too Large",
        422 => "Unprocessable Entity",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        _ => "Unknown",
    }
}

fn write_message(first_line: String, headers: &[(String, String)], body: &ByteBuf) -> ByteBuf {
    let mut head = first_line;
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    let mut out = ByteBuf::from(head.into_bytes());
    out.write_buf(body);
    out
}

pub fn encode_response(response: &HttpResponse) -> ByteBuf {
    let line = format!("HTTP/1.1 {} {}\r\n", response.status, reason(response.status));
    write_message(line, &response.headers, &response.body)
}

pub fn encode_request(request: &HttpRequest) -> ByteBuf {
    write_message(format!("{} {} HTTP/1.1\r\n", request.method, request.uri), &request.headers, &request.body)
}

pub enum HttpMessage {
    Request(HttpRequest),
    Response(HttpResponse),
}

/// Collects bytes until a whole HTTP message has arrived.
#[derive(Debug)]
pub struct HttpDecoder {
    buffer: Vec<u8>,
    max_length: usize,
    responses: bool,
    continue_sent: bool,
}

impl HttpDecoder {
    pub fn requests(max_length: usize) -> Self {
        Self { buffer: Vec::new(), max_length, responses: false, continue_sent: false }
    }

    pub fn responses(max_length: usize) -> Self {
        Self { responses: true, ..Self::requests(max_length) }
    }

    pub fn push(&mut self, bytes: &[u8]) {
        self.buffer.extend_from_slice(bytes);
    }

    /// Whether the peer waits for `100 Continue`. True once per message.
    pub fn take_continue(&mut self) -> bool {
        let head_end = find(&self.buffer, b"\r\n\r\n");
        let expects = !self.continue_sent
            && head_end.is_some_and(|end| {
                let head = String::from_utf8_lossy(&self.buffer[..end]).to_ascii_lowercase();
                head.contains("\r\nexpect: 100-continue")
            });
        self.continue_sent |= expects;
        expects
    }

    /// The next whole message, or `None` until more bytes arrive.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<HttpMessage>> {
        let start = self.buffer.iter().position(|b| !b"\r\n".contains(b)).unwrap_or(self.buffer.len());
        self.buffer.drain(..start);
        let (head_end, gap) = match (find(&self.buffer, b"\r\n\r\n"), find(&self.buffer, b"\n\n")) {
            (Some(crlf), Some(lf)) if lf < crlf => (lf, 2),
            (Some(crlf), _) => (crlf, 4),
            (None, Some(lf)) => (lf, 2),
            (None, None) if self.buffer.len() > MAX_HEAD_LENGTH => bail!("HTTP header is too long"),
            (None, None) => return Ok(None),
        };
        let head = String::from_utf8_lossy(&self.buffer[..head_end]).into_owned();
        let mut lines = head.lines();
        let first_line = lines.next().unwrap_or("").to_owned();
        let headers: Vec<(String, String)> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect();
        let chunked = header(&headers, "transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
        let body_start = head_end + gap;
        let (body, end) = if chunked {
            match self.read_chunks(body_start)? {
                Some(result) => result,
                None => return Ok(None),
            }
        } else {
            let length = match header(&headers, "content-length") {
                Some(value) => value.parse::<usize>().context("invalid content length")?,
                None => 0,
            };
            if length > self.max_length {
                bail!("HTTP body of {length} bytes is too long");
            }
            if self.buffer.len() < body_start + length {
                return Ok(None);
            }
            (self.buffer[body_start..body_start + length].to_vec(), body_start + length)
        };
        self.buffer.drain(..end);
        self.continue_sent = false;
        let mut parts = first_line.split_whitespace();
        let (a, b) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        let body = ByteBuf::from(body);
        Ok(Some(if self.responses {
            HttpMessage::Response(HttpResponse { status: b.parse().context("invalid HTTP status")?, headers, body })
        } else {
            if !parts.next().is_some_and(|version| version.starts_with("HTTP/")) {
                bail!("not an HTTP request");
            }
            HttpMessage::Request(HttpRequest { method: a.to_owned(), uri: b.to_owned(), headers, body })
        }))
    }

    fn read_chunks(&self, mut at: usize) -> Result<Option<(Vec<u8>, usize)>> {
        let mut body = Vec::new();
        loop {
            let Some(line_end) = find(&self.buffer[at..], b"\r\n") else { return Ok(None) };
            let line = String::from_utf8_lossy(&self.buffer[at..at + line_end]);
            let size = line.split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(size, 16).context("invalid chunk size")?;
            at += line_end + 2;
            if size == 0 {
                // Trailers end with an empty line.
                loop {
                    let Some(line_end) = find(&self.buffer[at..], b"\r\n") else { return Ok(None) };
                    at += line_end + 2;
                    if line_end == 0 {
                        return Ok(Some((body, at)));
                    }
                }
            }
            if body.len() + size > self.max_length {
                bail!("HTTP body is too long");
            }
            if self.buffer.len() < at + size + 2 {
                return Ok(None);
            }
            body.extend_from_slice(&self.buffer[at..at + size]);
            at += size + 2;
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(decoder: &mut HttpDecoder) -> Option<HttpRequest> {
        match decoder.next().unwrap() {
            Some(HttpMessage::Request(request)) => Some(request),
            _ => None,
        }
    }

    #[test]
    fn reads_requests_in_pieces() {
        let mut decoder = HttpDecoder::requests(1024);
        decoder.push(b"POST /?id=1&lat=2 HTTP/1.1\r\nContent-Length: 5\r\n\r\nhel");
        assert!(read(&mut decoder).is_none());
        decoder.push(b"loGET /a%20b HTTP/1.1\r\n\r\n");
        let request = read(&mut decoder).unwrap();
        assert_eq!(request.body.to_ascii(), "hello");
        assert_eq!(first(&request.query(), "lat"), Some("2"));
        assert_eq!(read(&mut decoder).unwrap().path(), "/a b");
        assert!(read(&mut decoder).is_none());
    }

    #[test]
    fn reads_chunks_and_rejects_long_bodies() {
        let mut decoder = HttpDecoder::requests(8);
        decoder.push(b"POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n");
        assert_eq!(read(&mut decoder).unwrap().body.to_ascii(), "abcde");
        decoder.push(b"POST / HTTP/1.1\r\nContent-Length: 9\r\n\r\n");
        assert!(decoder.next().is_err());
    }
}
