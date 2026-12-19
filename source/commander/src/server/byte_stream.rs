//! Answers that are a file's bytes: the worker's header line becomes the HTTP head, and the
//! bytes after it are relayed as they come, within the time limits.

use std::sync::Arc;

use crate::protocol::{ByteRange, FailureKind, Line, Operation, RequestedRange};
use crate::server::http::{
    answer_with_error_and_headers, answer_with_line_and_headers, answer_with_text_and_headers,
    AnswerHead, BodyLength, IncomingRequest,
};
use crate::server::operation::{Operations, Waited};
use crate::server::options::Limits;

/// How an `Error` line of the worker is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorAnswers {
    /// 416 for a range the file does not have, 400 for every other kind; the line is the body.
    ByKind,
    /// 404 with the plain text `Not found.`, whatever the kind.
    AllNotFound,
}

/// The one range of bytes that a `Range` header asks for; anything else (no header, another
/// unit, several ranges, text that is not a range, or an end before its start) is `None`, which
/// is the whole file.
pub fn requested_range(header: Option<&str>) -> Option<RequestedRange> {
    let spec = header?.trim().strip_prefix("bytes=")?;
    let (first, last) = spec.trim().split_once('-')?;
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

/// Starts the operation and answers with its bytes. `headers` go on every answer, an error's
/// too; a 200 or 206 also gets the length, the range and the type, which is `content_type`
/// when given, else the one for the header line's `file_name`. A worker that has not said
/// anything within `limits.header` is a 504; one that sends nothing for `limits.bytes` is
/// killed, and the answer ends where it is. A failed write kills the worker too.
pub fn answer_with_bytes(
    operations: &Arc<Operations>,
    operation: Operation,
    request: IncomingRequest,
    content_type: Option<&str>,
    headers: Vec<(&'static str, String)>,
    errors: ErrorAnswers,
    limits: &Limits,
) {
    let mut worker = match operations.start(&operation) {
        Ok(worker) => worker,
        Err(line) => return answer_with_line_and_headers(request, 503, &line, headers),
    };
    let first = match worker.read_line(limits.header) {
        Waited::Got(bytes) => bytes,
        Waited::Silent => {
            worker.abandon();
            let line = Line::error(FailureKind::Other, "the disk did not answer");
            return answer_with_line_and_headers(request, 504, &line, headers);
        }
        Waited::Ended => {
            worker.abandon();
            let line = Line::error(
                FailureKind::WorkerEnded,
                "the worker ended without an answer",
            );
            return answer_with_line_and_headers(request, 502, &line, headers);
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
            return answer_with_failure(request, kind, error, errors, headers);
        }
        _ => {
            worker.abandon();
            let line = Line::error(
                FailureKind::Other,
                "the worker wrote something that is not a line of the protocol",
            );
            return answer_with_line_and_headers(request, 502, &line, headers);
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
                    let line = Line::error(
                        FailureKind::Other,
                        "the worker wrote something that is not a line of the protocol",
                    );
                    return answer_with_line_and_headers(request, 502, &line, headers);
                }
            }
        }
        None => (200, size),
    };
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
        return worker.abandon();
    };
    if body.discards() {
        let _ = body.finish();
        return worker.abandon();
    }
    let mut remaining = length;
    while remaining > 0 {
        match worker.read_bytes(limits.bytes) {
            Waited::Got(piece) => {
                let count = (piece.len() as u64).min(remaining) as usize;
                if body.write_bytes(&piece[..count]).is_err() {
                    return worker.abandon();
                }
                remaining -= count as u64;
            }
            Waited::Silent | Waited::Ended => return worker.abandon(),
        }
    }
    let _ = body.finish();
    worker.finished();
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
