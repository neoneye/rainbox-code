//! Showing an item in the desktop's file manager: the one operation that starts another
//! program. It reads the disk only to see that the item is there, and writes nothing.

use std::fs;
use std::process::{Command, Stdio};

use crate::path::AbsolutePath;
use crate::protocol::{FailureKind, Line};
use crate::worker::{failure_from, reason_of};

/// Names a program that is run instead of the desktop's own, with the item's path as its one
/// argument. The tests set it, so that no window opens while they run.
pub const REVEAL_PROGRAM_VARIABLE: &str = "COMMANDER_REVEAL_PROGRAM";

/// The kinds of desktop, by how an item is shown on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desktop {
    /// Finder opens the item's folder with the item selected.
    MacOs,
    /// File Explorer opens the item's folder with the item selected.
    Windows,
    /// Whatever opens directories there opens the item's folder; nothing is selected, because
    /// no command selects an item in every file manager.
    Other,
}

impl Desktop {
    /// The desktop this program was built for.
    pub fn of_this_build() -> Desktop {
        if cfg!(target_os = "macos") {
            Desktop::MacOs
        } else if cfg!(target_os = "windows") {
            Desktop::Windows
        } else {
            Desktop::Other
        }
    }
}

/// A program to start, and how to read its ending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevealCommand {
    /// The program's name, or its path.
    pub program: String,
    /// What it is given.
    pub arguments: Vec<String>,
    /// Whether an exit code other than 0 means that it failed. File Explorer ends with 1 also
    /// after it has opened its window.
    pub exit_code_tells: bool,
}

/// The command that shows `path` on `desktop`.
pub fn reveal_command(desktop: Desktop, path: &AbsolutePath) -> RevealCommand {
    match desktop {
        Desktop::MacOs => RevealCommand {
            program: "/usr/bin/open".to_string(),
            arguments: vec!["-R".to_string(), path.as_str().to_string()],
            exit_code_tells: true,
        },
        Desktop::Windows => RevealCommand {
            program: "explorer.exe".to_string(),
            arguments: vec![format!("/select,{}", path.as_str())],
            exit_code_tells: false,
        },
        Desktop::Other => {
            // The root directory has no folder it is in, so it is opened itself.
            let folder = path.parent().unwrap_or_else(|| path.clone());
            RevealCommand {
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
    let command = match std::env::var(REVEAL_PROGRAM_VARIABLE) {
        Ok(program) if !program.is_empty() => RevealCommand {
            program,
            arguments: vec![path.as_str().to_string()],
            exit_code_tells: true,
        },
        _ => reveal_command(Desktop::of_this_build(), path),
    };
    // The program gets no way to write into this worker's output, which is lines of the
    // protocol; what it says about a failure is kept for the error.
    let ended = Command::new(&command.program)
        .args(&command.arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output();
    let output = match ended {
        Ok(output) => output,
        Err(error) => {
            return Line::error(
                FailureKind::Other,
                format!("cannot start {}: {}", command.program, reason_of(&error)),
            )
        }
    };
    if command.exit_code_tells && !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let reason = match said.lines().rev().find(|line| !line.trim().is_empty()) {
            Some(line) => line.trim().to_string(),
            None => format!("{} ended with {}", command.program, output.status),
        };
        return Line::error(
            FailureKind::Other,
            format!("cannot reveal {}: {reason}", path.as_str()),
        );
    }
    Line::Revealed { path: path.clone() }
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
