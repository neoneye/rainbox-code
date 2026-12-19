//! Sending a file's bytes: a header line, then the bytes themselves.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, ByteRange, FailureKind, Line, RequestedRange};
use crate::worker::failure_from;

/// How many bytes are copied at a time.
const PIECE: usize = 64 * 1024;

/// Writes a `FileHeader` line and then the bytes of the regular file `file` (or the part
/// `range` asks for), or one `Error` line when nothing can be sent.
pub fn send_file(
    file: &AbsolutePath,
    range: Option<RequestedRange>,
    output: &mut dyn Write,
) -> ExitCode {
    match send_opened(file, range, output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Some(line)) => {
            // A failed write of the error line is the same as a failed write of anything.
            let _ = write_line(output, &line);
            ExitCode::FAILURE
        }
        Err(None) => ExitCode::FAILURE,
    }
}

/// Sends the file a running page asks for: `url_path` is names joined by `/`, taken inside
/// `folder`. The header names the file that is sent, which for a directory is its
/// `index.html`.
pub fn send_run_file(
    folder: &AbsolutePath,
    url_path: &str,
    range: Option<RequestedRange>,
    output: &mut dyn Write,
) -> ExitCode {
    let found = file_of_running_page(folder, url_path).and_then(|path| {
        path.to_str()
            .and_then(|text| AbsolutePath::try_from(text.to_string()).ok())
    });
    match found {
        Some(file) => send_file(&file, range, output),
        None => {
            let line = Line::error(
                FailureKind::NotFound,
                format!("not found: {url_path} in {}", folder.as_str()),
            );
            let _ = write_line(output, &line);
            ExitCode::FAILURE
        }
    }
}

/// The part of a file of `size` bytes that `range` names, or `None` when the file has no
/// such part.
pub fn resolve_range(range: RequestedRange, size: u64) -> Option<ByteRange> {
    if size == 0 {
        return None;
    }
    let (first, last) = match range {
        RequestedRange::FromTo { first, last } => (first, last.min(size - 1)),
        RequestedRange::From { first } => (first, size - 1),
        RequestedRange::Last { count } => {
            if count == 0 {
                return None;
            }
            (size.saturating_sub(count), size - 1)
        }
    };
    if first > last {
        return None;
    }
    Some(ByteRange { first, last })
}

/// The file a running page asks for, or `None`: only inside the real path of `folder`, also
/// after following links, and nothing hidden, neither in the names asked for nor in the names
/// that links lead to below the folder. A directory means its `index.html`.
pub fn file_of_running_page(folder: &AbsolutePath, url_path: &str) -> Option<PathBuf> {
    let real_folder = fs::canonicalize(folder.as_path()).ok()?;
    let mut wanted = real_folder.clone();
    for name in url_path.split('/').filter(|name| !name.is_empty()) {
        if name.starts_with('.') || name.contains('\0') {
            return None;
        }
        wanted.push(name);
    }
    let mut real = fs::canonicalize(&wanted).ok()?;
    if real.is_dir() {
        real = fs::canonicalize(real.join("index.html")).ok()?;
    }
    let below_folder = real.strip_prefix(&real_folder).ok()?;
    let hidden = below_folder
        .components()
        .any(|component| component.as_os_str().as_bytes().starts_with(b"."));
    if hidden || !real.is_file() {
        return None;
    }
    Some(real)
}

/// Opens `file`, checks it is a regular file, writes the header and the bytes. `Err(Some)`
/// carries the error line to write; `Err(None)` is a failed write, after which nothing more
/// can be said.
fn send_opened(
    file: &AbsolutePath,
    range: Option<RequestedRange>,
    output: &mut dyn Write,
) -> Result<(), Option<Line>> {
    // Looked at before it is opened, so a named pipe cannot make the worker wait.
    let metadata =
        fs::metadata(file.as_path()).map_err(|error| Some(failure_from(&error, "send", file)))?;
    if !metadata.is_file() {
        return Err(Some(not_a_regular_file(file)));
    }
    let mut opened =
        File::open(file.as_path()).map_err(|error| Some(failure_from(&error, "send", file)))?;
    let size = match opened.metadata() {
        Ok(handle) if handle.is_file() => handle.len(),
        Ok(_) => return Err(Some(not_a_regular_file(file))),
        Err(error) => return Err(Some(failure_from(&error, "send", file))),
    };
    let (first, count, sent_range) = match range {
        None => (0, size, None),
        Some(requested) => match resolve_range(requested, size) {
            // `resolve_range` gives a part only when `first <= last`, so this cannot underflow.
            Some(part) => (part.first, part.last - part.first + 1, Some(part)),
            None => {
                return Err(Some(Line::error(
                    FailureKind::RangeNotSatisfiable,
                    format!("the file has no such range: {}", file.as_str()),
                )))
            }
        },
    };
    let header = Line::FileHeader {
        size,
        range: sent_range,
        file_name: file.file_name().unwrap_or_default().to_string(),
    };
    write_line(output, &header).map_err(|_| None)?;
    opened.seek(SeekFrom::Start(first)).map_err(|_| None)?;
    copy_bytes(&mut opened, count, output)
}

/// Copies up to `count` bytes from `source` to `output`; a source that ends early ends the
/// copy without padding. A read that was interrupted is tried again; a read that fails is
/// `Err(None)`, since the header is out and nothing more can be said.
fn copy_bytes(source: &mut File, count: u64, output: &mut dyn Write) -> Result<(), Option<Line>> {
    let mut piece = vec![0u8; PIECE];
    let mut left = count;
    while left > 0 {
        let want = left.min(PIECE as u64) as usize;
        let got = match source.read(&mut piece[..want]) {
            Ok(0) => break,
            Ok(got) => got,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return Err(None),
        };
        output.write_all(&piece[..got]).map_err(|_| None)?;
        left -= got as u64;
    }
    output.flush().map_err(|_| None)
}

/// The refusal of anything that is not a regular file.
fn not_a_regular_file(file: &AbsolutePath) -> Line {
    Line::error(
        FailureKind::NotARegularFile,
        format!("not a regular file: {}", file.as_str()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use RequestedRange::{From, FromTo, Last};

    #[test]
    fn ranges() {
        assert_eq!(
            resolve_range(FromTo { first: 4, last: 6 }, 10),
            Some(ByteRange { first: 4, last: 6 })
        );
        assert_eq!(
            resolve_range(FromTo { first: 4, last: 99 }, 10),
            Some(ByteRange { first: 4, last: 9 })
        );
        assert_eq!(
            resolve_range(From { first: 4 }, 10),
            Some(ByteRange { first: 4, last: 9 })
        );
        assert_eq!(
            resolve_range(Last { count: 3 }, 10),
            Some(ByteRange { first: 7, last: 9 })
        );
        assert_eq!(
            resolve_range(Last { count: 99 }, 10),
            Some(ByteRange { first: 0, last: 9 })
        );
        assert_eq!(resolve_range(From { first: 10 }, 10), None);
        assert_eq!(resolve_range(FromTo { first: 6, last: 4 }, 10), None);
        assert_eq!(resolve_range(Last { count: 0 }, 10), None);
        assert_eq!(resolve_range(From { first: 0 }, 0), None);
    }
}
