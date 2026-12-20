//! The two requests of Delete: `/api/assess`, which counts what a delete would take and says
//! what stands in the way, and `/api/trash`, which moves the items to the Trash.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::posted_items;

/// `POST /api/assess` with `{"directory": D, "names": [N]}` as `application/json`: the
/// worker's `Assess` for those items, in lines. It only reads; it is a POST because the names
/// of many items do not fit in an address.
pub fn answer_assess(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_items(&mut request, home) {
        Ok((directory, names)) => {
            let operation = Operation::Assess {
                directory,
                names,
                home: home.clone(),
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}

/// `POST /api/trash` with the same body: the worker's `Trash` for those items, in lines. This
/// is the one request that changes the disk. Closing it stops the moving: the items moved by
/// then are in the Trash, and the rest stay.
pub fn answer_trash(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_items(&mut request, home) {
        Ok((directory, names)) => {
            let operation = Operation::Trash {
                directory,
                names,
                home: home.clone(),
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
