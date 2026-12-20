//! `Trash`: items of one directory moved to the Trash. This is the one operation that changes
//! the disk, and it changes it in a way that can be taken back: nothing is erased.
//!
//! The moving is done by the `trash` crate, which knows the Trash of each desktop: Finder's on
//! macOS, the Recycle Bin on Windows, and the freedesktop.org one elsewhere. A link is moved
//! itself; what it leads to stays.

use std::fs;
use std::io::Write;
use std::process::ExitCode;

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Kept, Line};
use crate::worker::desktop::DesktopCommand;
use crate::worker::items::{items_of, why_not_looked_at, NeverTrashed};

/// Names a program that is run instead of the desktop's Trash, with the item's path as its one
/// argument. The tests set it, so that nothing of theirs reaches the real Trash.
pub const TRASH_PROGRAM_VARIABLE: &str = "COMMANDER_TRASH_PROGRAM";

/// Moves the items called `names` in `directory` to the Trash, one after the other, writing a
/// `Progress` line after each and a `Trashed` line at the end. An item that cannot be moved
/// stays and is named in that line with the reason; the others still go. One `Error` line
/// instead when the names are not names of items, or the directory is in the Trash itself.
///
/// It stops when a line cannot be written, which means that nobody reads them any more: the
/// items moved so far are in the Trash, and the rest stay.
pub fn trash(
    directory: &AbsolutePath,
    names: &[String],
    home: &AbsolutePath,
    output: &mut dyn Write,
) -> ExitCode {
    let items = match items_of(directory, names) {
        Ok(items) => items,
        Err(line) => return end_with_error(output, &line),
    };
    let never = NeverTrashed::in_directory(directory, home);
    if let Some(reason) = never.for_the_directory() {
        let message = format!("nothing is moved from {}: {reason}", directory.as_str());
        return end_with_error(output, &Line::error(FailureKind::Other, message));
    }
    let mut moved = 0;
    let mut kept = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let outcome = match fs::symlink_metadata(item.path.as_path()) {
            Err(error) => Err(why_not_looked_at(&error)),
            Ok(metadata) => match never.for_item(item, &metadata) {
                Some(reason) => Err(reason.to_string()),
                None => move_to_trash(&item.path),
            },
        };
        match outcome {
            Ok(()) => moved += 1,
            Err(reason) => kept.push(Kept {
                name: item.name.clone(),
                reason,
            }),
        }
        let progress = Line::Progress {
            items: index as u64 + 1,
            bytes: 0,
        };
        if write_line(output, &progress).is_err() {
            return ExitCode::FAILURE;
        }
    }
    match write_line(output, &Line::Trashed { moved, kept }) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// Writes an `Error` line; the exit code says that the operation failed.
fn end_with_error(output: &mut dyn Write, line: &Line) -> ExitCode {
    let _ = write_line(output, line);
    ExitCode::FAILURE
}

/// Moves the item at `path` to the Trash, or says in a sentence why it stays.
fn move_to_trash(path: &AbsolutePath) -> Result<(), String> {
    if let Some(stand_in) = DesktopCommand::from_variable(TRASH_PROGRAM_VARIABLE, path) {
        return stand_in
            .run()
            .map_err(|failure| stand_in.in_a_line(&failure));
    }
    desktop_trash()
        .delete(path.as_path())
        .map_err(|error| in_a_sentence(&error))
}

/// The desktop's Trash. On macOS the item is handed to the system's file manager library and
/// not to Finder: asking Finder needs the user's leave to control it, and waits for Finder to
/// answer. The price is that Finder does not offer "Put Back" for such an item on every
/// version of macOS; it is taken out of the Trash by dragging.
fn desktop_trash() -> trash::TrashContext {
    #[cfg(target_os = "macos")]
    {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut context = trash::TrashContext::default();
        context.set_delete_method(DeleteMethod::NsFileManager);
        context
    }
    #[cfg(not(target_os = "macos"))]
    {
        trash::TrashContext::default()
    }
}

/// What the `trash` crate says about a failure, without what it puts in front of the
/// system's own sentence.
fn in_a_sentence(error: &trash::Error) -> String {
    let text = match error {
        trash::Error::Unknown { description } | trash::Error::Os { description, .. } => {
            description.clone()
        }
        trash::Error::CouldNotAccess { .. } => {
            return "it is not there, or you may not reach it".to_string();
        }
        other => other.to_string(),
    };
    systems_own_words(&text).to_string()
}

/// The part of `text` after the crate's "... failed: ", which is the system's sentence; all of
/// it when there is no such part.
fn systems_own_words(text: &str) -> &str {
    match text.split_once("failed: ") {
        Some((_, sentence)) if !sentence.trim().is_empty() => sentence.trim(),
        _ => text.trim(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_systems_sentence_is_kept_and_what_is_in_front_of_it_is_dropped() {
        assert_eq!(
            systems_own_words(
                "While deleting '\"/a/b\"', `trashItemAtURL` failed: You may not move b."
            ),
            "You may not move b."
        );
        assert_eq!(systems_own_words("it is gone"), "it is gone");
        assert_eq!(systems_own_words("failed: "), "failed:");
    }
}
