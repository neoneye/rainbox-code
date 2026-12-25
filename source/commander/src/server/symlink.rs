//! `/api/symlink`: a new symlink to an item, made in a directory.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::{posted_symlink, PostedSymlink};

/// `POST /api/symlink` with `{"directory": D, "name": N, "in": I, "to": M, "target": T}` as
/// `application/json`: a link called M in the directory I to the item N of D, where T is
/// `"full"` or `"relative"`. The worker's `Symlink`, in lines. It changes the disk, and never
/// replaces an item.
pub fn answer_symlink(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_symlink(&mut request, home) {
        Ok(PostedSymlink {
            directory,
            name,
            destination,
            new_name,
            target,
        }) => {
            let operation = Operation::Symlink {
                directory,
                name,
                destination,
                new_name,
                target,
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
