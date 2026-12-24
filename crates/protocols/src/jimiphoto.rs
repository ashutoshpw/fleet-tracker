// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2026 Anton Tananaev (anton@traccar.org),
// Apache License 2.0. Modified: rewritten in Rust.

use fleet_core::http;
use fleet_core::prelude::*;

pub fn protocol() -> Protocol {
    Protocol::new("jimiphoto").tcp(|pipeline, config| {
        let media_length = config.get_i32(&keys::MEDIA_BUFFER_SIZE).max(0) as usize;
        pipeline.http(MAX_HTTP_LENGTH + media_length).decoder(JimiPhotoDecoder);
    })
}

const MEDIA_EXTENSIONS: [&str; 13] =
    ["jpg", "jpeg", "png", "gif", "mp4", "ts", "avi", "h264", "h265", "aac", "mp3", "amr", "txt"];

struct JimiPhotoDecoder;

impl ProtocolDecoder for JimiPhotoDecoder {
    fn decode(&mut self, ctx: &mut Context, message: Message) -> Decoded {
        let request = message.into_request()?;

        let fields = read_fields(&request)?;
        let find = |name: &str| fields.iter().find(|field| field.name.eq_ignore_ascii_case(name));
        let (callback_body, file) = (find("callbackBody"), find("file"));
        if callback_body.is_some_and(|field| field.filename.is_some()) {
            bail!("callbackBody is a file");
        }
        if file.is_some_and(|field| field.filename.is_none()) {
            bail!("file is not a file");
        }

        let (Some(callback_body), Some(file)) = (callback_body, file) else {
            send_json_response(ctx, 400, Some("missing field"), None);
            return Ok(None);
        };

        let body = json::parse(&String::from_utf8_lossy(&callback_body.content))?;
        let imei = body.string("imei")?;

        let Some(session) = ctx.device_session(&[imei])? else {
            send_json_response(ctx, 404, Some("unknown device"), None);
            return Ok(None);
        };

        let filename = file.filename.as_deref().unwrap_or_default();
        let extension = filename.rsplit('.').next().unwrap_or_default().to_lowercase();
        if !MEDIA_EXTENSIONS.contains(&extension.as_str()) {
            send_json_response(ctx, 400, None, None);
            return Ok(None);
        }

        let saved_name = ctx.write_media(&session.unique_id, &file.content, &extension)?;

        let mut position = ctx.new_position(&session);

        if body.has("alarmTime") {
            position.set_time(Date::from_seconds(body.i64("alarmTime")?));
        }

        let text = |key: &str| body.get(key).and_then(Json::as_str);
        let coordinate = |key| text(key).filter(|value| !value.is_empty());
        if let (Some(latitude), Some(longitude)) = (coordinate("lat"), coordinate("lng")) {
            position.set_valid(true);
            position.set_latitude(java::parse_double(latitude)?)?;
            position.set_longitude(java::parse_double(longitude)?)?;
        } else {
            let time = position.device_time;
            ctx.last_location(&mut position, time);
        }

        let video = text("mimeType").is_some_and(|value| value.starts_with("video/"));
        position.set(if video { Position::KEY_VIDEO } else { Position::KEY_IMAGE }, saved_name.as_deref());

        for key in ["businessType", "eventType", "instructionId"] {
            position.set(key, text(key));
        }

        send_json_response(ctx, 200, Some("the high success"), saved_name.as_deref());
        Ok(Some(vec![position]))
    }
}

fn send_json_response(ctx: &mut Context, status: u16, message: Option<&str>, data: Option<&str>) {
    let mut body = serde_json::Map::new();
    body.insert("code".to_owned(), status.into());
    if let Some(message) = message {
        body.insert("message".to_owned(), message.into());
    }
    if let Some(data) = data {
        body.insert("data".to_owned(), data.into());
    }
    let body = ByteBuf::from(Json::from(body).to_string().into_bytes());
    ctx.write(HttpResponse::new(status, body).with_header("content-type", "application/json"));
}

/// One field of a form. Uploaded files have a file name.
#[derive(Debug, PartialEq)]
struct FormField {
    name: String,
    filename: Option<String>,
    content: Vec<u8>,
}

/// Reads a form as Netty's `HttpPostRequestDecoder` does: multipart, or URL-encoded in all other cases.
fn read_fields(request: &HttpRequest) -> Result<Vec<FormField>> {
    if let Some(boundary) = request.header("content-type").and_then(multipart_boundary) {
        return read_multipart(request.body.as_slice(), &boundary);
    }
    let form = request.form();
    let fields = form.into_iter().flat_map(|(name, values)| {
        let field = move |value: String| FormField { name: name.clone(), filename: None, content: value.into_bytes() };
        values.into_iter().map(field)
    });
    Ok(fields.collect())
}

fn multipart_boundary(content_type: &str) -> Option<String> {
    let mut parts = header_parts(content_type).into_iter();
    if !parts.next()?.eq_ignore_ascii_case("multipart/form-data") {
        return None;
    }
    parameter(parts, "boundary")
}

/// Splits a header at semicolons outside quotes.
fn header_parts(header: &str) -> Vec<&str> {
    let mut quoted = false;
    let is_separator = |c: char| {
        quoted ^= c == '"';
        c == ';' && !quoted
    };
    header.split(is_separator).map(str::trim).collect()
}

fn parameter<'a>(parts: impl IntoIterator<Item = &'a str>, name: &str) -> Option<String> {
    parts.into_iter().find_map(|part| {
        let (key, value) = part.split_once('=')?;
        key.trim().eq_ignore_ascii_case(name).then(|| value.trim().trim_matches('"').to_owned())
    })
}

fn find(bytes: &[u8], needle: &[u8]) -> Option<usize> {
    bytes.windows(needle.len()).position(|window| window == needle)
}

/// Fields up to the last complete one.
fn read_multipart(body: &[u8], boundary: &str) -> Result<Vec<FormField>> {
    let mut fields = Vec::new();
    let mut rest = body.trim_ascii_start();
    if rest.is_empty() {
        return Ok(fields);
    }
    rest = rest.strip_prefix(format!("--{boundary}").as_bytes()).context("form does not start with its boundary")?;

    let delimiter = format!("\r\n--{boundary}");
    while !rest.starts_with(b"--") {
        let Some(head_end) = find(rest, b"\r\n\r\n") else { break };
        let head = String::from_utf8_lossy(&rest[..head_end]).into_owned();
        // The delimiter includes the line break before it, which an empty field shares with its headers.
        let content = &rest[head_end + 2..];
        let Some(length) = find(content, delimiter.as_bytes()) else { break };
        fields.push(read_field(&head, content.get(2..length).unwrap_or_default())?);
        rest = &content[length + delimiter.len()..];
    }
    Ok(fields)
}

fn read_field(head: &str, content: &[u8]) -> Result<FormField> {
    let disposition = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(key, _)| key.trim().eq_ignore_ascii_case("content-disposition"))
        .context("form field without a disposition")?;
    let parts = header_parts(disposition.1);
    let encoded = parameter(parts.iter().copied(), "filename*")
        .and_then(|value| value.rsplit('\'').next().map(|name| http::percent_decode(name, false)));
    Ok(FormField {
        name: parameter(parts.iter().copied(), "name").context("form field without a name")?,
        filename: encoded.or_else(|| parameter(parts, "filename")),
        content: content.to_vec(),
    })
}

fleet_core::protocol_test!("jimiphoto", |pipeline, class, _args| match class {
    "JimiPhotoProtocolDecoder" => {
        pipeline.decoder(JimiPhotoDecoder);
    }
    other => panic!("{other}"),
});

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, filename: Option<&str>, content: &[u8]) -> FormField {
        FormField { name: name.to_owned(), filename: filename.map(str::to_owned), content: content.to_vec() }
    }

    #[test]
    fn reads_forms() {
        let mut request = HttpRequest::new("POST", "/");
        request
            .headers
            .push(("Content-Type".to_owned(), "multipart/form-data; charset=UTF-8; boundary=\"x;y\"".into()));
        request.body = ByteBuf::from(
            &b"--x;y\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n\r\n\
            --x;y\r\ncontent-disposition: form-data; name=\"file\"; filename=\"b;1.JPG\"\r\nContent-Type: image/jpeg\r\n\r\n\
            1\r\n--2\r\n--x;y\r\nContent-Disposition: form-data; name=\"cut\"\r\n\r\nvalue"[..],
        );
        assert_eq!(
            read_fields(&request).unwrap(),
            [field("a", None, b""), field("file", Some("b;1.JPG"), b"1\r\n--2")]
        );

        request.headers.clear();
        request.body = ByteBuf::from("a=1&b=x+y");
        assert_eq!(read_fields(&request).unwrap(), [field("a", None, b"1"), field("b", None, b"x y")]);
    }
}
