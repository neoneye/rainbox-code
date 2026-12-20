//! `/api/rename`: one item of a directory given another name there.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::posted_item_and_new_name;

/// `POST /api/rename` with `{"directory": D, "name": N, "to": M}` as `application/json`: the
/// worker's `Rename`, in lines. It changes the disk, and never replaces an item.
pub fn answer_rename(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_item_and_new_name(&mut request, home) {
        Ok((directory, name, new_name)) => {
            let operation = Operation::Rename {
                directory,
                name,
                new_name,
                home: home.clone(),
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
