//! Showing an item in the desktop's file manager. It reads the disk only to see that the item
//! is there, and writes nothing.

use std::fs;

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line};
use crate::worker::desktop::{CommandFailure, Desktop, DesktopCommand};
use crate::worker::failure_from;

/// Names a program that is run instead of the desktop's own, with the item's path as its one
/// argument. The tests set it, so that no window opens while they run.
pub const REVEAL_PROGRAM_VARIABLE: &str = "COMMANDER_REVEAL_PROGRAM";

/// The command that shows `path` on `desktop`. Finder and File Explorer open the item's
/// folder with the item selected. Elsewhere the folder is opened and nothing is selected,
/// because no command selects an item in every file manager.
pub fn reveal_command(desktop: Desktop, path: &AbsolutePath) -> DesktopCommand {
    match desktop {
        Desktop::MacOs => DesktopCommand {
            program: "/usr/bin/open".to_string(),
            arguments: vec!["-R".to_string(), path.as_str().to_string()],
            exit_code_tells: true,
        },
        Desktop::Windows => DesktopCommand {
            program: "explorer.exe".to_string(),
            arguments: vec![format!("/select,{}", path.as_str())],
            exit_code_tells: false,
        },
        Desktop::Other => {
            // The root directory has no folder it is in, so it is opened itself.
            let folder = path.parent().unwrap_or_else(|| path.clone());
            DesktopCommand {
                program: "xdg-open".to_string(),
                arguments: vec![folder.as_str().to_string()],
                exit_code_tells: true,
            }
        }
    }
}

/// `Revealed` after the file manager was asked to show `path`; an `Error` when there is no
/// such item, or when the program that shows it cannot be started or says that it failed.
pub fn reveal(path: &AbsolutePath) -> Line {
    // A link is shown itself, not what it points at, so it is not followed here either.
    if let Err(error) = fs::symlink_metadata(path.as_path()) {
        return failure_from(&error, "reveal", path);
    }
    let command = DesktopCommand::from_variable(REVEAL_PROGRAM_VARIABLE, path)
        .unwrap_or_else(|| reveal_command(Desktop::of_this_build(), path));
    match command.run() {
        Ok(()) => Line::Revealed { path: path.clone() },
        Err(failure @ CommandFailure::NotStarted(_)) => {
            Line::error(FailureKind::Other, command.in_a_line(&failure))
        }
        Err(failure) => Line::error(
            FailureKind::Other,
            format!(
                "cannot reveal {}: {}",
                path.as_str(),
                command.in_a_line(&failure)
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A path that must be absolute already.
    fn path(text: &str) -> AbsolutePath {
        AbsolutePath::try_from(text.to_string()).unwrap()
    }

    #[test]
    fn finder_is_asked_to_select_the_item() {
        let command = reveal_command(Desktop::MacOs, &path("/Users/you/notes.txt"));
        assert_eq!(command.program, "/usr/bin/open");
        assert_eq!(command.arguments, ["-R", "/Users/you/notes.txt"]);
        assert!(command.exit_code_tells);
    }

    #[test]
    fn file_explorer_is_asked_to_select_the_item_and_its_exit_code_is_not_read() {
        let command = reveal_command(Desktop::Windows, &path("/Users/you/notes.txt"));
        assert_eq!(command.program, "explorer.exe");
        assert_eq!(command.arguments, ["/select,/Users/you/notes.txt"]);
        assert!(!command.exit_code_tells);
    }

    #[test]
    fn another_desktop_opens_the_folder_the_item_is_in() {
        let command = reveal_command(Desktop::Other, &path("/home/you/notes.txt"));
        assert_eq!(command.program, "xdg-open");
        assert_eq!(command.arguments, ["/home/you"]);
        let root = reveal_command(Desktop::Other, &path("/"));
        assert_eq!(root.arguments, ["/"]);
    }
}
