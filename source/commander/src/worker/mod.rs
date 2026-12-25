//! The worker: reads one operation, does the disk work, and writes lines.

mod access;
mod ages;
mod archive;
mod assess;
mod compare;
pub mod compress;
mod copy_tree;
mod create;
pub mod desktop;
pub mod duplicate;
pub mod extract;
mod file_kind;
pub mod follow;
mod hidden_data;
mod insight;
mod items;
mod list;
mod measure;
pub mod open;
pub mod patch;
pub mod permissions;
mod progress;
mod read_part;
pub mod read_text;
pub mod receive;
mod rename;
mod resolve_page;
pub mod reveal;
pub mod save;
pub mod search;
mod send_file;
mod strip;
pub mod survey;
mod symlink;
mod timeline;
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
        Operation::ReadText { file } => read_text::read_text(&file),
        Operation::Save {
            file,
            text,
            expected,
        } => save::save(&file, &text, expected),
        Operation::Patch {
            file,
            changes,
            expected,
        } => patch::patch(&file, &changes, expected),
        Operation::ResolvePage { file, home } => resolve_page::resolve_page(&file, &home),
        Operation::Reveal { path } => reveal::reveal(&path),
        Operation::Permissions { path } => permissions::permissions(&path),
        Operation::Create {
            directory,
            name,
            kind,
        } => create::create(&directory, &name, kind),
        Operation::Symlink {
            directory,
            name,
            destination,
            new_name,
            target,
        } => symlink::symlink(&directory, &name, &destination, &new_name, target),
        Operation::Receive {
            directory,
            name,
            length,
        } => receive::receive(&directory, &name, length, input),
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
        Operation::Measure { directory, zone } => {
            return measure::measure(&directory, zone, output)
        }
        Operation::Sizes { directory } => return measure::sizes(&directory, output),
        Operation::Compare { left, right, by } => {
            return compare::compare(&left, &right, by, output)
        }
        Operation::Insight { file } => return insight::insight(&file, output),
        Operation::Search {
            directory,
            text,
            looks_in,
            reads_as,
        } => return search::search(&directory, &text, looks_in, reads_as, output),
        Operation::Follow { file } => return follow::follow(&file, output),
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
        Operation::Extract {
            directory,
            name,
            new_name,
        } => return extract::extract(&directory, &name, &new_name, output),
        Operation::Compress {
            directory,
            names,
            new_name,
        } => return compress::compress(&directory, &names, &new_name, output),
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

/// The number the system has for "Operation not permitted", on macOS and on Linux. It is
/// another refusal than "Permission denied", which is about the permissions of the item.
const OPERATION_NOT_PERMITTED: i32 = 1;

/// What is added to "Operation not permitted" when macOS says it about looking at an item.
const KEPT_BY_PRIVACY_PROTECTION: &str = "macOS keeps this place to the programs it was told \
    to let in, whatever the permissions say; Full Disk Access for the program the Commander \
    was started from usually opens it (System Settings, Privacy & Security)";

/// Whether a refusal is the privacy protection of macOS keeping a program out of a place.
///
/// macOS answers "Operation not permitted" to a program that looks into a place such as
/// `~/Library/Mail` or `~/Library/DoNotDisturb` without having been let in, also when the
/// permissions of the place allow everyone to read it. `what` is the word the failure is
/// told with, as `failure_from` takes it; only the ones that are about looking at an item
/// count, since a change is refused in these words for other reasons too: a flag on the
/// item, or a directory where only the owner of an item may remove it.
fn is_kept_by_privacy_protection(error: &std::io::Error, what: &str) -> bool {
    let looks_at_the_item = matches!(what, "open" | "read" | "send" | "reach");
    cfg!(target_os = "macos")
        && looks_at_the_item
        && error.raw_os_error() == Some(OPERATION_NOT_PERMITTED)
}

/// An `Error` line for a failed disk call: "cannot WHAT PATH: REASON", with the kind taken
/// from the error.
///
/// "Operation not permitted" beside permissions that allow the reading looks like a mistake
/// of the Commander, so where it is the privacy protection of macOS, the line says so, and
/// where the way in is.
pub fn failure_from(error: &std::io::Error, what: &str, path: &AbsolutePath) -> Line {
    let kind = match error.kind() {
        std::io::ErrorKind::NotFound => FailureKind::NotFound,
        std::io::ErrorKind::PermissionDenied => FailureKind::PermissionDenied,
        std::io::ErrorKind::NotADirectory => FailureKind::NotADirectory,
        _ => FailureKind::Other,
    };
    let mut message = format!("cannot {what} {}: {}", path.as_str(), reason_of(error));
    if is_kept_by_privacy_protection(error, what) {
        message.push_str(": ");
        message.push_str(KEPT_BY_PRIVACY_PROTECTION);
    }
    Line::error(kind, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The words of the `Error` line for a refusal with the system's number `number`.
    fn refusal_in_words(number: i32, what: &str) -> String {
        let path = AbsolutePath::try_from("/Users/you/Library/DoNotDisturb".to_string()).unwrap();
        let error = std::io::Error::from_raw_os_error(number);
        match failure_from(&error, what, &path) {
            Line::Error { kind, error } => {
                assert_eq!(kind, FailureKind::PermissionDenied);
                error
            }
            other => panic!("not an error line: {other:?}"),
        }
    }

    #[test]
    fn a_refusal_by_the_privacy_protection_of_macos_says_what_it_is_and_where_the_way_in_is() {
        let plain = "cannot open /Users/you/Library/DoNotDisturb: Operation not permitted";
        let told = refusal_in_words(OPERATION_NOT_PERMITTED, "open");
        if cfg!(target_os = "macos") {
            assert_eq!(told, format!("{plain}: {KEPT_BY_PRIVACY_PROTECTION}"));
            assert!(told.contains("Full Disk Access"));
        } else {
            assert_eq!(told, plain);
        }
        // A change is refused in the same words for other reasons, and gets nothing added.
        assert_eq!(
            refusal_in_words(OPERATION_NOT_PERMITTED, "rename"),
            "cannot rename /Users/you/Library/DoNotDisturb: Operation not permitted"
        );
        // "Permission denied" is about the permissions of the item, which the info shows.
        assert_eq!(
            refusal_in_words(13, "open"),
            "cannot open /Users/you/Library/DoNotDisturb: Permission denied"
        );
    }
}
