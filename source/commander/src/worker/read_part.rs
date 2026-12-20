//! Reading part of a file.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};

use crate::base64::Base64Text;
use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line, MAX_PART};
use crate::worker::failure_from;
use crate::worker::read_text::version_of;

/// Up to `MAX_PART` bytes of the regular file `file`, from `offset`. Anything that is not a
/// regular file is refused before it is opened, so a named pipe cannot make the worker wait.
pub fn read_part(file: &AbsolutePath, offset: u64) -> Line {
    let metadata = match fs::metadata(file.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => return failure_from(&error, "read", file),
    };
    if !metadata.is_file() {
        return Line::error(
            FailureKind::NotARegularFile,
            format!("not a regular file: {}", file.as_str()),
        );
    }
    let mut opened = match File::open(file.as_path()) {
        Ok(opened) => opened,
        Err(error) => return failure_from(&error, "read", file),
    };
    // The file may have been replaced between the two looks, so the opened one says which
    // version the part is of.
    let version = match opened.metadata() {
        Ok(handle) if handle.is_file() => version_of(&handle),
        Ok(_) => {
            return Line::error(
                FailureKind::NotARegularFile,
                format!("not a regular file: {}", file.as_str()),
            )
        }
        Err(error) => return failure_from(&error, "read", file),
    };
    let mut data = Vec::new();
    let read = opened
        .seek(SeekFrom::Start(offset))
        .and_then(|_| opened.take(MAX_PART).read_to_end(&mut data));
    if let Err(error) = read {
        return failure_from(&error, "read", file);
    }
    Line::FilePart {
        path: file.clone(),
        size: metadata.len(),
        offset,
        length: data.len() as u64,
        data: Base64Text::encode(&data),
        version,
    }
}
