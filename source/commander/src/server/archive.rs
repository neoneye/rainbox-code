//! The two requests about archives: `/api/extract`, which unpacks one beside it, and
//! `/api/compress`, which packs items into a new one.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::Operation;
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::{posted_item_and_new_name, posted_items_and_new_name};

/// `POST /api/extract` with `{"directory": D, "name": N, "to": M}` as `application/json`:
/// the worker's `Extract`, in lines: the archive N of D unpacked there as M. It changes the
/// disk, and never replaces an item. Closing it stops the unpacking; what was unpacked by
/// then is left under M with `.partial` added.
pub fn answer_extract(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_item_and_new_name(&mut request, home) {
        Ok((directory, name, new_name)) => {
            let operation = Operation::Extract {
                directory,
                name,
                new_name,
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}

/// `POST /api/compress` with `{"directory": D, "names": [N], "to": M}` as
/// `application/json`: the worker's `Compress`, in lines: the items N of D packed into a new
/// archive M there. It changes the disk, and never replaces an item. Closing it stops the
/// packing; what was written by then is left under M with `.partial` added.
pub fn answer_compress(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_items_and_new_name(&mut request, home) {
        Ok((directory, names, new_name)) => {
            let operation = Operation::Compress {
                directory,
                names,
                new_name,
            };
            answer_in_lines(operations, operation, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
