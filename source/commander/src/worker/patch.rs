//! Writing bytes over bytes of a file, where they are: what an edit of the hex view saves.
//!
//! The file keeps its length, and stays the same file: nothing is put in its place, so its
//! other names, its permissions and whatever else the system keeps about it are untouched.
//! The bytes of one change are written in one go, and the changes one after the other, so a
//! worker that is stopped in the middle leaves the changes before it written and the others
//! not; each is a few bytes, and the file is forced to the disk when all are written.

use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::os::unix::fs::FileExt;

use crate::path::AbsolutePath;
use crate::protocol::{BytesAt, FailureKind, FileVersion, Line, Written, MAX_EDITED};
use crate::worker::failure_from;
use crate::worker::read_text::{not_a_regular_file, version_of};

/// Writes each of `changes` over the bytes of `file` at its place: `Saved` with the file's
/// new version, or an `Error`. With `expected`, the file must be that version still; an
/// `Error` of the kind `ChangedMeanwhile` says that it is not. Every change must lie inside
/// the file as it is, so the file is never made longer, and all of them are looked at
/// before the first is written.
pub fn patch(file: &AbsolutePath, changes: &[BytesAt], expected: Option<FileVersion>) -> Line {
    let not_saved = |why: String| {
        Line::error(
            FailureKind::Other,
            format!("{} is not saved: {why}", file.as_str()),
        )
    };
    let bytes_in_all: u64 = changes.iter().map(|change| change.bytes.len() as u64).sum();
    if bytes_in_all == 0 {
        return not_saved("there are no changed bytes".to_string());
    }
    if bytes_in_all > MAX_EDITED {
        return not_saved(format!(
            "{bytes_in_all} bytes are changed, and more than {MAX_EDITED} are not saved at once"
        ));
    }
    let metadata = match fs::metadata(file.as_path()) {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return not_a_regular_file(file),
        Err(error) if error.kind() == ErrorKind::NotFound && expected.is_some() => {
            return changed_meanwhile(file, "it is not there any more")
        }
        Err(error) => return failure_from(&error, "write", file),
    };
    let opened = match OpenOptions::new().write(true).open(file.as_path()) {
        Ok(opened) => opened,
        Err(error) => return failure_from(&error, "write", file),
    };
    // The opened file says what it is: the name may have been given to another file between
    // the two looks.
    let metadata = match opened.metadata() {
        Ok(of_opened) if of_opened.is_file() => of_opened,
        Ok(_) => return not_a_regular_file(file),
        Err(_) => metadata,
    };
    if expected.is_some_and(|expected| expected != version_of(&metadata)) {
        return changed_meanwhile(file, "it was changed on the disk after it was opened");
    }
    for change in changes {
        let end = change.offset.checked_add(change.bytes.len() as u64);
        if end.is_none_or(|end| end > metadata.len()) {
            return not_saved(format!(
                "{} bytes at {} are not inside the file, which holds {} bytes",
                change.bytes.len(),
                change.offset,
                metadata.len()
            ));
        }
    }
    for change in changes {
        if let Err(error) = opened.write_all_at(&change.bytes, change.offset) {
            return failure_from(&error, "write", file);
        }
    }
    let version = opened
        .sync_all()
        .and_then(|()| opened.metadata())
        .map(|metadata| version_of(&metadata));
    match version {
        Ok(version) => Line::Saved {
            path: file.clone(),
            version,
            written: Written::InPlace,
        },
        Err(error) => failure_from(&error, "write", file),
    }
}

/// The error of a save that found another file than it expected.
fn changed_meanwhile(file: &AbsolutePath, what_happened: &str) -> Line {
    Line::error(
        FailureKind::ChangedMeanwhile,
        format!("{} is not saved: {what_happened}", file.as_str()),
    )
}
