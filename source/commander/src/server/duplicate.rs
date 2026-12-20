//! `/api/duplicate`: a copy of one item of a directory, made beside it.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::posted_item_and_new_name;

/// `POST /api/duplicate` with `{"directory": D, "name": N, "to": M}` as `application/json`:
/// the worker's `Duplicate`, in lines. It changes the disk, and never replaces an item.
pub fn answer_duplicate(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_item_and_new_name(&mut request, home) {
        Ok((directory, name, new_name)) => {
            let operation = Operation::Duplicate {
                directory,
                name,
                new_name,
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
