//! `Duplicate`: a copy of one item of a directory, beside it, under another name.
//!
//! The copy is whole or it is not there. It is made under the new name with `.partial` added,
//! and gets the new name when everything is copied. When something cannot be copied, what was
//! made is removed again and the error says what it was. A worker that is killed while it
//! copies leaves the unfinished copy behind, under the name that says so. How an item is
//! copied, and what cannot be, is in `copy_tree`.

use std::fs;
use std::io::Write;
use std::os::unix::fs::MetadataExt;
use std::process::ExitCode;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Line};
use crate::worker::copy_tree::{failed_at, Ended, TreeCopy, PARTIAL_ENDING};
use crate::worker::failure_from;

/// Copies the item called `name` in `directory` to `new_name` there, writing `Progress` lines
/// and then one `Duplicated` line with where the copy is. One `Error` line instead when a
/// name is not one name of an item, the item is not there, the new name or the name of the
/// unfinished copy is taken, or something cannot be copied; then nothing of the copy is left.
///
/// Whether the new name is free is looked at before the copying and again just before the
/// copy gets it. The standard library has no call that gives a name only when it is free, so
/// an item that appears under the name in the moment after the second look would be replaced.
pub fn duplicate(
    directory: &AbsolutePath,
    name: &str,
    new_name: &str,
    output: &mut dyn Write,
) -> ExitCode {
    let partial_name = format!("{new_name}{PARTIAL_ENDING}");
    let (Some(from), Some(to), Some(partial)) = (
        directory.child(name),
        directory.child(new_name),
        directory.child(&partial_name),
    ) else {
        let not_a_name = if directory.child(name).is_none() {
            name
        } else {
            new_name
        };
        let message = format!("not a name an item can have: {not_a_name:?}");
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    };
    if name == new_name {
        let message = format!("{name} is the name of the item itself");
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }
    // A link is copied itself, so its own metadata is read, not that of what it leads to.
    let of_item = match fs::symlink_metadata(from.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => return end_with_error(output, &failure_from(&error, "copy", &from)),
    };
    let of_directory = match fs::metadata(directory.as_path()) {
        Ok(metadata) => metadata,
        Err(error) => return end_with_error(output, &failure_from(&error, "read", directory)),
    };
    if fs::symlink_metadata(to.as_path()).is_ok() {
        return end_with_error(output, &name_is_taken(new_name, directory));
    }
    if fs::symlink_metadata(partial.as_path()).is_ok() {
        let message = format!(
            "an unfinished copy is in the way, delete it first: {}",
            partial.as_str()
        );
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }

    // The copy is on the disk the original is on, where a file is copied at once or as fast
    // as the disk goes, so no file is watched.
    let mut copying = TreeCopy::new(output, of_directory.dev(), false);
    let outcome = copying
        .copy_item(from.as_path(), partial.as_path(), &of_item)
        .and_then(|()| copying.finish_directories())
        .and_then(|()| give_the_name(&partial, &to));
    let line = match outcome {
        Ok(()) => Line::Duplicated { path: to },
        Err(ended) => {
            copying.remove_unfinished(partial.as_path());
            match ended.into_line() {
                Some(line) => line,
                None => return ExitCode::FAILURE,
            }
        }
    };
    match (write_line(copying.reporter.output, &line), &line) {
        (Ok(()), Line::Duplicated { .. }) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}

/// Gives the finished copy at `partial` its name, `to`, unless an item took that name while
/// the copying went on.
fn give_the_name(partial: &AbsolutePath, to: &AbsolutePath) -> Result<(), Ended> {
    if fs::symlink_metadata(to.as_path()).is_ok() {
        return Err(Ended::NotCopied {
            path: to.as_path().to_path_buf(),
            reason: "an item took that name while the copy was made",
        });
    }
    fs::rename(partial.as_path(), to.as_path()).map_err(failed_at(to.as_path()))
}

/// The `Error` line for a new name that an item has.
fn name_is_taken(new_name: &str, directory: &AbsolutePath) -> Line {
    let message = format!(
        "there is already an item called {new_name} in {}",
        directory.as_str()
    );
    Line::error(FailureKind::Other, message)
}

/// Writes an `Error` line; the exit code says that the operation failed.
fn end_with_error(output: &mut dyn Write, line: &Line) -> ExitCode {
    let _ = write_line(output, line);
    ExitCode::FAILURE
}
