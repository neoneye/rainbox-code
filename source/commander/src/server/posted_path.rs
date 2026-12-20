//! What a POST to this server carries: `{"path": P}` as `application/json`, from a browser on
//! the machine the Commander runs on. The POSTs are the requests that start something on that
//! machine (a page to run, the file manager), so they are for a browser there and no other.

use crate::path::AbsolutePath;
use crate::protocol::FailureKind;
use crate::server::http::IncomingRequest;

/// The longest body a POST may have.
const MAX_BODY: usize = 64 * 1024;

/// The host names of a browser on this machine.
const LOOPBACK_NAMES: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// Why a POST gets 400 instead of an answer.
pub struct Refusal {
    /// The kind of the error line.
    pub kind: FailureKind,
    /// What the error line says.
    pub message: String,
}

impl Refusal {
    /// A refusal of `kind` that says `message`.
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Refusal {
        Refusal {
            kind,
            message: message.into(),
        }
    }
}

/// The path a POST names, made absolute against `home`. `not_on_this_machine` is the refusal
/// for a browser that addresses the server by another name than this machine's own.
pub fn posted_path(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
    not_on_this_machine: Refusal,
) -> Result<AbsolutePath, Refusal> {
    let on_this_machine = request
        .host_name()
        .is_some_and(|name| LOOPBACK_NAMES.contains(&name.as_str()));
    if !on_this_machine {
        return Err(not_on_this_machine);
    }
    // A body of type `application/json` cannot be sent from another site without a preflight,
    // which this server never answers; any other type could, so it is no request at all.
    let is_json = request.header("content-type").is_some_and(|value| {
        let media_type = value.split(';').next().unwrap_or_default().trim();
        media_type.eq_ignore_ascii_case("application/json")
    });
    let text = if is_json {
        request
            .read_body(MAX_BODY)
            .ok()
            .and_then(|body| serde_json::from_slice::<serde_json::Value>(&body).ok())
            .and_then(|value| value.get("path")?.as_str().map(str::to_string))
            .filter(|text| !text.is_empty() && !text.contains('\0'))
    } else {
        None
    };
    let Some(text) = text else {
        return Err(Refusal::new(FailureKind::Other, "a path is required"));
    };
    AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))
}
