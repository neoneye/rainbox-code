//! `/api/create`: a new, empty directory or file, made in a directory.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::posted_new_item;

/// `POST /api/create` with `{"directory": D, "name": N, "kind": K}` as `application/json`,
/// where K is `"directory"` or `"file"`: the worker's `Create`, in lines. It changes the
/// disk, and never replaces an item.
pub fn answer_create(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_new_item(&mut request, home) {
        Ok((directory, name, kind)) => {
            let operation = Operation::Create {
                directory,
                name,
                kind,
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
