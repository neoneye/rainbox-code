//! `Trash`: items of one directory moved to the Trash. This is the one operation that changes
//! the disk, and it changes it in a way that can be taken back: nothing is erased.
//!
//! The moving is done by the `trash` crate, which knows the Trash of each desktop: Finder's on
//! macOS, the Recycle Bin on Windows, and the freedesktop.org one elsewhere. A link is moved
//! itself; what it leads to stays.
//!
//! On macOS there is a second way, for an item that a cloud file provider keeps, such as a
//! file in iCloud Drive or in a Desktop or Documents folder that iCloud keeps. Such an item
//! goes to the provider's own Trash, and the system lets only some programs put it there: a
//! Commander started from a terminal is refused, with a sentence about permission, although
//! every permission of the file system is in order. Finder is let, so when the system refuses
//! such an item, Finder is asked to move it.

use std::fs;
use std::io::Write;
use std::process::{Command, ExitCode, Stdio};

use crate::path::AbsolutePath;
use crate::protocol::{write_line, FailureKind, Kept, Line};
use crate::worker::desktop::{Desktop, DesktopCommand};
use crate::worker::items::{items_of, why_not_looked_at, NeverTrashed};

/// Names a program that is run instead of the desktop's Trash, with the item's path as its one
/// argument. The tests set it, so that nothing of theirs reaches the real Trash.
pub const TRASH_PROGRAM_VARIABLE: &str = "COMMANDER_TRASH_PROGRAM";

/// The attribute a cloud file provider puts on the top directory of what it keeps; macOS has
/// it on iCloud Drive, and on the Desktop and Documents folders when iCloud keeps them.
const FILE_PROVIDER_MARK: &str = "com.apple.file-provider-domain-id";

/// What `osascript` says when the program that started the Commander may not control Finder.
const NOT_LET_TO_ASK_FINDER: &str = "-1743";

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
                None => move_to_trash(&item.path, &metadata),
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

/// Moves the item at `path`, whose metadata is `metadata`, to the Trash, or says in a sentence
/// why it stays.
fn move_to_trash(path: &AbsolutePath, metadata: &fs::Metadata) -> Result<(), String> {
    if let Some(stand_in) = DesktopCommand::from_variable(TRASH_PROGRAM_VARIABLE, path) {
        return stand_in
            .run()
            .map_err(|failure| stand_in.in_a_line(&failure));
    }
    let refused = match desktop_trash().delete(path.as_path()) {
        Ok(()) => return Ok(()),
        Err(error) => in_a_sentence(&error),
    };
    if !finder_may_be_asked(path, metadata) {
        return Err(refused);
    }
    let finder = finder_command(path);
    finder
        .run()
        .map_err(|failure| after_both_refused(&refused, &finder.in_a_line(&failure)))
}

/// Whether Finder is asked to move the item when the system has refused it: on macOS, for a
/// file or a directory that a cloud file provider keeps. Finder is not asked about anything
/// else, because it does more than is wanted here: it follows a link to what the link leads
/// to, and on a disk without a Trash it erases.
fn finder_may_be_asked(path: &AbsolutePath, metadata: &fs::Metadata) -> bool {
    Desktop::of_this_build() == Desktop::MacOs
        && (metadata.is_file() || metadata.is_dir())
        && is_kept_by_a_file_provider(path)
}

/// The directories `path` is in, from the nearest to the top of the disk.
fn directories_above(path: &AbsolutePath) -> Vec<AbsolutePath> {
    let mut above = Vec::new();
    let mut next = path.parent();
    while let Some(directory) = next {
        next = directory.parent();
        above.push(directory);
    }
    above
}

/// Whether a cloud file provider keeps the item at `path`: one of the directories it is in
/// has the provider's mark. The system's `xattr` is asked, which writes the mark of each
/// directory that has one and nothing for the others; `false` when it cannot be asked.
fn is_kept_by_a_file_provider(path: &AbsolutePath) -> bool {
    let above = directories_above(path);
    if above.is_empty() {
        return false;
    }
    let marks = Command::new("/usr/bin/xattr")
        .arg("-p")
        .arg(FILE_PROVIDER_MARK)
        .args(above.iter().map(AbsolutePath::as_path))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    marks.is_ok_and(|marks| !marks.stdout.trim_ascii().is_empty())
}

/// The command that has Finder move the item at `path` to the Trash. The path is handed to
/// the script as its argument and is not written into the script, so no name can be read as
/// a part of the script.
fn finder_command(path: &AbsolutePath) -> DesktopCommand {
    let script = [
        "on run arguments",
        "set theItem to POSIX file (item 1 of arguments)",
        "tell application \"Finder\" to delete theItem",
        "end run",
    ];
    let mut arguments: Vec<String> = Vec::new();
    for line in script {
        arguments.push("-e".to_string());
        arguments.push(line.to_string());
    }
    arguments.push(path.as_str().to_string());
    DesktopCommand {
        program: "/usr/bin/osascript".to_string(),
        arguments,
        exit_code_tells: true,
    }
}

/// Why an item stays after the system refused it with `refused` and Finder, asked next,
/// answered `finders_answer`: both reasons in one sentence. When Finder may not be asked at
/// all, the sentence says where the user gives that leave.
fn after_both_refused(refused: &str, finders_answer: &str) -> String {
    if finders_answer.contains(NOT_LET_TO_ASK_FINDER) {
        return format!(
            "{refused} A cloud service keeps it, so Finder was asked next, and may not be asked \
             from here: System Settings, Privacy & Security, Automation is where the program \
             that started the Commander is let to control Finder."
        );
    }
    format!(
        "{refused} A cloud service keeps it, so Finder was asked next, and said: {finders_answer}"
    )
}

/// The desktop's Trash. On macOS the item is handed to the system's file manager library and
/// not to Finder: asking Finder needs the user's leave to control it, and waits for Finder to
/// answer. The price is that Finder does not offer "Put Back" for such an item on every
/// version of macOS; it is taken out of the Trash by dragging. Finder is asked only about an
/// item this library refuses although a cloud file provider keeps it: see `move_to_trash`.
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
    use std::path::Path;

    /// The absolute path that `text` is.
    fn path_of(text: &str) -> AbsolutePath {
        AbsolutePath::from_resolved(Path::new(text)).expect("an absolute path")
    }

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

    #[test]
    fn the_directories_above_an_item_go_up_to_the_top() {
        let path = path_of("/Users/you/Documents/notes.txt");
        let above: Vec<String> = directories_above(&path)
            .iter()
            .map(|directory| directory.as_str().to_string())
            .collect();
        assert_eq!(above, ["/Users/you/Documents", "/Users/you", "/Users", "/"]);
        let top = path_of("/");
        assert!(directories_above(&top).is_empty());
    }

    #[test]
    fn finder_gets_the_path_as_an_argument_and_not_inside_the_script() {
        // A name that would end the script's text, if it were written into it.
        let path = path_of("/Users/you/Documents/a \" & b.txt");
        let command = finder_command(&path);
        assert_eq!(command.program, "/usr/bin/osascript");
        assert_eq!(
            command.arguments,
            [
                "-e",
                "on run arguments",
                "-e",
                "set theItem to POSIX file (item 1 of arguments)",
                "-e",
                "tell application \"Finder\" to delete theItem",
                "-e",
                "end run",
                "/Users/you/Documents/a \" & b.txt",
            ]
        );
        assert!(command.exit_code_tells);
    }

    #[test]
    fn an_item_that_no_file_provider_keeps_is_not_finders() {
        // Nothing above the system's temporary directory has a provider's mark.
        let directory =
            std::env::temp_dir().join(format!("commander-finder-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let file = directory.join("notes.txt");
        fs::write(&file, "x").unwrap();
        let path = AbsolutePath::from_resolved(&file).unwrap();
        let metadata = fs::symlink_metadata(&file).unwrap();
        assert!(!is_kept_by_a_file_provider(&path));
        assert!(!finder_may_be_asked(&path, &metadata));
        fs::remove_dir_all(&directory).unwrap();
    }

    #[test]
    fn both_refusals_are_in_the_reason_and_a_missing_leave_says_where_it_is_given() {
        assert_eq!(
            after_both_refused(
                "You may not move b.",
                "Finder got an error: b is busy. (-47)"
            ),
            "You may not move b. A cloud service keeps it, so Finder was asked next, and said: \
             Finder got an error: b is busy. (-47)"
        );
        let no_leave = after_both_refused(
            "You may not move b.",
            "execution error: Not authorized to send Apple events to Finder. (-1743)",
        );
        assert!(no_leave.starts_with("You may not move b. "), "{no_leave}");
        assert!(
            no_leave.contains("Privacy & Security, Automation"),
            "{no_leave}"
        );
        assert!(!no_leave.contains("-1743"), "{no_leave}");
    }
}
