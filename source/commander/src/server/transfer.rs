//! The two requests of Copy and Move: `/api/survey`, which says what copying or moving some
//! items would meet, and `/api/transfer`, which copies or moves them.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::posted_transfer;

/// `POST /api/survey` with `{"directory": D, "names": [N], "to": T, "move": true or false}`
/// as `application/json`: the worker's `Survey` for those items, in lines. It only reads.
pub fn answer_survey(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_transfer(&mut request, home) {
        Ok(posted) => {
            let operation = Operation::Survey {
                directory: posted.directory,
                names: posted.names,
                destination: posted.destination,
                moving: posted.moving,
                home: home.clone(),
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}

/// `POST /api/transfer` with the same body: the worker's `Transfer` for those items, in
/// lines. It changes the disk, and never replaces an item. Closing it stops the copying: the
/// items done by then are done, the one in work is left as an unfinished copy, and the rest
/// are untouched.
pub fn answer_transfer(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_transfer(&mut request, home) {
        Ok(posted) => {
            let operation = Operation::Transfer {
                directory: posted.directory,
                names: posted.names,
                destination: posted.destination,
                moving: posted.moving,
                home: home.clone(),
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
