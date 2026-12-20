//! What a POST to this server carries: JSON, sent as `application/json`. The POSTs are the
//! requests that do more than read a place: they start something on the machine the Commander
//! runs on (a page to run, the file manager), or are about several items at once (what a
//! delete would take, and the delete; what a copy or a move would meet, and the copy or move). Those that start something are for a browser on that
//! machine and no other.

use crate::path::AbsolutePath;
use crate::protocol::FailureKind;
use crate::server::http::IncomingRequest;

/// The longest body that names one path.
const MAX_BODY_OF_A_PATH: usize = 64 * 1024;

/// The longest body that names the items of a directory: room for every item of a directory
/// with tens of thousands of them.
const MAX_BODY_OF_ITEMS: usize = 8 * 1024 * 1024;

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

/// The JSON a POST carries, when its body is at most `at_most` bytes of `application/json`.
/// A body of that type cannot be sent from another site without a preflight, which this
/// server never answers; any other type could, so it is no request at all.
fn posted_json(request: &mut IncomingRequest, at_most: usize) -> Option<serde_json::Value> {
    let is_json = request.header("content-type").is_some_and(|value| {
        let media_type = value.split(';').next().unwrap_or_default().trim();
        media_type.eq_ignore_ascii_case("application/json")
    });
    if !is_json {
        return None;
    }
    let body = request.read_body(at_most).ok()?;
    serde_json::from_slice(&body).ok()
}

/// The text of the field `name` of `posted`, when it is text that is not empty and has no
/// zero byte.
fn text_field(posted: &serde_json::Value, name: &str) -> Option<String> {
    posted
        .get(name)?
        .as_str()
        .filter(|text| !text.is_empty() && !text.contains('\0'))
        .map(str::to_string)
}

/// The path that a POST of `{"path": P}` names, made absolute against `home`.
/// `not_on_this_machine` is the refusal for a browser that addresses the server by another
/// name than this machine's own.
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
    let text = posted_json(request, MAX_BODY_OF_A_PATH)
        .and_then(|posted| text_field(&posted, "path"))
        .ok_or_else(|| Refusal::new(FailureKind::Other, "a path is required"))?;
    AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))
}

/// The directory and the names of items in it that a POST of `{"directory": D, "names": [N]}`
/// carries. Every name must be one name of an item, so that none reaches outside the
/// directory, and there must be at least one.
pub fn posted_items(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<(AbsolutePath, Vec<String>), Refusal> {
    let required = || Refusal::new(FailureKind::Other, "a directory and names are required");
    let posted = posted_json(request, MAX_BODY_OF_ITEMS).ok_or_else(required)?;
    directory_and_names(&posted, home, required)
}

/// What a copy or a move is asked with.
pub struct PostedTransfer {
    /// The directory the items are in.
    pub directory: AbsolutePath,
    /// The names of the items in it.
    pub names: Vec<String>,
    /// The directory they are to go to.
    pub destination: AbsolutePath,
    /// Whether they are to be moved, not copied.
    pub moving: bool,
}

/// What a POST of `{"directory": D, "names": [N], "to": T, "move": true or false}` carries:
/// the items of one directory, the directory they are to go to, and whether they are moved
/// there or copied. The names are held to what `posted_items` holds them to.
pub fn posted_transfer(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<PostedTransfer, Refusal> {
    let required = || {
        Refusal::new(
            FailureKind::Other,
            "a directory, names, a destination and whether to move are required",
        )
    };
    let posted = posted_json(request, MAX_BODY_OF_ITEMS).ok_or_else(required)?;
    let (directory, names) = directory_and_names(&posted, home, required)?;
    let text = text_field(&posted, "to").ok_or_else(required)?;
    let destination = AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    let moving = posted
        .get("move")
        .and_then(|moving| moving.as_bool())
        .ok_or_else(required)?;
    Ok(PostedTransfer {
        directory,
        names,
        destination,
        moving,
    })
}

/// The directory and the names of items in it that `posted` carries as `directory` and
/// `names`; `required` is the refusal when one of them is missing.
fn directory_and_names(
    posted: &serde_json::Value,
    home: &AbsolutePath,
    required: impl Fn() -> Refusal,
) -> Result<(AbsolutePath, Vec<String>), Refusal> {
    let text = text_field(posted, "directory").ok_or_else(&required)?;
    let directory = AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    let listed = posted
        .get("names")
        .and_then(|names| names.as_array())
        .filter(|names| !names.is_empty())
        .ok_or_else(&required)?;
    let mut names = Vec::with_capacity(listed.len());
    for name in listed {
        let name = name.as_str().ok_or_else(&required)?;
        if directory.child(name).is_none() {
            return Err(Refusal::new(
                FailureKind::Other,
                format!("not the name of an item: {name:?}"),
            ));
        }
        names.push(name.to_string());
    }
    Ok((directory, names))
}

/// The directory, the name of an item in it and a new name there (the one the item is to
/// have, or the one a copy of it is to have), which a POST of
/// `{"directory": D, "name": N, "to": M}` carries. Both names must be one name of an item, so
/// that neither reaches outside the directory.
pub fn posted_item_and_new_name(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<(AbsolutePath, String, String), Refusal> {
    let required = || {
        Refusal::new(
            FailureKind::Other,
            "a directory, a name and a new name are required",
        )
    };
    let posted = posted_json(request, MAX_BODY_OF_A_PATH).ok_or_else(required)?;
    let text = text_field(&posted, "directory").ok_or_else(required)?;
    let directory = AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    let name = text_field(&posted, "name").ok_or_else(required)?;
    let new_name = text_field(&posted, "to").ok_or_else(required)?;
    for one in [&name, &new_name] {
        if directory.child(one).is_none() {
            return Err(Refusal::new(
                FailureKind::Other,
                format!("not a name an item can have: {one:?}"),
            ));
        }
    }
    Ok((directory, name, new_name))
}
