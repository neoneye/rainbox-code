//! `/api/openers` and `/api/open`: the applications that open an item, and the item opened
//! with one, on the machine the Commander runs on.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Operation};
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::{posted_open, posted_path, Refusal};

/// What a browser on another machine is told: the application would start where its reader
/// does not see it.
fn elsewhere() -> Refusal {
    Refusal::new(
        FailureKind::Other,
        "an item is opened only for a browser on the machine the Commander runs on",
    )
}

/// `POST /api/openers` with `{"path": P}` as `application/json`: the worker's `Openers` for
/// P, in lines. The applications are those of the machine the Commander runs on, so a
/// browser on another machine is refused.
pub fn answer_openers(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_path(&mut request, home, elsewhere()) {
        Ok(path) => answer_in_lines(operations, Operation::Openers { path }, request, None),
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}

/// `POST /api/open` as `application/json`: the worker's `Open`, in lines. The body is
/// `{"path": P}` for the application the desktop has for P, `{"path": P, "app": ID}` for one
/// that `/api/openers` named, or `{"path": P, "chooser": true}` for the desktop's own window
/// to choose in. A browser on another machine is refused.
pub fn answer_open(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    match posted_open(&mut request, home, elsewhere()) {
        Ok((path, with)) => {
            answer_in_lines(operations, Operation::Open { path, with }, request, None)
        }
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
