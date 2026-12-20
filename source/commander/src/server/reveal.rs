//! `/api/reveal`: an item shown in the file manager of the machine the Commander runs on.

use std::sync::Arc;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Operation};
use crate::server::http::{answer_with_error, IncomingRequest};
use crate::server::operation::{answer_in_lines, Operations};
use crate::server::posted_path::{posted_path, Refusal};

/// `POST /api/reveal` with `{"path": P}` as `application/json`: the worker's `Reveal` for P,
/// in lines. The window opens on the machine the Commander runs on, so a browser on another
/// machine is refused: its reader would not see it.
pub fn answer_reveal(
    operations: &Arc<Operations>,
    mut request: IncomingRequest,
    home: &AbsolutePath,
) {
    let elsewhere = Refusal::new(
        FailureKind::Other,
        "an item is revealed only for a browser on the machine the Commander runs on",
    );
    match posted_path(&mut request, home, elsewhere) {
        Ok(path) => answer_in_lines(operations, Operation::Reveal { path }, request, None),
        Err(refusal) => answer_with_error(request, 400, refusal.kind, &refusal.message),
    }
}
