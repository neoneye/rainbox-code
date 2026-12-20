//! `ReadText`: a whole file as text, to be edited. It only reads.
//!
//! Only what can be saved again as it was is given: a regular file of at most `MAX_EDITED`
//! bytes that is text in UTF-8 without a zero byte, and that the worker may write to. The
//! answer says which version of the file the text is (`FileVersion`), so that a save can
//! tell whether the file was changed meanwhile.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::Read;
use std::os::unix::fs::MetadataExt;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, FileVersion, Line, MAX_EDITED};
use crate::worker::failure_from;

/// The text of `file` and its version, or an `Error` that says why it is not edited here.
pub fn read_text(file: &AbsolutePath) -> Line {
    // Anything that is not a regular file is refused before it is opened, so a named pipe
    // cannot make the worker wait.
    match fs::metadata(file.as_path()) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => return not_a_regular_file(file),
        Err(error) => return failure_from(&error, "read", file),
    }
    let mut opened = match File::open(file.as_path()) {
        Ok(opened) => opened,
        Err(error) => return failure_from(&error, "read", file),
    };
    // The file may have been replaced between the two looks, so it is the opened one that
    // says what it is. Its version is taken before it is read: a change during the reading
    // then shows at the save.
    let metadata = match opened.metadata() {
        Ok(metadata) if metadata.is_file() => metadata,
        Ok(_) => return not_a_regular_file(file),
        Err(error) => return failure_from(&error, "read", file),
    };
    if metadata.len() > MAX_EDITED {
        return too_large(file, metadata.len());
    }
    // One byte more than is edited is asked for, to notice a file that grew meanwhile.
    let mut bytes = Vec::new();
    if let Err(error) = (&mut opened).take(MAX_EDITED + 1).read_to_end(&mut bytes) {
        return failure_from(&error, "read", file);
    }
    if bytes.len() as u64 > MAX_EDITED {
        return too_large(file, bytes.len() as u64);
    }
    let text = match String::from_utf8(bytes) {
        Ok(text) if !text.contains('\0') => text,
        _ => {
            return Line::error(
                FailureKind::Other,
                format!(
                    "{} is not text in UTF-8, so it is not edited here; hex shows its bytes",
                    file.as_str()
                ),
            )
        }
    };
    // A file that may not be written to is not offered for editing: the reader would find
    // out only at the save.
    if let Err(error) = OpenOptions::new().write(true).open(file.as_path()) {
        return failure_from(&error, "write", file);
    }
    Line::Text {
        path: file.clone(),
        text,
        version: version_of(&metadata),
    }
}

/// Which version of a file `metadata` is of: its size, and when it was last modified.
pub fn version_of(metadata: &Metadata) -> FileVersion {
    FileVersion {
        size: metadata.len(),
        modified_seconds: metadata.mtime(),
        modified_nanoseconds: metadata.mtime_nsec(),
    }
}

/// The `Error` line for a path that is something other than a regular file.
pub fn not_a_regular_file(path: &AbsolutePath) -> Line {
    Line::error(
        FailureKind::NotARegularFile,
        format!("not a regular file: {}", path.as_str()),
    )
}

/// The `Error` line for a file of `size` bytes, which is more than is edited.
fn too_large(file: &AbsolutePath, size: u64) -> Line {
    Line::error(
        FailureKind::Other,
        format!(
            "{} holds {size} bytes, and a file of more than {MAX_EDITED} is not edited here",
            file.as_str()
        ),
    )
}
