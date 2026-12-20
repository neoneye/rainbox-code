//! `/api/save`: a text written as the whole content of a file.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::{posted_patch, posted_save};

/// `POST /api/save` with `{"path": P, "text": T}` as `application/json`, and with
/// `"expected": V` for the version the file must still be: the worker's `Save`, in a line.
/// It changes the disk.
pub fn answer_save(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_save(&mut request, home) {
        Ok((file, text, expected)) => {
            let operation = Operation::Save {
                file,
                text,
                expected,
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}

/// `POST /api/patch` with `{"path": P, "changes": [{"offset": N, "bytes": [B, …]}, …]}` as
/// `application/json`, and with `"expected": V` for the version the file must still be: the
/// worker's `Patch`, in a line. It changes the disk.
pub fn answer_patch(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_patch(&mut request, home) {
        Ok((file, changes, expected)) => {
            let operation = Operation::Patch {
                file,
                changes,
                expected,
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
