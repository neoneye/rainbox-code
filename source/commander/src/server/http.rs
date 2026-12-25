//! The only module that names tiny_http: takes requests from it and writes every answer itself,
//! straight to the socket, so a line goes out the moment it is written.

use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;

use crate::protocol::{write_line, FailureKind, Line};
use crate::server::address::{names_of, parse_host_header, path_of, query_pairs, query_value_of};
use crate::server::http_date::{http_date, seconds_now};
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

/// The header that has the client close the connection after the answer. tiny_http gives each
/// connection a thread for as long as it is open, and when several are opened at the same moment
/// it can leave one without a thread until another closes. A browser keeps up to six open after
/// their answers, and a script of the page then waits half a minute or more. A connection that
/// closes gives its thread to the one that waits.
const CLOSE_AFTER_ANSWER: &str = "Connection: close\r\n";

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

    /// How many bytes the body has, when the request says so with `Content-Length`.
    pub fn body_length(&self) -> Option<u64> {
        self.inner.body_length().map(|length| length as u64)
    }

    /// Reads the next bytes of the body into `piece`, and gives how many came; 0 at its end.
    pub fn read_body_piece(&mut self, piece: &mut [u8]) -> std::io::Result<usize> {
        self.inner.as_reader().read(piece)
    }

    /// Sends the status line and headers at once, and gives the body to write. Every answer asks
    /// for the connection to be closed after it (`CLOSE_AFTER_ANSWER`). An answer in
    /// lines that HTTP/1.0 with keep-alive cannot frame is answered with a 505 `Error` line
    /// instead, and the body given drops what is written to it.
    pub fn answer(self, head: AnswerHead) -> std::io::Result<AnswerBody> {
        let is_http_1_0 = *self.inner.http_version() == tiny_http::HTTPVersion(1, 0);
        let is_head = self.method() == Method::Head;
        let connection = self.header("connection");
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
                    write_lines_refused(&mut writer, is_head)?;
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
        text.push_str(CLOSE_AFTER_ANSWER);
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

/// Whether tiny_http closes the connection itself after this answer, decided as it decides it: the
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
fn write_lines_refused(writer: &mut dyn Write, is_head: bool) -> std::io::Result<()> {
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
    text.push_str(CLOSE_AFTER_ANSWER);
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
    // Writing to memory fails only when the line cannot be made into JSON, and then nothing
    // has been written, so the body is empty.
    let _ = write_line(&mut bytes, line);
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
