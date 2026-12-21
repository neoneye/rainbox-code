//! Answers that are a file's bytes: the worker's header line becomes the HTTP head, and the
//! bytes after it are relayed as they come, within the time limits.

use std::sync::Arc;

use crate::protocol::{ByteRange, FailureKind, Line, Operation, RequestedRange};
use crate::server::downloads::Followed;
use crate::server::http::{
    answer_with_error_and_headers, answer_with_text_and_headers, AnswerHead, BodyLength,
    IncomingRequest,
};
use crate::server::operation::{Operations, Waited};
use crate::server::options::Limits;

/// How an `Error` line of the worker is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorAnswers {
    /// 416 for a range the file does not have, 400 for every other kind; the line is the body.
    ByKind,
    /// 404 with the plain text `Not found.`, whatever the kind. The server's own failures
    /// (502, 503, 504) keep their status, with a plain sentence that names no path as the body.
    AllNotFound,
}

/// What an answer in bytes is given besides the operation whose bytes it sends.
pub struct BytesAnswer<'a> {
    /// The type of a 200 or 206; `None` is the type for the name of the file that is sent.
    pub content_type: Option<&'a str>,
    /// What goes on every answer, an error's too.
    pub headers: Vec<(&'static str, String)>,
    /// How an `Error` line of the worker is answered.
    pub errors: ErrorAnswers,
    /// The download that is told how far the answer is, when a page follows it.
    pub followed: Option<Arc<Followed>>,
}

/// How an answer in bytes went.
enum Went {
    /// Every byte was sent.
    Whole,
    /// Only the head was asked for, so no byte was to be sent.
    HeadOnly,
    /// No byte was sent, or not every one; the text says why.
    Broke(String),
}

/// What an `Error` line says, for the page that follows a download.
fn error_of(line: &Line) -> String {
    match line {
        Line::Error { error, .. } => error.clone(),
        _ => "it ended early".to_string(),
    }
}

/// The body of a 502, 503 or 504 under `ErrorAnswers::AllNotFound`: a running page learns from
/// it neither a path nor why.
const NOT_AVAILABLE: &str = "This page is not available right now.\n";

/// The type and the body of an answer with status 502, 503 or 504 for a failure of the server's
/// own, `line`: the line itself, or under `AllNotFound` a plain sentence without it.
fn unavailable_body(errors: ErrorAnswers, line: &Line) -> (&'static str, String) {
    match errors {
        ErrorAnswers::ByKind => {
            let text = serde_json::to_string(line).unwrap_or_default();
            ("application/x-ndjson", format!("{text}\n"))
        }
        ErrorAnswers::AllNotFound => ("text/plain; charset=utf-8", NOT_AVAILABLE.to_string()),
    }
}

/// Answers a failure of the server's own, with `status` 502, 503 or 504, as `errors` says.
fn answer_unavailable(
    request: IncomingRequest,
    status: u16,
    line: &Line,
    errors: ErrorAnswers,
    headers: Vec<(&'static str, String)>,
) {
    let (content_type, body) = unavailable_body(errors, line);
    answer_with_text_and_headers(request, status, content_type, &body, headers);
}

/// The one range of bytes that a `Range` header asks for; anything else (no header, another
/// unit, several ranges, text that is not a range, or an end before its start) is `None`, which
/// is the whole file.
pub fn requested_range(header: Option<&str>) -> Option<RequestedRange> {
    let spec = header?.trim().strip_prefix("bytes=")?;
    let (first, last) = spec.trim().split_once('-')?;
    // One end of the range. The outer `None` is text that is not a number, which makes the
    // header no range at all; `Some(None)` is an end left out, as the last one in `bytes=4-`;
    // `Some(Some(number))` is an end that was given.
    let number = |text: &str| -> Option<Option<u64>> {
        if text.is_empty() {
            Some(None)
        } else if text.bytes().all(|byte| byte.is_ascii_digit()) {
            text.parse().ok().map(Some)
        } else {
            None
        }
    };
    match (number(first.trim())?, number(last.trim())?) {
        (Some(first), Some(last)) if first <= last => Some(RequestedRange::FromTo { first, last }),
        (Some(first), None) => Some(RequestedRange::From { first }),
        (None, Some(count)) => Some(RequestedRange::Last { count }),
        _ => None,
    }
}

/// Starts the operation and answers with its bytes. `answer.headers` go on every answer, an
/// error's too; a 200 or 206 also gets the length, the range and the type, which is
/// `answer.content_type` when given, else the one for the header line's `file_name`. A worker
/// that has not said anything within `limits.header` is a 504; one that sends nothing for
/// `limits.bytes` is killed, and the answer ends where it is. A failed write kills the worker
/// too. The download in `answer.followed` is told how far the answer is, and how it ended.
pub fn answer_with_bytes(
    operations: &Arc<Operations>,
    operation: Operation,
    request: IncomingRequest,
    answer: BytesAnswer,
    limits: &Limits,
) {
    let followed = answer.followed.clone();
    let went = send_bytes(operations, operation, request, answer, limits);
    if let Some(followed) = followed {
        match went {
            Went::Whole => followed.is_whole(),
            Went::HeadOnly => followed.broke("only the head of the answer was asked for"),
            Went::Broke(error) => followed.broke(&error),
        }
    }
}

/// Does what `answer_with_bytes` says, and returns how it went.
fn send_bytes(
    operations: &Arc<Operations>,
    operation: Operation,
    request: IncomingRequest,
    answer: BytesAnswer,
    limits: &Limits,
) -> Went {
    let BytesAnswer {
        content_type,
        headers,
        errors,
        followed,
    } = answer;
    let mut worker = match operations.start(&operation) {
        Ok(worker) => worker,
        Err(line) => {
            answer_unavailable(request, 503, &line, errors, headers);
            return Went::Broke(error_of(&line));
        }
    };
    let first = match worker.read_line(limits.header) {
        Waited::Got(bytes) => bytes,
        Waited::Silent => {
            worker.abandon();
            let line = Line::error(FailureKind::Other, "the disk did not answer");
            answer_unavailable(request, 504, &line, errors, headers);
            return Went::Broke(error_of(&line));
        }
        Waited::Ended => {
            worker.abandon();
            let line = Line::error(
                FailureKind::WorkerEnded,
                "the worker ended without an answer",
            );
            answer_unavailable(request, 502, &line, errors, headers);
            return Went::Broke(error_of(&line));
        }
    };
    let (size, range, file_name) = match serde_json::from_slice::<Line>(&first) {
        Ok(Line::FileHeader {
            size,
            range,
            file_name,
        }) => (size, range, file_name),
        Ok(Line::Error { kind, error }) => {
            worker.finished();
            let went = Went::Broke(error.clone());
            answer_with_failure(request, kind, error, errors, headers);
            return went;
        }
        _ => {
            worker.abandon();
            let line = Line::not_of_the_protocol();
            answer_unavailable(request, 502, &line, errors, headers);
            return Went::Broke(error_of(&line));
        }
    };
    let (status, length) = match &range {
        Some(ByteRange { first, last }) => {
            match last
                .checked_sub(*first)
                .and_then(|span| span.checked_add(1))
                .filter(|_| *last < size)
            {
                Some(length) => (206, length),
                None => {
                    worker.abandon();
                    let line = Line::not_of_the_protocol();
                    answer_unavailable(request, 502, &line, errors, headers);
                    return Went::Broke(error_of(&line));
                }
            }
        }
        None => (200, size),
    };
    if let Some(followed) = &followed {
        followed.begins(range.as_ref().map_or(0, |range| range.first), size);
    }
    let mut head_headers = vec![
        (
            "Content-Type",
            content_type.map_or_else(
                || crate::content_type::content_type(&file_name).to_string(),
                str::to_string,
            ),
        ),
        ("Accept-Ranges", "bytes".to_string()),
    ];
    if let Some(ByteRange { first, last }) = &range {
        head_headers.push(("Content-Range", format!("bytes {first}-{last}/{size}")));
    }
    head_headers.extend(headers);
    let head = AnswerHead {
        status,
        headers: head_headers,
        length: BodyLength::Known(length),
    };
    let Ok(mut body) = request.answer(head) else {
        worker.abandon();
        return Went::Broke("the browser closed the request".to_string());
    };
    if body.discards() {
        let _ = body.finish();
        worker.abandon();
        return Went::HeadOnly;
    }
    let mut remaining = length;
    while remaining > 0 {
        match worker.read_bytes(limits.bytes) {
            Waited::Got(piece) => {
                let count = (piece.len() as u64).min(remaining) as usize;
                if body.write_bytes(&piece[..count]).is_err() {
                    worker.abandon();
                    return Went::Broke("the browser stopped taking it".to_string());
                }
                remaining -= count as u64;
                if let Some(followed) = &followed {
                    followed.sent(count as u64);
                }
            }
            Waited::Silent => {
                worker.abandon();
                return Went::Broke("the disk stopped answering".to_string());
            }
            Waited::Ended => {
                worker.abandon();
                return Went::Broke("the worker ended before the end of the file".to_string());
            }
        }
    }
    if body.finish().is_err() {
        worker.finished();
        return Went::Broke("the browser stopped taking it".to_string());
    }
    worker.finished();
    Went::Whole
}

/// Answers with the worker's `Error` as `errors` says.
fn answer_with_failure(
    request: IncomingRequest,
    kind: FailureKind,
    message: String,
    errors: ErrorAnswers,
    headers: Vec<(&'static str, String)>,
) {
    match errors {
        ErrorAnswers::AllNotFound => {
            answer_with_text_and_headers(
                request,
                404,
                "text/plain; charset=utf-8",
                "Not found.\n",
                headers,
            );
        }
        ErrorAnswers::ByKind => {
            let status = if kind == FailureKind::RangeNotSatisfiable {
                416
            } else {
                400
            };
            answer_with_error_and_headers(request, status, kind, &message, headers);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use RequestedRange::{From, FromTo, Last};

    #[test]
    fn a_running_page_is_not_told_the_path_of_a_stuck_read() {
        let line = Line::error(
            FailureKind::Stuck,
            "an earlier read of /Users/you/site has not let go yet",
        );
        let (content_type, body) = unavailable_body(ErrorAnswers::AllNotFound, &line);
        assert_eq!(content_type, "text/plain; charset=utf-8");
        assert_eq!(body, "This page is not available right now.\n");

        let (content_type, body) = unavailable_body(ErrorAnswers::ByKind, &line);
        assert_eq!(content_type, "application/x-ndjson");
        assert!(body.contains("/Users/you/site"), "{body}");
        assert!(body.ends_with('\n'));
    }

    #[test]
    fn range_headers() {
        assert_eq!(
            requested_range(Some("bytes=4-6")),
            Some(FromTo { first: 4, last: 6 })
        );
        assert_eq!(requested_range(Some("bytes=4-")), Some(From { first: 4 }));
        assert_eq!(requested_range(Some("bytes=-3")), Some(Last { count: 3 }));
        for other in [
            None,
            Some("bytes=1-2,4-5"),
            Some("lines=1-2"),
            Some("bytes=a-b"),
            Some("bytes=-"),
            Some("bytes=6-4"),
            Some("bytes=99999999999999999999-"),
        ] {
            assert_eq!(requested_range(other), None, "{other:?}");
        }
    }
}
