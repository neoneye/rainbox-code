//! What a POST to this server carries: JSON, sent as `application/json`. The POSTs are the
//! requests that do more than read a place: they start something on the machine the Commander
//! runs on (a page to run, the file manager, an application that opens an item), or are about several items at once (what a
//! delete would take, and the delete; what a copy or a move would meet, and the copy or move). Those that start something are for a browser on that
//! machine and no other.

use crate::path::AbsolutePath;
use crate::protocol::{
    BytesAt, FailureKind, FileVersion, NewItem, OpenWith, SymlinkTarget, MAX_EDITED,
};
use crate::server::http::IncomingRequest;

/// The longest body that names one path.
const MAX_BODY_OF_A_PATH: usize = 64 * 1024;

/// The longest body that names the items of a directory: room for every item of a directory
/// with tens of thousands of them.
const MAX_BODY_OF_ITEMS: usize = 8 * 1024 * 1024;

/// The longest body that carries the text of a file: in JSON a character can take six
/// times its bytes, and the path comes on top.
const MAX_BODY_OF_A_TEXT: usize = 6 * MAX_EDITED as usize + MAX_BODY_OF_A_PATH;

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
    path_and_the_rest(request, home, not_on_this_machine).map(|(path, _)| path)
}

/// The path that a POST from a browser on this machine names as `path`, made absolute against
/// `home`, and everything the POST carries.
fn path_and_the_rest(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
    not_on_this_machine: Refusal,
) -> Result<(AbsolutePath, serde_json::Value), Refusal> {
    let on_this_machine = request
        .host_name()
        .is_some_and(|name| LOOPBACK_NAMES.contains(&name.as_str()));
    if !on_this_machine {
        return Err(not_on_this_machine);
    }
    let required = || Refusal::new(FailureKind::Other, "a path is required");
    let posted = posted_json(request, MAX_BODY_OF_A_PATH).ok_or_else(required)?;
    let text = text_field(&posted, "path").ok_or_else(required)?;
    let path = AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    Ok((path, posted))
}

/// The path and what to open it with, which a POST carries: `{"path": P}` for the
/// application the desktop has for it, `{"path": P, "app": ID}` for the application with
/// that id, and `{"path": P, "chooser": true}` for the desktop's own window to choose in.
/// `not_on_this_machine` is the refusal for a browser on another machine.
pub fn posted_open(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
    not_on_this_machine: Refusal,
) -> Result<(AbsolutePath, OpenWith), Refusal> {
    let (path, posted) = path_and_the_rest(request, home, not_on_this_machine)?;
    let with = open_with_of(&posted).ok_or_else(|| {
        Refusal::new(
            FailureKind::Other,
            "an item is opened with the id of an application as \"app\", or with \"chooser\": \
             true, and not with both",
        )
    })?;
    Ok((path, with))
}

/// What `posted` says an item is opened with; `None` when it names both an application and
/// the chooser, or when either is not what it must be: an id that is text, a true or false.
fn open_with_of(posted: &serde_json::Value) -> Option<OpenWith> {
    let application = match posted.get("app") {
        None | Some(serde_json::Value::Null) => None,
        Some(_) => Some(text_field(posted, "app")?),
    };
    let chooser = match posted.get("chooser") {
        None | Some(serde_json::Value::Null) => false,
        Some(chooser) => chooser.as_bool()?,
    };
    match (application, chooser) {
        (None, false) => Some(OpenWith::Default),
        (Some(id), false) => Some(OpenWith::Application { id }),
        (None, true) => Some(OpenWith::Chooser),
        (Some(_), true) => None,
    }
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

/// The directory, the name of a new item in it and what the item is, which a POST of
/// `{"directory": D, "name": N, "kind": K}` carries, K being `"directory"` or `"file"`. The
/// name must be one name of an item, so that it does not reach outside the directory.
pub fn posted_new_item(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<(AbsolutePath, String, NewItem), Refusal> {
    let required = || {
        Refusal::new(
            FailureKind::Other,
            "a directory, a name and a kind, \"directory\" or \"file\", are required",
        )
    };
    let posted = posted_json(request, MAX_BODY_OF_A_PATH).ok_or_else(required)?;
    let text = text_field(&posted, "directory").ok_or_else(required)?;
    let directory = AbsolutePath::from_request(&text, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    let name = text_field(&posted, "name").ok_or_else(required)?;
    let kind = match text_field(&posted, "kind").as_deref() {
        Some("directory") => NewItem::Directory,
        Some("file") => NewItem::File,
        _ => return Err(required()),
    };
    if directory.child(&name).is_none() {
        return Err(Refusal::new(
            FailureKind::Other,
            format!("not a name an item can have: {name:?}"),
        ));
    }
    Ok((directory, name, kind))
}

/// What a POST that makes a symlink carries.
pub struct PostedSymlink {
    /// The directory the item is in.
    pub directory: AbsolutePath,
    /// The name of the item the link leads to.
    pub name: String,
    /// The directory the link is made in.
    pub destination: AbsolutePath,
    /// The name of the link.
    pub new_name: String,
    /// How the link says where the item is.
    pub target: SymlinkTarget,
}

/// The symlink that a POST of `{"directory": D, "name": N, "in": I, "to": M, "target": T}`
/// asks for: M in the directory I, to the item N of D, with T `"full"` or `"relative"`. The
/// directories are made absolute against `home`, and N and M are each one name of an item.
pub fn posted_symlink(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<PostedSymlink, Refusal> {
    let required = || {
        Refusal::new(
            FailureKind::Other,
            "a directory, a name, a directory for the link, its name and a target, \"full\" or \"relative\", are required",
        )
    };
    let posted = posted_json(request, MAX_BODY_OF_A_PATH).ok_or_else(required)?;
    let directory_in = |field: &str| {
        let text = text_field(&posted, field).ok_or_else(required)?;
        AbsolutePath::from_request(&text, home)
            .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))
    };
    let directory = directory_in("directory")?;
    let name_in = |field: &str| {
        let name = text_field(&posted, field).ok_or_else(required)?;
        if directory.child(&name).is_none() {
            let message = format!("not a name an item can have: {name:?}");
            return Err(Refusal::new(FailureKind::Other, message));
        }
        Ok(name)
    };
    Ok(PostedSymlink {
        name: name_in("name")?,
        destination: directory_in("in")?,
        new_name: name_in("to")?,
        target: match text_field(&posted, "target").as_deref() {
            Some("full") => SymlinkTarget::Full,
            Some("relative") => SymlinkTarget::Relative,
            _ => return Err(required()),
        },
        directory,
    })
}

/// The file, the text it is to hold and the version it must still be, which a POST of
/// `{"path": P, "text": T, "expected": V}` carries. The text may be empty; `expected` may be
/// left out or null, and is then no version at all.
pub fn posted_save(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<(AbsolutePath, String, Option<FileVersion>), Refusal> {
    let required = || Refusal::new(FailureKind::Other, "a path and a text are required");
    let mut posted = posted_json(request, MAX_BODY_OF_A_TEXT).ok_or_else(required)?;
    let path = text_field(&posted, "path").ok_or_else(required)?;
    let file = AbsolutePath::from_request(&path, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    let expected = expected_version(&mut posted)?;
    let text = match posted.get_mut("text").map(serde_json::Value::take) {
        Some(serde_json::Value::String(text)) => text,
        _ => return Err(required()),
    };
    Ok((file, text, expected))
}

/// The version a save expects its file to be, which a POST carries as `"expected": V`. Left
/// out or null it is no version at all.
fn expected_version(posted: &mut serde_json::Value) -> Result<Option<FileVersion>, Refusal> {
    match posted.get_mut("expected").map(serde_json::Value::take) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(version) => serde_json::from_value(version).map(Some).map_err(|_| {
            Refusal::new(
                FailureKind::Other,
                "expected must be a version: a size, and the seconds and nanoseconds of a time",
            )
        }),
    }
}

/// The file, the bytes to write over its bytes and the version it must still be, which a
/// POST of `{"path": P, "changes": [{"offset": N, "bytes": [B, …]}, …], "expected": V}`
/// carries.
pub fn posted_patch(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<(AbsolutePath, Vec<BytesAt>, Option<FileVersion>), Refusal> {
    let required = || Refusal::new(FailureKind::Other, "a path and changes are required");
    let mut posted = posted_json(request, MAX_BODY_OF_ITEMS).ok_or_else(required)?;
    let path = text_field(&posted, "path").ok_or_else(required)?;
    let file = AbsolutePath::from_request(&path, home)
        .map_err(|refusal| Refusal::new(FailureKind::Other, refusal.to_string()))?;
    let expected = expected_version(&mut posted)?;
    let changes = posted
        .get_mut("changes")
        .map(serde_json::Value::take)
        .ok_or_else(required)?;
    let changes: Vec<BytesAt> = serde_json::from_value(changes).map_err(|_| {
        Refusal::new(
            FailureKind::Other,
            "changes must be a list, each with an offset and its bytes as numbers from 0 to 255",
        )
    })?;
    Ok((file, changes, expected))
}

/// The directory, the names of items in it and a new name there (that of an archive of
/// them), which a POST of `{"directory": D, "names": [N], "to": M}` carries. The names are
/// held to what `posted_items` holds them to, and the new name must be one name of an item.
pub fn posted_items_and_new_name(
    request: &mut IncomingRequest,
    home: &AbsolutePath,
) -> Result<(AbsolutePath, Vec<String>, String), Refusal> {
    let required = || {
        Refusal::new(
            FailureKind::Other,
            "a directory, names and a new name are required",
        )
    };
    let posted = posted_json(request, MAX_BODY_OF_ITEMS).ok_or_else(required)?;
    let (directory, names) = directory_and_names(&posted, home, required)?;
    let new_name = text_field(&posted, "to").ok_or_else(required)?;
    if directory.child(&new_name).is_none() {
        return Err(Refusal::new(
            FailureKind::Other,
            format!("not a name an item can have: {new_name:?}"),
        ));
    }
    Ok((directory, names, new_name))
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
