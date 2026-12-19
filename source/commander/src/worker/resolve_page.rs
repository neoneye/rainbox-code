//! Deciding whether a file is a page that may run, and which folder it would be given.

use std::fs;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line};
use crate::worker::send_file::file_of_running_page;

/// `Page` with the real folder and the name of `file` when it is an HTML page that may run
/// from its folder; otherwise an `Error` of kind `NotRunnable`. A page in the home directory
/// or above it is refused, because it would be given every file under it; so is every page
/// when the home directory's real path cannot be found.
pub fn resolve_page(file: &AbsolutePath, home: &AbsolutePath) -> Line {
    let refused = || {
        Line::error(
            FailureKind::NotRunnable,
            format!("not a page that can be run: {}", file.as_str()),
        )
    };
    let (Some(parent), Some(name)) = (file.parent(), file.file_name()) else {
        return refused();
    };
    let lowercase = name.to_lowercase();
    if !(lowercase.ends_with(".html") || lowercase.ends_with(".htm")) {
        return refused();
    }
    let Ok(real_folder) = fs::canonicalize(parent.as_path()) else {
        return refused();
    };
    let Some(folder) = real_folder
        .to_str()
        .and_then(|text| AbsolutePath::try_from(text.to_string()).ok())
    else {
        return refused();
    };
    let is_page = file_of_running_page(&folder, name).is_some()
        && fs::metadata(file.as_path()).is_ok_and(|metadata| metadata.is_file());
    if !is_page {
        return refused();
    }
    // A home directory whose real path is not known could be anywhere, so no page runs.
    let Some(real_home) = fs::canonicalize(home.as_path()).ok().and_then(|path| {
        path.to_str()
            .and_then(|text| AbsolutePath::try_from(text.to_string()).ok())
    }) else {
        return refused();
    };
    if real_home.is_inside(&folder) {
        return Line::error(
            FailureKind::NotRunnable,
            format!(
                "a page in {} would be given every file under it; move it to a folder of its own to run it",
                folder.as_str()
            ),
        );
    }
    Line::Page {
        folder,
        name: name.to_string(),
    }
}
