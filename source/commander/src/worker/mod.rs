//! The worker: reads one operation, does the disk work, and writes lines.

mod access;
mod assess;
mod copy_tree;
mod create;
pub mod desktop;
pub mod duplicate;
mod items;
mod list;
mod measure;
pub mod open;
pub mod permissions;
mod progress;
mod read_part;
mod rename;
mod resolve_page;
pub mod reveal;
mod send_file;
pub mod survey;
mod transfer;
pub mod trash;
mod volume;

use std::io::{BufRead, Write};
use std::process::ExitCode;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Line, Operation};

/// Reads one operation from `input`, runs it, and writes its lines to `output`.
/// The exit code is 0 after a result and 1 after an `Error` line.
pub fn run(input: &mut dyn BufRead, output: &mut dyn Write) -> ExitCode {
    let mut request = String::new();
    if let Err(error) = input.read_line(&mut request) {
        let line = Line::error(
            FailureKind::Other,
            format!("cannot read the operation: {}", reason_of(&error)),
        );
        return finish(output, &line);
    }
    let operation: Operation = match serde_json::from_str(&request) {
        Ok(operation) => operation,
        Err(error) => {
            let line = Line::error(FailureKind::Other, format!("bad operation: {error}"));
            return finish(output, &line);
        }
    };
    let line = match operation {
        Operation::List { directory } => list::list(&directory),
        Operation::ReadPart { file, offset } => read_part::read_part(&file, offset),
        Operation::ResolvePage { file, home } => resolve_page::resolve_page(&file, &home),
        Operation::Reveal { path } => reveal::reveal(&path),
        Operation::Permissions { path } => permissions::permissions(&path),
        Operation::Create {
            directory,
            name,
            kind,
        } => create::create(&directory, &name, kind),
        Operation::Openers { path } => open::openers(&path),
        Operation::Open { path, with } => open::open(&path, &with),
        Operation::Rename {
            directory,
            name,
            new_name,
            home,
        } => rename::rename(&directory, &name, &new_name, &home),
        Operation::SendFile { file, range } => return send_file::send_file(&file, range, output),
        Operation::SendRunFile {
            folder,
            url_path,
            range,
        } => return send_file::send_run_file(&folder, &url_path, range, output),
        Operation::Measure { directory } => return measure::measure(&directory, output),
        Operation::Assess {
            directory,
            names,
            home,
        } => return assess::assess(&directory, &names, &home, output),
        Operation::Trash {
            directory,
            names,
            home,
        } => return trash::trash(&directory, &names, &home, output),
        Operation::Duplicate {
            directory,
            name,
            new_name,
        } => return duplicate::duplicate(&directory, &name, &new_name, output),
        Operation::Survey {
            directory,
            names,
            destination,
            moving,
            home,
        } => return survey::survey(&directory, &names, &destination, moving, &home, output),
        Operation::Transfer {
            directory,
            names,
            destination,
            moving,
            home,
        } => return transfer::transfer(&directory, &names, &destination, moving, &home, output),
    };
    finish(output, &line)
}

/// Writes the last line and chooses the exit code from it.
fn finish(output: &mut dyn Write, line: &Line) -> ExitCode {
    if write_line(output, line).is_err() {
        return ExitCode::FAILURE;
    }
    match line {
        Line::Error { .. } => ExitCode::FAILURE,
        _ => ExitCode::SUCCESS,
    }
}

/// The number the system has for "Bad file descriptor", on macOS and on Linux.
const BAD_FILE_DESCRIPTOR: i32 = 9;

/// The disk's own words for an error, without the standard library's ` (os error N)` suffix.
///
/// "Bad file descriptor" for a path says little, so it is followed by what it means: the
/// path is a name like `/dev/fd/3`, which stands for a file that a program has open.
pub(crate) fn reason_of(error: &std::io::Error) -> String {
    let text = error.to_string();
    let words = match text.rfind(" (os error ") {
        Some(cut) if text.ends_with(')') => text[..cut].to_string(),
        _ => text,
    };
    if error.raw_os_error() == Some(BAD_FILE_DESCRIPTOR) {
        return format!(
            "{words}: the name stands for a file that a program has open, and it means \
             something only to that program while it has the file open"
        );
    }
    words
}

/// An `Error` line for a failed disk call: "cannot WHAT PATH: REASON", with the kind taken
/// from the error.
pub fn failure_from(error: &std::io::Error, what: &str, path: &AbsolutePath) -> Line {
    let kind = match error.kind() {
        std::io::ErrorKind::NotFound => FailureKind::NotFound,
        std::io::ErrorKind::PermissionDenied => FailureKind::PermissionDenied,
        std::io::ErrorKind::NotADirectory => FailureKind::NotADirectory,
        _ => FailureKind::Other,
    };
    let message = format!("cannot {what} {}: {}", path.as_str(), reason_of(error));
    Line::error(kind, message)
}
