//! `/api/upload`: a file the browser sends, written into a directory.
//!
//! The file's content is the body of the request, and it is never held whole in memory: the
//! server reads it in pieces and hands each one to the worker, which writes it to the disk.
//! When the worker's disk does not take the content, the request is read no further, so the
//! browser waits too. The answer comes when the whole body has been read, because a browser
//! reads no answer while it still sends.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line, Operation};
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{
    relay_lines, ContentSender, Operations, RunningWorker, Sent, Waited,
};
use crate::server::options::Limits;
use crate::server::posted_path::Refusal;

/// The most bytes of the body read in one piece.
const PIECE_SIZE: usize = 256 * 1024;

/// How long a worker whose content broke off is given to take its unfinished file away and
/// say so, before it is killed.
const TIDIES_WITHIN: Duration = Duration::from_secs(2);

/// The type the body of an upload has. A body of that type cannot be sent from another site
/// without a preflight, which this server never answers.
const TYPE_OF_CONTENT: &str = "application/octet-stream";

/// `POST /api/upload?directory=D&name=N` with the file's content as the body, sent as
/// `application/octet-stream` with its length: the worker's `Receive`, in lines. It changes
/// the disk, and never replaces an item.
pub fn answer_upload(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
    limits: &Limits,
) {
    let (directory, name, length) = match asked_upload(&request, home) {
        Ok(asked) => asked,
        Err(refusal) => return answer_with_error(request, 400, refusal.kind, &refusal.message),
    };
    let started = Instant::now();
    let operation = Operation::Receive {
        directory,
        name: name.clone(),
        length,
    };
    let (worker, content) = match operations.start_receiving(&operation) {
        Ok(started_worker) => started_worker,
        Err(line) => {
            // The answer is read only once the body is sent, so the body is read to its end.
            return match read_past_the_body(&mut request) {
                Ok(()) => relay_lines(Err(line), request, started, None),
                Err(_) => drop(request),
            };
        }
    };
    match send_content(&mut request, &content, length, limits.bytes) {
        ContentWent::All => {
            drop(content);
            relay_lines(Ok(worker), request, started, None)
        }
        // The worker has said why it takes no more, in the line it ended with.
        ContentWent::WorkerEnded => {
            drop(content);
            match read_past_the_body(&mut request) {
                Ok(()) => relay_lines(Ok(worker), request, started, None),
                Err(_) => worker.abandon(),
            }
        }
        ContentWent::DiskStalled => {
            drop(content);
            worker.abandon();
            let line = Line::error(
                FailureKind::Other,
                format!(
                    "the upload of {name} was given up: the disk took nothing of it for {} s. \
                     An unfinished file may be left there, with .partial after its name, to \
                     be deleted",
                    limits.bytes.as_secs()
                ),
            );
            if read_past_the_body(&mut request).is_ok() {
                relay_lines(Err(line), request, started, None)
            }
        }
        // The browser stopped sending, so nobody reads an answer. Closing the worker's input
        // tells it that the content broke off, and it takes its unfinished file away.
        ContentWent::RequestEnded => {
            drop(content);
            let_tidy(worker);
        }
    }
}

/// The directory, the name of the new file in it and the length of its content, which a
/// request for an upload says in its query and its headers. The name must be one name of an
/// item, so that it does not reach outside the directory.
fn asked_upload(
    request: &IncomingRequest,
    home: &AbsolutePath,
) -> Result<(AbsolutePath, String, u64), Refusal> {
    let refusal = |message: &str| Refusal::new(FailureKind::Other, message);
    let is_content = request.header("content-type").is_some_and(|value| {
        let media_type = value.split(';').next().unwrap_or_default().trim();
        media_type.eq_ignore_ascii_case(TYPE_OF_CONTENT)
    });
    if !is_content {
        return Err(refusal("an upload is sent as application/octet-stream"));
    }
    let required = || refusal("a directory and a name are required");
    let text = request.query_value("directory").ok_or_else(required)?;
    let name = request.query_value("name").ok_or_else(required)?;
    if text.is_empty() || name.is_empty() {
        return Err(required());
    }
    let directory = AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    if directory.child(&name).is_none() {
        return Err(Refusal::new(
            FailureKind::Other,
            format!("not a name an item can have: {name:?}"),
        ));
    }
    let length = request
        .body_length()
        .ok_or_else(|| refusal("an upload says how long it is, with Content-Length"))?;
    Ok((directory, name, length))
}

/// How the sending of a request's body to a worker ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ContentWent {
    /// Every byte of it was handed to the worker.
    All,
    /// The worker ended, or closed its input, before it had everything.
    WorkerEnded,
    /// The worker took nothing for the time it is given.
    DiskStalled,
    /// The body ended, or could not be read, before `length` bytes of it had come.
    RequestEnded,
}

/// Reads `length` bytes of the body of `request` and hands them to the worker through
/// `content`, piece by piece. The worker is waited for at most `stalls_after` with each piece.
fn send_content(
    request: &mut IncomingRequest,
    content: &ContentSender,
    length: u64,
    stalls_after: Duration,
) -> ContentWent {
    let mut came: u64 = 0;
    while came < length {
        let wanted = (length - came).min(PIECE_SIZE as u64) as usize;
        let mut piece = vec![0; wanted];
        match request.read_body_piece(&mut piece) {
            Ok(0) => return ContentWent::RequestEnded,
            Ok(count) => {
                piece.truncate(count);
                came += count as u64;
                match content.send(piece, stalls_after) {
                    Sent::Taken => {}
                    Sent::WorkerEnded => return ContentWent::WorkerEnded,
                    Sent::NoRoom => return ContentWent::DiskStalled,
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return ContentWent::RequestEnded,
        }
    }
    ContentWent::All
}

/// Reads what is left of the body and lets it go. An error when the request closed.
fn read_past_the_body(request: &mut IncomingRequest) -> std::io::Result<()> {
    let mut piece = vec![0; PIECE_SIZE];
    loop {
        match request.read_body_piece(&mut piece) {
            Ok(0) => return Ok(()),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

/// Waits for the last line of a worker whose content broke off, which it writes when it has
/// taken its unfinished file away, and lets it end; a worker that does not say it in
/// `TIDIES_WITHIN` is killed.
fn let_tidy(mut worker: RunningWorker) {
    match worker.read_line(TIDIES_WITHIN) {
        // Its only line is its last.
        Waited::Got(_) => worker.finished(),
        Waited::Silent | Waited::Ended => worker.abandon(),
    }
}
