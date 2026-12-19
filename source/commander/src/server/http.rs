//! The only module that names tiny_http: takes requests from it and writes every answer itself,
//! straight to the socket, so a line goes out the moment it is written.

use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::protocol::{write_line, FailureKind, Line};
use crate::server::options::ListenOn;

/// The method of a request, as far as the routes care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// GET
    Get,
    /// HEAD: answered as GET, without the body.
    Head,
    /// POST
    Post,
    /// Any other method.
    Other,
}

/// A request as tiny_http read it, with the body not read yet.
pub struct IncomingRequest {
    inner: tiny_http::Request,
}

/// How the body of an answer is framed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyLength {
    /// `Content-Length` bytes.
    Known(u64),
    /// Lines, one chunk each (`Transfer-Encoding: chunked`); to the end of the connection for
    /// HTTP/1.0.
    InLines,
    /// No body.
    Nothing,
}

/// The status line and headers of an answer; `Date` and the length headers are added.
pub struct AnswerHead {
    /// The status code.
    pub status: u16,
    /// The headers, in the order they are sent.
    pub headers: Vec<(&'static str, String)>,
    /// How the body is framed.
    pub length: BodyLength,
}

/// How an answer's body goes onto the connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Framing {
    /// Bytes as written.
    Plain,
    /// Each line one chunk.
    Chunked,
    /// Nothing goes out: the answer to a HEAD request.
    Dropped,
}

/// The body of an answer whose head has been sent.
pub struct AnswerBody {
    writer: Box<dyn Write + Send + 'static>,
    framing: Framing,
}

/// The server's listening socket.
pub struct Listener {
    server: tiny_http::Server,
}

impl IncomingRequest {
    /// The method.
    pub fn method(&self) -> Method {
        match self.inner.method() {
            tiny_http::Method::Get => Method::Get,
            tiny_http::Method::Head => Method::Head,
            tiny_http::Method::Post => Method::Post,
            _ => Method::Other,
        }
    }

    /// The path as sent, still percent-encoded, without the query.
    pub fn path(&self) -> &str {
        path_of(self.inner.url())
    }

    /// The path's names: split on '/' after the first, each percent-decoded; `None` when one
    /// is not UTF-8.
    pub fn path_names(&self) -> Option<Vec<String>> {
        names_of(self.path())
    }

    /// The first value of the query parameter `name`, percent-decoded, with '+' as a space.
    pub fn query_value(&self, name: &str) -> Option<String> {
        query_value_of(self.inner.url(), name)
    }

    /// Whether the query has a parameter `name`, with a value or without.
    pub fn has_query_name(&self, name: &str) -> bool {
        query_pairs(self.inner.url()).any(|(key, _)| key.as_deref() == Some(name))
    }

    /// The value of the header `name`, which may be given in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.inner
            .headers()
            .iter()
            .find(|header| header.field.as_str().as_str().eq_ignore_ascii_case(name))
            .map(|header| header.value.as_str())
    }

    /// The name in the `Host` header: without its port, in lower case, without a dot at the end;
    /// `None` when the header is missing or not well formed.
    pub fn host_name(&self) -> Option<String> {
        parse_host_header(self.header("host")?).map(|host| host.name)
    }

    /// The name and, when one was sent, `:PORT` of the `Host` header, rebuilt from its parsed
    /// parts; `None` when the header is missing or not well formed.
    pub fn host_with_port(&self) -> Option<String> {
        let host = parse_host_header(self.header("host")?)?;
        Some(match host.port {
            Some(port) => format!("{}:{port}", host.name),
            None => host.name,
        })
    }

    /// The port of the `Host` header; `None` when none was sent, or when the header is missing
    /// or not well formed.
    pub fn host_port(&self) -> Option<u16> {
        parse_host_header(self.header("host")?)?.port
    }

    /// Whether the request came from this machine's loopback; `None` on a Unix socket.
    pub fn peer_is_loopback(&self) -> Option<bool> {
        self.inner
            .remote_addr()
            .map(|address| address.ip().to_canonical().is_loopback())
    }

    /// Reads the body, refusing one longer than `at_most` bytes.
    pub fn read_body(&mut self, at_most: usize) -> std::io::Result<Vec<u8>> {
        let mut body = Vec::new();
        self.inner
            .as_reader()
            .take(at_most as u64 + 1)
            .read_to_end(&mut body)?;
        if body.len() > at_most {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("the body is longer than {at_most} bytes"),
            ));
        }
        Ok(body)
    }

    /// Sends the status line and headers at once, and gives the body to write. An answer in
    /// lines that HTTP/1.0 with keep-alive cannot frame is answered with a 505 `Error` line
    /// instead, and the body given drops what is written to it.
    pub fn answer(self, head: AnswerHead) -> std::io::Result<AnswerBody> {
        let is_http_1_0 = *self.inner.http_version() == tiny_http::HTTPVersion(1, 0);
        let is_head = self.method() == Method::Head;
        let connection = self.header("connection");
        let closes = connection_closes(is_http_1_0, connection);
        let lines = lines_framing(is_http_1_0, connection);
        let mut writer = self.inner.into_writer();
        let mut text = status_and_date(head.status);
        for (name, value) in &head.headers {
            let value = value.replace(['\r', '\n'], " ");
            text.push_str(&format!("{name}: {value}\r\n"));
        }
        let framing = match head.length {
            BodyLength::Known(length) => {
                text.push_str(&format!("Content-Length: {length}\r\n"));
                Framing::Plain
            }
            BodyLength::InLines => match lines {
                LinesFraming::Chunked => {
                    text.push_str("Transfer-Encoding: chunked\r\n");
                    Framing::Chunked
                }
                LinesFraming::Plain => Framing::Plain,
                LinesFraming::Refused => {
                    write_lines_refused(&mut writer, closes, is_head)?;
                    return Ok(AnswerBody {
                        writer,
                        framing: Framing::Dropped,
                    });
                }
            },
            BodyLength::Nothing => {
                if head.status != 304 && head.status != 204 {
                    text.push_str("Content-Length: 0\r\n");
                }
                Framing::Dropped
            }
        };
        if closes {
            text.push_str("Connection: close\r\n");
        }
        text.push_str("\r\n");
        writer.write_all(text.as_bytes())?;
        writer.flush()?;
        let framing = if is_head { Framing::Dropped } else { framing };
        Ok(AnswerBody { writer, framing })
    }
}

/// How an answer in lines goes onto a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinesFraming {
    /// One chunk each: HTTP/1.1.
    Chunked,
    /// As written, ended by the close: HTTP/1.0 on a connection that closes after the answer.
    Plain,
    /// Not at all: HTTP/1.0 with keep-alive has no way to mark the end.
    Refused,
}

/// Whether tiny_http closes the connection after this answer, decided as it decides it: the
/// `Connection` header holds `close` or `upgrade`, or the request is HTTP/1.0 and the header is
/// missing or does not hold `keep-alive`.
fn connection_closes(is_http_1_0: bool, connection: Option<&str>) -> bool {
    match connection.map(str::to_ascii_lowercase) {
        Some(value) if value.contains("close") || value.contains("upgrade") => true,
        Some(value) => is_http_1_0 && !value.contains("keep-alive"),
        None => is_http_1_0,
    }
}

/// How an answer in lines is framed for a request of this version and `Connection` header.
fn lines_framing(is_http_1_0: bool, connection: Option<&str>) -> LinesFraming {
    if !is_http_1_0 {
        LinesFraming::Chunked
    } else if connection_closes(is_http_1_0, connection) {
        LinesFraming::Plain
    } else {
        LinesFraming::Refused
    }
}

/// The status line and the `Date` header.
fn status_and_date(status: u16) -> String {
    let reason = tiny_http::StatusCode(status).default_reason_phrase();
    format!(
        "HTTP/1.1 {status} {reason}\r\nDate: {}\r\n",
        http_date(seconds_now())
    )
}

/// Writes a whole 505 answer with one `Error` line, for an answer in lines that the connection
/// cannot frame.
fn write_lines_refused(writer: &mut dyn Write, closes: bool, is_head: bool) -> std::io::Result<()> {
    let mut body = Vec::new();
    write_line(
        &mut body,
        &Line::error(
            FailureKind::Other,
            "an answer in lines needs HTTP/1.1, or HTTP/1.0 without keep-alive",
        ),
    )?;
    let mut text = status_and_date(505);
    text.push_str("Content-Type: application/x-ndjson\r\n");
    text.push_str(&format!("Content-Length: {}\r\n", body.len()));
    if closes {
        text.push_str("Connection: close\r\n");
    }
    text.push_str("\r\n");
    let mut bytes = text.into_bytes();
    if !is_head {
        bytes.extend_from_slice(&body);
    }
    writer.write_all(&bytes)?;
    writer.flush()
}

impl AnswerBody {
    /// Whether nothing written goes out: the answer to a HEAD request, or one that was answered
    /// with a refusal instead.
    pub fn discards(&self) -> bool {
        self.framing == Framing::Dropped
    }

    /// Writes one line, which ends in '\n', as one chunk, and flushes it.
    pub fn write_line(&mut self, line: &[u8]) -> std::io::Result<()> {
        match self.framing {
            Framing::Dropped => Ok(()),
            Framing::Plain => {
                self.writer.write_all(line)?;
                self.writer.flush()
            }
            Framing::Chunked => {
                if line.is_empty() {
                    return Ok(());
                }
                let mut chunk = format!("{:x}\r\n", line.len()).into_bytes();
                chunk.extend_from_slice(line);
                chunk.extend_from_slice(b"\r\n");
                self.writer.write_all(&chunk)?;
                self.writer.flush()
            }
        }
    }

    /// Writes bytes of a body of known length, and flushes them.
    pub fn write_bytes(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        match self.framing {
            Framing::Dropped => Ok(()),
            Framing::Chunked => self.write_line(bytes),
            Framing::Plain => {
                self.writer.write_all(bytes)?;
                self.writer.flush()
            }
        }
    }

    /// Ends the body: the last chunk for lines, then a flush.
    pub fn finish(mut self) -> std::io::Result<()> {
        if self.framing == Framing::Chunked {
            self.writer.write_all(b"0\r\n\r\n")?;
        }
        self.writer.flush()
    }
}

impl Listener {
    /// Starts listening. A socket file that nobody listens on any more is replaced; one in use
    /// is refused. The socket's file is set to mode 0600 at once.
    pub fn bind(listen_on: &ListenOn) -> Result<Listener, String> {
        let server = match listen_on {
            ListenOn::Loopback(address) => {
                let listener = std::net::TcpListener::bind(address)
                    .map_err(|error| format!("cannot listen on {address}: {error}"))?;
                tiny_http::Server::from_listener(listener, None)
            }
            ListenOn::Socket(path) => {
                remove_socket_left_behind(path)?;
                let shown = path.display();
                let listener = UnixListener::bind(path)
                    .map_err(|error| format!("cannot listen on {shown}: {error}"))?;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                    .map_err(|error| format!("cannot set the mode of {shown}: {error}"))?;
                tiny_http::Server::from_listener(listener, None)
            }
        };
        let server = server.map_err(|error| {
            let shown = match listen_on {
                ListenOn::Loopback(address) => address.to_string(),
                ListenOn::Socket(path) => path.display().to_string(),
            };
            format!("cannot listen on {shown}: {error}")
        })?;
        Ok(Listener { server })
    }

    /// Where the server listens, for people: `http://ADDRESS/`, or the socket's path.
    pub fn address(&self) -> String {
        match self.server.server_addr() {
            tiny_http::ListenAddr::IP(address) => format!("http://{address}/"),
            tiny_http::ListenAddr::Unix(address) => match address.as_pathname() {
                Some(path) => path.display().to_string(),
                None => "an unnamed socket".to_string(),
            },
        }
    }

    /// Waits for the next request.
    pub fn next_request(&self) -> std::io::Result<IncomingRequest> {
        self.server.recv().map(|inner| IncomingRequest { inner })
    }
}

/// Removes a socket file at `path` that nobody listens on; refuses one that is in use, and
/// anything there that is not a socket.
fn remove_socket_left_behind(path: &Path) -> Result<(), String> {
    let shown = path.display();
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if !metadata.file_type().is_socket() {
        return Err(format!("cannot listen on {shown}: it is not a socket"));
    }
    match UnixStream::connect(path) {
        Ok(_) => Err(format!("{shown} is already in use")),
        Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
            std::fs::remove_file(path).map_err(|error| format!("cannot remove {shown}: {error}"))
        }
        Err(error) => Err(format!("cannot listen on {shown}: {error}")),
    }
}

/// Answers with `text` as the whole body. A client that has gone is not an error.
pub fn answer_with_text(request: IncomingRequest, status: u16, content_type: &str, text: &str) {
    answer_with_text_and_headers(request, status, content_type, text, Vec::new());
}

/// Answers with `text` as the whole body, and `extra_headers` after the content type.
pub fn answer_with_text_and_headers(
    request: IncomingRequest,
    status: u16,
    content_type: &str,
    text: &str,
    extra_headers: Vec<(&'static str, String)>,
) {
    let mut headers = vec![("Content-Type", content_type.to_string())];
    headers.extend(extra_headers);
    answer_whole(request, status, headers, text.as_bytes());
}

/// Answers with one `Error` line, as `application/x-ndjson`.
pub fn answer_with_error(request: IncomingRequest, status: u16, kind: FailureKind, message: &str) {
    answer_with_error_and_headers(request, status, kind, message, Vec::new());
}

/// Answers with one `Error` line, as `application/x-ndjson`, and `extra_headers` after the
/// content type.
pub fn answer_with_error_and_headers(
    request: IncomingRequest,
    status: u16,
    kind: FailureKind,
    message: &str,
    extra_headers: Vec<(&'static str, String)>,
) {
    answer_with_line_and_headers(request, status, &Line::error(kind, message), extra_headers);
}

/// Answers with `line` alone as the body, as `application/x-ndjson`, and `extra_headers` after
/// the content type.
pub fn answer_with_line_and_headers(
    request: IncomingRequest,
    status: u16,
    line: &Line,
    extra_headers: Vec<(&'static str, String)>,
) {
    let mut bytes = Vec::new();
    if write_line(&mut bytes, line).is_err() {
        bytes = b"{\"type\":\"error\",\"kind\":\"other\",\"error\":\"\"}\n".to_vec();
    }
    let mut headers = vec![("Content-Type", "application/x-ndjson".to_string())];
    headers.extend(extra_headers);
    answer_whole(request, status, headers, &bytes);
}

/// Answers the head with `headers` and a `Content-Length`, writes `bytes`, and finishes. A
/// client that has gone is not an error.
fn answer_whole(
    request: IncomingRequest,
    status: u16,
    headers: Vec<(&'static str, String)>,
    bytes: &[u8],
) {
    let head = AnswerHead {
        status,
        headers,
        length: BodyLength::Known(bytes.len() as u64),
    };
    if let Ok(mut body) = request.answer(head) {
        let _ = body.write_bytes(bytes);
        let _ = body.finish();
    }
}

/// The part of a request target before its query.
fn path_of(target: &str) -> &str {
    target.split_once('?').map_or(target, |(path, _)| path)
}

/// A path's names after the first '/', each percent-decoded; `None` when one is not UTF-8.
fn names_of(path: &str) -> Option<Vec<String>> {
    let path = path.strip_prefix('/').unwrap_or(path);
    path.split('/')
        .map(|name| String::from_utf8(percent_decode(name)).ok())
        .collect()
}

/// The query's pairs, each part decoded (`None` when not UTF-8); a pair without '=' has an
/// empty value.
fn query_pairs(target: &str) -> impl Iterator<Item = (Option<String>, Option<String>)> + '_ {
    let query = target.split_once('?').map_or("", |(_, query)| query);
    query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            (decode_query_part(key), decode_query_part(value))
        })
}

/// The first value of `name` in the request target's query.
fn query_value_of(target: &str, name: &str) -> Option<String> {
    query_pairs(target)
        .find(|(key, _)| key.as_deref() == Some(name))
        .and_then(|(_, value)| value)
}

/// One part of a query, with '+' as a space and percent-decoded; `None` when not UTF-8.
fn decode_query_part(part: &str) -> Option<String> {
    String::from_utf8(percent_decode(&part.replace('+', " "))).ok()
}

/// The bytes of `text` with each `%XX` turned into its byte; a '%' without two hex digits stays.
fn percent_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let high = bytes.get(index + 1).and_then(|&byte| hex_value(byte));
            let low = bytes.get(index + 2).and_then(|&byte| hex_value(byte));
            if let (Some(high), Some(low)) = (high, low) {
                decoded.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        decoded.push(bytes[index]);
        index += 1;
    }
    decoded
}

/// `text` with every byte but ASCII letters, digits and `-._~` written as `%XX`, so it stands
/// in an address as one name.
pub fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

/// Whether `name` is exactly what a `Host` header without a port is taken apart into: a name
/// in lower case of `a-z 0-9 . -` without a dot at the end, or an IPv6 literal in brackets.
pub fn is_host_name(name: &str) -> bool {
    parse_host_header(name).is_some_and(|host| host.port.is_none() && host.name == name)
}

/// The value of one hex digit.
fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// A well-formed `Host` header, taken apart.
#[derive(Debug, PartialEq, Eq)]
struct HostHeader {
    /// The name in lower case, without a dot at the end; an IPv6 literal keeps its brackets.
    name: String,
    /// The port, when one was sent.
    port: Option<u16>,
}

/// Takes a `Host` header value apart. It is well formed only when all of it (trimmed, lower-cased)
/// is `NAME` or `NAME:PORT`: NAME is `a-z 0-9 . -` (one dot at the end is dropped) or an IPv6
/// literal in brackets, PORT is 1 to 5 digits. Anything else is `None`.
fn parse_host_header(value: &str) -> Option<HostHeader> {
    let value = value.trim().to_ascii_lowercase();
    let (name, port) = if value.starts_with('[') {
        let end = value.find(']')?;
        let inside = &value[1..end];
        if inside.is_empty()
            || !inside
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.')
        {
            return None;
        }
        let after = &value[end + 1..];
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?),
        };
        (value[..=end].to_string(), port)
    } else {
        let (name, port) = match value.split_once(':') {
            Some((name, port)) => (name, Some(port)),
            None => (value.as_str(), None),
        };
        let name = name.strip_suffix('.').unwrap_or(name);
        if name.is_empty()
            || !name.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b".-".contains(&byte)
            })
        {
            return None;
        }
        (name.to_string(), port)
    };
    let port = match port {
        None => None,
        Some(digits) => {
            if digits.is_empty()
                || digits.len() > 5
                || !digits.bytes().all(|byte| byte.is_ascii_digit())
            {
                return None;
            }
            Some(digits.parse::<u16>().ok()?)
        }
    };
    Some(HostHeader { name, port })
}

/// Seconds since 1970 by the system's clock.
fn seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// `seconds` since 1970 as an HTTP date, such as `Fri, 31 Dec 1999 23:59:59 GMT`.
fn http_date(seconds: u64) -> String {
    const WEEKDAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = seconds / 86_400;
    let in_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{}, {day:02} {} {year} {:02}:{:02}:{:02} GMT",
        WEEKDAYS[(days % 7) as usize],
        MONTHS[(month - 1) as usize],
        in_day / 3600,
        in_day % 3600 / 60,
        in_day % 60
    )
}

/// The year, month (1 to 12) and day (1 to 31) of a count of days since 1970-01-01, by the
/// proleptic Gregorian calendar (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_names_are_decoded_one_by_one() {
        assert_eq!(
            names_of("/files/a%20b/c%2Fd"),
            Some(vec![
                "files".to_string(),
                "a b".to_string(),
                "c/d".to_string()
            ])
        );
        assert_eq!(names_of("/"), Some(vec![String::new()]));
    }

    #[test]
    fn a_path_that_is_not_utf8_has_no_names() {
        assert_eq!(names_of("/files/%FF"), None);
    }

    #[test]
    fn query_values_are_decoded() {
        assert_eq!(
            query_value_of("/api/list?path=%2Fa+b%2B%25", "path"),
            Some("/a b+%".to_string())
        );
        assert_eq!(query_value_of("/api/list?path=%FF", "path"), None);
        assert_eq!(query_value_of("/api/list", "path"), None);
        assert_eq!(query_value_of("/?page&path=x", "page"), Some(String::new()));
    }

    #[test]
    fn the_path_is_without_its_query() {
        assert_eq!(path_of("/api/list?path=%2F"), "/api/list");
        assert_eq!(path_of("/a%20b"), "/a%20b");
    }

    #[test]
    fn a_name_is_percent_encoded_whole() {
        assert_eq!(percent_encode("my page.html"), "my%20page.html");
        assert_eq!(percent_encode("a/b?c#d%é"), "a%2Fb%3Fc%23d%25%C3%A9");
        assert_eq!(percent_encode("A-z_0.9~"), "A-z_0.9~");
        let odd = "a b/c%d#é";
        assert_eq!(percent_decode(&percent_encode(odd)), odd.as_bytes());
    }

    #[test]
    fn host_names_are_what_the_parser_gives() {
        for name in ["localhost", "files.example", "127.0.0.1", "[::1]", "a-1.b"] {
            assert!(is_host_name(name), "{name}");
        }
        for name in [
            "Files.example",
            "files.example.",
            "a:80",
            "[::1]:80",
            "a b",
            "",
        ] {
            assert!(!is_host_name(name), "{name}");
        }
    }

    #[test]
    fn a_lone_percent_stays() {
        assert_eq!(percent_decode("100%"), b"100%");
        assert_eq!(percent_decode("%zz%4"), b"%zz%4");
    }

    /// The name and port of a well-formed `Host` value.
    fn host_of(value: &str) -> Option<(String, Option<u16>)> {
        parse_host_header(value).map(|host| (host.name, host.port))
    }

    #[test]
    fn host_names_lose_port_case_and_dot() {
        assert_eq!(host_of("localhost"), Some(("localhost".into(), None)));
        assert_eq!(
            host_of("LOCALHOST:8080"),
            Some(("localhost".into(), Some(8080)))
        );
        assert_eq!(host_of("localhost."), Some(("localhost".into(), None)));
        assert_eq!(host_of("[::1]:7878"), Some(("[::1]".into(), Some(7878))));
        assert_eq!(
            host_of("127.0.0.1:80"),
            Some(("127.0.0.1".into(), Some(80)))
        );
        assert_eq!(host_of("a.localhost."), Some(("a.localhost".into(), None)));
    }

    #[test]
    fn host_values_that_are_more_than_a_name_and_port_are_refused() {
        for value in [
            "localhost:80; script-src 'unsafe-inline'",
            "localhost:80 evil.example",
            "localhost:",
            "localhost:abc",
            "localhost:123456",
            "local host",
            "[::1",
            "a/b",
            "user@localhost",
            "",
        ] {
            assert_eq!(host_of(value), None, "{value:?}");
        }
    }

    #[test]
    fn lines_are_framed_by_version_and_connection() {
        assert_eq!(lines_framing(false, None), LinesFraming::Chunked);
        assert_eq!(
            lines_framing(false, Some("keep-alive")),
            LinesFraming::Chunked
        );
        assert_eq!(lines_framing(true, None), LinesFraming::Plain);
        assert_eq!(lines_framing(true, Some("close")), LinesFraming::Plain);
        assert_eq!(
            lines_framing(true, Some("Keep-Alive")),
            LinesFraming::Refused
        );
    }

    #[test]
    fn the_connection_closes_as_tiny_http_closes_it() {
        assert!(!connection_closes(false, None));
        assert!(connection_closes(false, Some("Close")));
        assert!(connection_closes(false, Some("Upgrade")));
        assert!(!connection_closes(false, Some("keep-alive")));
        assert!(connection_closes(true, None));
        assert!(connection_closes(true, Some("something")));
        assert!(!connection_closes(true, Some("Keep-Alive")));
    }

    #[test]
    fn the_date_is_an_http_date() {
        assert_eq!(http_date(946_684_799), "Fri, 31 Dec 1999 23:59:59 GMT");
        assert_eq!(http_date(0), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(http_date(951_782_400), "Tue, 29 Feb 2000 00:00:00 GMT");
    }
}
